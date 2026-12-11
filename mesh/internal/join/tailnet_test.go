package join

import (
	"context"
	"encoding/json"
	"errors"
	"net/http"
	"net/http/httptest"
	"testing"
	"time"
)

func grant(s string) []json.RawMessage { return []json.RawMessage{json.RawMessage(s)} }

func TestAdmitFollowsThePolicyThenTheLoginList(t *testing.T) {
	cases := []struct {
		name   string
		caller Caller
		logins []string
		want   bool
	}{
		{"granted", Caller{Login: "a@example.com", Grants: grant(`{"join":true}`)}, nil, true},
		{"granted, tagged", Caller{Tags: []string{"tag:server"}, Grants: grant(`{"join":true}`)}, nil, true},
		{"a grant without join", Caller{Login: "a@example.com", Grants: grant(`{"join":false}`)}, nil, false},
		{"listed owner, untagged", Caller{Login: "a@example.com"}, []string{"a@example.com"}, true},
		{"listed owner, tagged", Caller{Login: "a@example.com", Tags: []string{"tag:tv"}}, []string{"a@example.com"}, false},
		{"someone else's machine", Caller{Login: "b@example.com"}, []string{"a@example.com"}, false},
		{"nothing configured", Caller{Login: "a@example.com"}, nil, false},
	}
	for _, c := range cases {
		if got, why := Admit(c.caller, c.logins); got != c.want {
			t.Errorf("%s: got %v (%s), want %v", c.name, got, why, c.want)
		}
	}
}

func handler(identify func(context.Context, string) (Caller, error), issued *int) http.Handler {
	return TailnetHandler(identify, func() []string { return nil }, func() (string, error) {
		*issued++
		return "iiimj_test-token", nil
	}, NewLimit(10, 10*time.Minute, time.Now), t0Log)
}

func t0Log(string, ...any) {}

func TestTailnetJoinIssuesATokenOnlyToAGrantedCaller(t *testing.T) {
	issued := 0
	var seen string
	granted := true
	srv := httptest.NewServer(handler(func(_ context.Context, remote string) (Caller, error) {
		seen = remote
		if !granted {
			return Caller{Node: "tv", Tags: []string{"tag:appliance"}}, nil
		}
		return Caller{Node: "laptop", Login: "a@example.com", Grants: grant(`{"join":true}`)}, nil
	}, &issued))
	defer srv.Close()

	token, err := RequestTailnet(t.Context(), srv.URL+"/")
	if err != nil || token != "iiimj_test-token" || issued != 1 {
		t.Fatalf("granted: %q %v issued=%d", token, err, issued)
	}
	if seen == "" {
		t.Fatal("the caller was identified from nothing")
	}

	granted = false
	_, err = RequestTailnet(t.Context(), srv.URL)
	var refused RefusedError
	if !errors.As(err, &refused) || issued != 1 {
		t.Fatalf("not granted: %v issued=%d", err, issued)
	}
}

func TestTailnetJoinRefusesAConnectionFromOffTheTailnet(t *testing.T) {
	issued := 0
	srv := httptest.NewServer(handler(func(context.Context, string) (Caller, error) {
		return Caller{}, ErrNotOnTailnet
	}, &issued))
	defer srv.Close()
	// A forwarding header is the caller's to write: it changes nothing.
	req, _ := http.NewRequest(http.MethodPost, srv.URL+TailnetPath, nil)
	req.Header.Set("X-Forwarded-For", "100.64.0.9")
	res, err := http.DefaultClient.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	res.Body.Close()
	if res.StatusCode != http.StatusForbidden || issued != 0 {
		t.Fatalf("got %d, issued %d", res.StatusCode, issued)
	}
}

func TestTailnetJoinCountsEveryRequestAgainstTheLimit(t *testing.T) {
	issued := 0
	srv := httptest.NewServer(handler(func(context.Context, string) (Caller, error) {
		return Caller{Node: "x", Login: "b@example.com"}, nil
	}, &issued))
	defer srv.Close()
	last := 0
	for range 11 {
		res, err := http.Post(srv.URL+TailnetPath, "application/json", nil)
		if err != nil {
			t.Fatal(err)
		}
		res.Body.Close()
		last = res.StatusCode
	}
	if last != http.StatusTooManyRequests {
		t.Fatalf("the eleventh request answered %d", last)
	}
}

func TestTailnetJoinIsPostOnlyAndSaysWhenItCannotAsk(t *testing.T) {
	issued := 0
	srv := httptest.NewServer(handler(func(context.Context, string) (Caller, error) {
		return Caller{}, errors.New("engine down")
	}, &issued))
	defer srv.Close()
	res, err := http.Get(srv.URL + TailnetPath)
	if err != nil {
		t.Fatal(err)
	}
	res.Body.Close()
	if res.StatusCode != http.StatusMethodNotAllowed {
		t.Fatalf("GET answered %d", res.StatusCode)
	}
	if _, err = RequestTailnet(t.Context(), srv.URL); err == nil {
		t.Fatal("an engine that cannot be asked admitted the caller")
	}
}
