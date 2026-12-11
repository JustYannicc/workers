package hub

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"log"
	"net/http"
	"strings"
	"time"

	iii "github.com/iii-hq/iii/sdk/packages/go/iii"
	"github.com/iii-hq/workers/mesh/internal/join"
)

// whoisAnswer is the part of tailscale::whois (the stock tailscale worker on
// this engine) a tailnet join reads.
type whoisAnswer struct {
	NodeName         string            `json:"node_name"`
	UserLogin        string            `json:"user_login"`
	Tags             []string          `json:"tags"`
	CapabilityGrants []json.RawMessage `json:"capability_grants"`
}

// whois asks this host's Tailscale node, through tailscale::whois, who is at
// the other end of a connection: its remote address, as the hub saw it.
func whois(ctx context.Context, engine rpc, namespace, capability, remote string) (join.Caller, error) {
	if engine == nil {
		return join.Caller{}, errors.New("no engine connection")
	}
	payload, err := json.Marshal(map[string]string{"ip": remote, "capability": capability})
	if err != nil {
		return join.Caller{}, err
	}
	raw, err := engine.Call(ctx, iii.CallRequest{FunctionID: "tailscale::whois", Namespace: namespace, Payload: payload, Timeout: 15 * time.Second})
	if err != nil {
		text := strings.ToLower(err.Error())
		switch {
		case strings.Contains(text, "function_not_found") || strings.Contains(text, "function not found"):
			return join.Caller{}, errors.New("tailnet_join needs the tailscale worker on this engine")
		case strings.Contains(text, "no match") || strings.Contains(text, "not found") || strings.Contains(text, "unknown"):
			// The node knows no peer behind this address: not a tailnet connection.
			return join.Caller{}, join.ErrNotOnTailnet
		}
		return join.Caller{}, fmt.Errorf("tailscale::whois: %w", err)
	}
	var out whoisAnswer
	if err = json.Unmarshal(raw, &out); err != nil {
		return join.Caller{}, fmt.Errorf("tailscale::whois answered: %w", err)
	}
	if out.NodeName == "" && out.UserLogin == "" {
		return join.Caller{}, join.ErrNotOnTailnet
	}
	return join.Caller{Node: out.NodeName, Login: out.UserLogin, Tags: out.Tags, Grants: out.CapabilityGrants}, nil
}

// tailnetJoinHandler answers join.TailnetPath while tailnet_join is enabled.
// A token it issues works once and expires after five minutes.
func (h *Hub) tailnetJoinHandler() http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		cfg := h.Config()
		t := cfg.TailnetJoin
		if t == nil || !t.Enabled {
			http.NotFound(w, r)
			return
		}
		public := h.publicURL()
		if public == "" {
			http.Error(w, missingPublicURL(cfg).Error(), http.StatusServiceUnavailable)
			return
		}
		join.TailnetHandler(
			func(ctx context.Context, remote string) (join.Caller, error) {
				return whois(ctx, h.engineRPC(), h.Namespace, t.capability(), remote)
			},
			func() []string { return t.Logins },
			func() (string, error) {
				_, token, err := h.Coordinator.IssueToken(public, join.TokenOptions{ExpiresInSecs: 300})
				return token, err
			},
			h.limit,
			log.Printf,
		).ServeHTTP(w, r)
	})
}
