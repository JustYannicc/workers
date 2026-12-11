package join

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net"
	"net/http"
	"slices"
	"strings"
	"time"
)

// TailnetPath is where a machine on the hub's tailnet asks to join without a
// code: the hub learns who is calling from its own Tailscale node, never from
// anything the caller sends, and answers with a single-use join token.
const TailnetPath = "/join/tailnet"

// DefaultCapability is the app capability a tailnet policy grants to let a
// machine join, as `{"join": true}`.
const DefaultCapability = "iii.dev/cap/mesh"

// Caller is what the hub's Tailscale node says about the machine at the other
// end of a connection.
type Caller struct {
	Node   string
	Login  string
	Tags   []string
	Grants []json.RawMessage
}

// ErrNotOnTailnet means the hub's Tailscale node does not know the connection:
// it did not come over the tailnet (a tunnel, or a process on the hub itself).
var ErrNotOnTailnet = errors.New("this connection did not come over the hub's tailnet")

// Admit says whether a caller may join. The tailnet policy decides first: a
// grant of the capability with `"join": true`. Without one, an untagged
// machine whose owner's login is listed may join; a tagged machine belongs to
// its tags, not its owner, and needs the grant.
func Admit(c Caller, logins []string) (bool, string) {
	for _, raw := range c.Grants {
		var grant struct {
			Join bool `json:"join"`
		}
		if json.Unmarshal(raw, &grant) == nil && grant.Join {
			return true, "the tailnet policy grants it"
		}
	}
	if len(c.Tags) == 0 && c.Login != "" && slices.Contains(logins, c.Login) {
		return true, "its owner is listed in tailnet_join.logins"
	}
	if len(c.Tags) > 0 {
		return false, "the tailnet policy does not grant it, and a tagged machine needs the grant"
	}
	return false, "the tailnet policy does not grant it, and its owner is not listed"
}

// TailnetHandler answers TailnetPath. identify asks the hub's Tailscale node
// about the connection's own remote address; issue makes a single-use token.
// Every request counts against l, like a code exchange.
func TailnetHandler(
	identify func(ctx context.Context, remoteAddr string) (Caller, error),
	logins func() []string,
	issue func() (string, error),
	l *Limit,
	logf func(format string, args ...any),
) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Method != http.MethodPost {
			w.Header().Set("Allow", http.MethodPost)
			http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
			return
		}
		// The connection's own address: forwarding headers are the caller's to write.
		host, _, err := net.SplitHostPort(r.RemoteAddr)
		if err != nil {
			host = r.RemoteAddr
		}
		if err := l.take(host); err != nil {
			http.Error(w, err.Error(), http.StatusTooManyRequests)
			return
		}
		ctx, cancel := context.WithTimeout(r.Context(), 15*time.Second)
		defer cancel()
		caller, err := identify(ctx, r.RemoteAddr)
		if errors.Is(err, ErrNotOnTailnet) {
			logf("mesh: tailnet join refused from %s: %v", r.RemoteAddr, err)
			http.Error(w, err.Error(), http.StatusForbidden)
			return
		}
		if err != nil {
			logf("mesh: tailnet join from %s: could not identify the caller: %v", r.RemoteAddr, err)
			http.Error(w, "the hub could not ask its Tailscale node who is calling", http.StatusServiceUnavailable)
			return
		}
		ok, why := Admit(caller, logins())
		if !ok {
			logf("mesh: tailnet join refused for %s (%s): %s", caller.Node, caller.Login, why)
			http.Error(w, "not admitted: "+why, http.StatusForbidden)
			return
		}
		token, err := issue()
		if err != nil {
			http.Error(w, "could not issue a join token", http.StatusInternalServerError)
			return
		}
		logf("mesh: tailnet join admitted %s (%s): %s", caller.Node, caller.Login, why)
		w.Header().Set("Content-Type", "application/json")
		w.Header().Set("Cache-Control", "no-store")
		_ = json.NewEncoder(w).Encode(map[string]string{"token": token})
	})
}

// RefusedError is the hub's answer when it does not admit this machine.
type RefusedError struct{ Message string }

func (e RefusedError) Error() string { return "the hub refused the tailnet join: " + e.Message }

// RequestTailnet asks the hub at hubURL for a join token by being on its tailnet.
func RequestTailnet(ctx context.Context, hubURL string) (string, error) {
	u := strings.TrimRight(hubURL, "/") + TailnetPath
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, u, bytes.NewReader([]byte("{}")))
	if err != nil {
		return "", err
	}
	req.Header.Set("Content-Type", "application/json")
	res, err := http.DefaultClient.Do(req)
	if err != nil {
		return "", err
	}
	defer res.Body.Close()
	body, err := io.ReadAll(io.LimitReader(res.Body, maxJoin+1))
	if err != nil {
		return "", err
	}
	switch {
	case res.StatusCode == http.StatusForbidden:
		return "", RefusedError{strings.TrimSpace(string(body))}
	case res.StatusCode != http.StatusOK:
		return "", fmt.Errorf("hub answered %s: %s", res.Status, strings.TrimSpace(string(body)))
	}
	var out struct {
		Token string `json:"token"`
	}
	if err = json.Unmarshal(body, &out); err != nil {
		return "", err
	}
	if !strings.HasPrefix(out.Token, "iiimj_") {
		return "", errors.New("the hub answered without a join token")
	}
	return out.Token, nil
}
