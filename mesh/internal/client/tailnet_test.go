package client

import (
	"context"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"testing"

	"github.com/iii-hq/workers/mesh/internal/join"
	"github.com/iii-hq/workers/mesh/internal/meshnet"
)

func TestTailnetIsAJoinValue(t *testing.T) {
	if err := (Config{Join: JoinTailnet}).Validate(); err != nil {
		t.Fatal(err)
	}
	if (Config{Join: "XXXX-XXXX"}).Validate() == nil {
		t.Fatal("a literal code was accepted")
	}
}

// A machine that joined by its tailnet identity and then left stays out:
// every request would give it a fresh token, so the leave holds until
// client.join is cleared and set back to tailnet.
func TestTailnetJoinUsesTheHubTokenAndALeaveHolds(t *testing.T) {
	requests := 0
	hub := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path != join.TailnetPath || r.Method != http.MethodPost {
			http.NotFound(w, r)
			return
		}
		requests++
		_, _ = w.Write([]byte(`{"token":"iiimj_from-the-hub"}`))
	}))
	defer hub.Close()

	dir := t.TempDir()
	var enrolledWith []string
	boot := func() *runner {
		return &runner{o: Options{Version: "0.1.0"}, dir: dir, bridge: NewBridge(&fakeLocal{}, "local"),
			enroll: func(_ context.Context, _ Config, value string) (joinState, bool, error) {
				enrolledWith = append(enrolledWith, value)
				return joinState{}, true, context.Canceled
			}}
	}
	tailnet := Config{Join: JoinTailnet, HubURL: hub.URL}

	r := boot()
	r.start(t.Context(), tailnet)
	if requests != 1 || len(enrolledWith) != 1 || enrolledWith[0] != "iiimj_from-the-hub" {
		t.Fatalf("join: requests %d, enrolled with %v", requests, enrolledWith)
	}

	// Joined by tailnet, then removed by the hub and left.
	st := joinState{RequestedName: "laptop", JoinDigest: joinDigest(JoinTailnet)}
	if err := savePrivate(dir, "join.json", st); err != nil {
		t.Fatal(err)
	}
	if err := os.MkdirAll(filepath.Join(dir, "mesh"), 0700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(dir, "mesh", meshnet.Removed), nil, 0600); err != nil {
		t.Fatal(err)
	}
	r = boot()
	r.start(t.Context(), tailnet)
	if _, err := r.leave(t.Context()); err != nil {
		t.Fatal(err)
	}
	before := requests
	r.start(t.Context(), tailnet)
	if s := r.status(); s.State != leftState || requests != before {
		t.Fatalf("after leave: %+v, requests %d", s, requests-before)
	}

	// Cleared, then set back: it joins again.
	r.start(t.Context(), Config{HubURL: hub.URL})
	r.start(t.Context(), tailnet)
	if requests != before+1 {
		t.Fatalf("set back to tailnet: requests %d", requests-before)
	}
}
