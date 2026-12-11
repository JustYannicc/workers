package hub

import (
	"context"
	"encoding/json"
	"errors"
	"strings"
	"testing"

	iii "github.com/iii-hq/iii/sdk/packages/go/iii"
	"github.com/iii-hq/workers/mesh/internal/join"
)

type whoisRPC struct {
	got    iii.CallRequest
	answer string
	err    error
}

func (w *whoisRPC) Call(_ context.Context, r iii.CallRequest) (json.RawMessage, error) {
	w.got = r
	return json.RawMessage(w.answer), w.err
}

func TestWhoisAsksAboutTheConnectionAndReadsTheGrant(t *testing.T) {
	rpc := &whoisRPC{answer: `{"node_name":"laptop.example.ts.net","user_login":"a@example.com","tags":[],"capability_grants":[{"join":true}]}`}
	caller, err := whois(t.Context(), rpc, "default", join.DefaultCapability, "127.0.0.1:51234")
	if err != nil {
		t.Fatal(err)
	}
	if rpc.got.FunctionID != "tailscale::whois" {
		t.Fatalf("called %s", rpc.got.FunctionID)
	}
	var payload map[string]string
	_ = json.Unmarshal(rpc.got.Payload, &payload)
	if payload["ip"] != "127.0.0.1:51234" || payload["capability"] != join.DefaultCapability {
		t.Fatalf("payload %v", payload)
	}
	if ok, _ := join.Admit(caller, nil); !ok {
		t.Fatalf("a granted caller was refused: %+v", caller)
	}
}

func TestWhoisTellsAnUnknownConnectionFromAMissingWorker(t *testing.T) {
	for _, c := range []struct {
		err  error
		want error
		text string
	}{
		{errors.New("remote error (invocation_failed): no match for IP:port 127.0.0.1:5000"), join.ErrNotOnTailnet, ""},
		{errors.New("remote error (function_not_found): tailscale::whois"), nil, "needs the tailscale worker"},
	} {
		_, err := whois(t.Context(), &whoisRPC{err: c.err}, "default", join.DefaultCapability, "127.0.0.1:5000")
		if c.want != nil && !errors.Is(err, c.want) {
			t.Errorf("%v: got %v", c.err, err)
		}
		if c.text != "" && (err == nil || !strings.Contains(err.Error(), c.text)) {
			t.Errorf("%v: got %v", c.err, err)
		}
	}
	_, err := whois(t.Context(), &whoisRPC{answer: `{}`}, "default", join.DefaultCapability, "127.0.0.1:5000")
	if !errors.Is(err, join.ErrNotOnTailnet) {
		t.Fatalf("an empty answer: %v", err)
	}
}

func TestTailnetJoinConfigIsChecked(t *testing.T) {
	c := DefaultConfig()
	c.TailnetJoin = &TailnetJoinConfig{Enabled: true}
	if err := c.Validate(); err != nil {
		t.Fatalf("default capability: %v", err)
	}
	if got := c.TailnetJoin.capability(); got != join.DefaultCapability {
		t.Fatalf("default capability is %q", got)
	}
	c.TailnetJoin.Capability = "not a capability"
	if c.Validate() == nil {
		t.Fatal("a bad capability was accepted")
	}
	c.TailnetJoin.Capability = ""
	c.TailnetJoin.Logins = []string{" "}
	if c.Validate() == nil {
		t.Fatal("a blank login was accepted")
	}
}
