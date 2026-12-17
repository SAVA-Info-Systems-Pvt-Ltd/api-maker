//go:build cgo

package apimaker

// The engine of a real project inside the process of the test, as an app runs it : net/http through HTTPClient (the
// requests of any Supabase client of Go), Storage, Auth, g, a socket of Realtime, many requests at once, and nothing
// of it on the network.
//
//	AM_TEST_LIBRARY_PROJECT=/path/to/api_maker AM_ENGINE_LIBRARY=/path/to/libam_engine.so go test -run Library ./...
//
// The project's migrations made public.notes (id, text, created_at ; readable by anyone ; in the publication of
// Realtime), as crates/am-library/tests/live.rs says.

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/sava-info-systems/api-maker-client/v4/am"
)

// TestMain closes the engines the tests opened, as an app does as it ends : the next run finds no lock of this one.
func TestMain(m *testing.M) {
	code := m.Run()
	CloseAll(30 * time.Second)
	os.Exit(code)
}

// noNetwork stands for http.DefaultTransport while the test runs : what reaches it went over the network.
type noNetwork struct{ used []string }

func (n *noNetwork) RoundTrip(request *http.Request) (*http.Response, error) {
	n.used = append(n.used, request.URL.String())
	return nil, errors.New("the network was used")
}

func TestLibraryTheEngineOfAProjectInThisProcess(t *testing.T) {
	project := os.Getenv("AM_TEST_LIBRARY_PROJECT")
	if project == "" || os.Getenv("AM_ENGINE_LIBRARY") == "" {
		t.Skip("AM_TEST_LIBRARY_PROJECT and AM_ENGINE_LIBRARY name no project and library")
	}
	folder, _ := filepath.Abs(project)
	network := &noNetwork{}
	before := http.DefaultTransport
	http.DefaultTransport = network
	defer func() { http.DefaultTransport = before }()

	engine, err := OpenEngine(folder, EngineOptions{})
	if err != nil {
		t.Fatal(err)
	}
	if again, _ := OpenEngine(folder, EngineOptions{}); again != engine {
		t.Fatal("one engine for a folder")
	}
	if _, err := OpenEngine(folder, EngineOptions{Listen: true}); err == nil || !strings.Contains(err.Error(), "the same way") {
		t.Fatalf("%v", err)
	}
	if err := engine.Wait(5 * time.Minute); err != nil {
		t.Fatal(err)
	}
	described, err := engine.Describe()
	if err != nil {
		t.Fatal(err)
	}
	keys := described["keys"].(map[string]any)
	service := keys["service_role"].(string)

	// The client the app gives its Supabase client : the engine in this process for a local URL.
	t.Setenv("API_MAKER_PROJECT", folder)
	client, err := HTTPClient("http://127.0.0.1:54321", Options{})
	if err != nil {
		t.Fatal(err)
	}
	if remote, _ := HTTPClient("https://api.example.com", Options{}); remote != http.DefaultClient {
		t.Fatal("a URL of another machine keeps the network")
	}
	do := func(method, path string, body any, headers map[string]string) (int, []byte) {
		t.Helper()
		var reader io.Reader
		if body != nil {
			switch given := body.(type) {
			case []byte:
				reader = bytes.NewReader(given)
			default:
				said, _ := json.Marshal(given)
				reader = bytes.NewReader(said)
			}
		}
		request, _ := http.NewRequest(method, "http://127.0.0.1:54321"+path, reader)
		request.Header.Set("apikey", service)
		request.Header.Set("authorization", "Bearer "+service)
		request.Header.Set("content-type", "application/json")
		for name, value := range headers {
			request.Header.Set(name, value)
		}
		response, err := client.Do(request)
		if err != nil {
			t.Fatal(err)
		}
		defer response.Body.Close()
		read, _ := io.ReadAll(response.Body)
		return response.StatusCode, read
	}
	text := fmt.Sprintf("from go %d %d", os.Getpid(), time.Now().UnixNano())
	status, body := do("POST", "/rest/v1/notes", map[string]string{"text": text}, map[string]string{"prefer": "return=representation"})
	if status != 201 || !strings.Contains(string(body), text) {
		t.Fatalf("%d %s", status, body)
	}
	var inserted []map[string]any
	_ = json.Unmarshal(body, &inserted)
	id := inserted[0]["id"]
	status, body = do("GET", fmt.Sprintf("/rest/v1/notes?select=text&id=eq.%v", id), nil, nil)
	if status != 200 || !strings.Contains(string(body), text) {
		t.Fatalf("%d %s", status, body)
	}
	if status, _ := do("GET", "/rest/v1/notes", nil, map[string]string{"apikey": "not-a-key", "authorization": ""}); status != 401 {
		t.Fatalf("no key : %d", status)
	}
	// Storage : a bucket, a file up and down.
	bucket := fmt.Sprintf("go-library-%d", os.Getpid())
	if status, body := do("POST", "/storage/v1/bucket", map[string]any{"name": bucket, "public": false}, nil); status != 200 {
		t.Fatalf("bucket : %d %s", status, body)
	}
	if status, body := do("POST", "/storage/v1/object/"+bucket+"/a.txt", []byte("hello, engine"), map[string]string{"content-type": "text/plain"}); status != 200 {
		t.Fatalf("upload : %d %s", status, body)
	}
	if status, body := do("GET", "/storage/v1/object/"+bucket+"/a.txt", nil, nil); status != 200 || string(body) != "hello, engine" {
		t.Fatalf("download : %d %s", status, body)
	}
	do("DELETE", "/storage/v1/object/"+bucket, map[string]any{"prefixes": []string{"a.txt"}}, nil)
	do("DELETE", "/storage/v1/bucket/"+bucket, nil, nil)
	// Auth : a user made by the service role, then signed in with its password.
	email := fmt.Sprintf("go-library-%d-%d@example.com", os.Getpid(), time.Now().Unix())
	status, body = do("POST", "/auth/v1/admin/users", map[string]any{"email": email, "password": "a strong password 1", "email_confirm": true}, nil)
	if status != 200 {
		t.Fatalf("user : %d %s", status, body)
	}
	var user map[string]any
	_ = json.Unmarshal(body, &user)
	anon := keys["anon"].(string)
	status, body = do("POST", "/auth/v1/token?grant_type=password", map[string]any{"email": email, "password": "a strong password 1"}, map[string]string{"apikey": anon, "authorization": "Bearer " + anon})
	if status != 200 || !strings.Contains(string(body), "access_token") {
		t.Fatalf("sign in : %d %s", status, body)
	}
	do("DELETE", "/auth/v1/admin/users/"+user["id"].(string), nil, nil)

	// Many requests at once : each goroutine waits, no thread of the system does.
	began := time.Now()
	var wait sync.WaitGroup
	failed := make(chan string, 200)
	for range 200 {
		wait.Add(1)
		go func() {
			defer wait.Done()
			request, _ := http.NewRequest("GET", "http://127.0.0.1:54321/rest/v1/notes?select=id&limit=1", nil)
			request.Header.Set("apikey", service)
			response, err := client.Do(request)
			if err != nil {
				failed <- err.Error()
				return
			}
			_, _ = io.Copy(io.Discard, response.Body)
			response.Body.Close()
			if response.StatusCode != 200 {
				failed <- response.Status
			}
		}()
	}
	wait.Wait()
	close(failed)
	for said := range failed {
		t.Fatal(said)
	}
	t.Logf("200 requests at once : %v", time.Since(began))

	// g : the same engine, its calls made by the library.
	g := NewG(GOptions{Project: folder, Engine: "local"})
	notes := am.GetAll{Instance: "supabase", Database: "postgres", Collection: "public.notes"}
	rows, err := g.Sys.Db.Gen.GetAllGen(notes)
	if err != nil || len(rows) == 0 {
		t.Fatalf("%v %v", rows, err)
	}
	streamed := 0
	if err := g.Sys.Db.Gen.GetAllByStreamGen(notes, func(am.M) error { streamed++; return nil }); err != nil || streamed != len(rows) {
		t.Fatalf("%d of %d : %v", streamed, len(rows), err)
	}
	if _, err := g.Sys.Db.Gen.GetAllGen(am.GetAll{Instance: "supabase", Database: "postgres", Collection: "public.no_such_table"}); err == nil {
		t.Fatal("a table which is not there is an error")
	}
	if info, _ := g.Engine(); !info.InProcess || info.API != "" {
		t.Fatalf("%+v", info)
	}

	// A socket of Realtime : a change of the table reaches it.
	ctx := context.Background()
	opened, err := engine.Socket(ctx, "/realtime/v1/websocket?apikey="+service+"&vsn=1.0.0", nil)
	if err != nil || opened.Status != 101 || !opened.Streamed {
		t.Fatalf("%+v %v", opened, err)
	}
	join, _ := json.Marshal(map[string]any{
		"topic": "realtime:notes", "event": "phx_join", "ref": "1", "join_ref": "1",
		"payload": map[string]any{"config": map[string]any{"postgres_changes": []any{map[string]any{"event": "INSERT", "schema": "public", "table": "notes"}}}, "access_token": service},
	})
	if !engine.Send(opened.Stream, join, false) {
		t.Fatal("the socket hears the join")
	}
	message := func(patience time.Duration) map[string]any {
		waited, cancel := context.WithTimeout(ctx, patience)
		defer cancel()
		kind, data, err := engine.Next(waited, opened.Stream)
		if err != nil || kind != PieceData {
			return nil
		}
		var said map[string]any
		_ = json.Unmarshal(data, &said)
		return said
	}
	if replied := message(30 * time.Second); replied == nil || replied["event"] != "phx_reply" {
		t.Fatalf("the join is answered : %v", replied)
	}
	var heard map[string]any
	changed := fmt.Sprintf("go realtime %d", os.Getpid())
	// The feed of the database may still be held by a process of an earlier run which ended without closing its
	// engine : its lock goes after 30 s, then this engine reads the changes.
	for tries := 0; tries < 140 && heard == nil; tries++ {
		do("POST", "/rest/v1/notes", map[string]string{"text": changed}, nil)
		for said := message(500 * time.Millisecond); said != nil; said = message(500 * time.Millisecond) {
			if said["event"] == "postgres_changes" {
				heard = said
				break
			}
		}
	}
	if heard == nil {
		t.Fatal("the change reached the socket")
	}
	engine.Drop(opened.Stream)
	if engine.Send(opened.Stream, []byte("{}"), false) {
		t.Fatal("a closed socket hears nothing")
	}
	do("DELETE", fmt.Sprintf("/rest/v1/notes?id=eq.%v", id), nil, nil)

	if len(network.used) != 0 {
		t.Fatalf("the network was used : %v", network.used)
	}
}
