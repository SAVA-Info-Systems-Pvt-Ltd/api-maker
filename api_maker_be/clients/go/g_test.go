package apimaker

// Tests of g : what a call sends and gives (plain JSON, the typed answers of the package am, *am.Errors), streams, how
// the engine is found, and that the package am is the runner's. A fake engine answers here ; g_live_test.go runs calls
// on a real one.

import (
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"net/http/httptest"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/sava-info-systems/api-maker-client/v4/am"
)

// asked is a call the fake engine was made.
type asked struct {
	call    string
	args    []any
	headers http.Header
}

// fake is a fake engine : answer gives a value (sent as JSON), a []string (the lines of a stream) or a
// fakeStatus.
type fake struct {
	server *httptest.Server
	lock   sync.Mutex
	asked  []asked
}

type fakeStatus struct {
	status int
	text   string
}

func newFake(t *testing.T, answer func(call string, args []any) any) *fake {
	t.Helper()
	made := &fake{}
	made.server = httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		body, _ := io.ReadAll(r.Body)
		var args []any
		if len(body) > 0 {
			_ = json.Unmarshal(body, &args)
		}
		call := strings.TrimPrefix(r.URL.Path, "/am/v1/sys/")
		made.lock.Lock()
		made.asked = append(made.asked, asked{call: call, args: args, headers: r.Header.Clone()})
		made.lock.Unlock()
		switch said := answer(call, args).(type) {
		case []string:
			w.Header().Set("content-type", "application/x-ndjson; charset=utf-8")
			flusher, _ := w.(http.Flusher)
			for _, line := range said {
				if _, err := io.WriteString(w, line+"\n"); err != nil {
					return
				}
				if flusher != nil {
					flusher.Flush()
				}
				time.Sleep(2 * time.Millisecond)
			}
		case fakeStatus:
			w.Header().Set("content-type", "text/html")
			w.WriteHeader(said.status)
			_, _ = io.WriteString(w, said.text)
		default:
			text, _ := json.Marshal(said)
			w.Header().Set("content-type", "application/json")
			_, _ = w.Write(text)
		}
	}))
	t.Cleanup(made.server.Close)
	return made
}

func (f *fake) calls() []asked {
	f.lock.Lock()
	defer f.lock.Unlock()
	return append([]asked{}, f.asked...)
}

// quiet takes the variables of the machine away from a test.
func quiet(t *testing.T) {
	for _, name := range []string{"SUPABASE_URL", "SUPABASE_SECRET_KEY", "SUPABASE_SERVICE_ROLE_KEY", "API_MAKER", "API_MAKER_PROJECT", "AM_ENGINE_PATH"} {
		t.Setenv(name, "")
	}
}

func remoteG(f *fake) *G {
	return NewG(GOptions{URL: f.server.URL, Key: "sb_secret_test"})
}

func TestNothingIsReachedBeforeTheFirstCallWhichPostsItsArguments(t *testing.T) {
	quiet(t)
	f := newFake(t, func(string, []any) any {
		return map[string]any{"ok": true, "value": []any{map[string]any{"id": 1, "name": "pen"}}}
	})
	g := remoteG(f)
	if len(f.calls()) != 0 {
		t.Fatal("reached at once")
	}
	rows, err := g.Sys.Db.Gen.GetAllGen(am.GetAll{Instance: "supabase", Database: "postgres", Collection: "public.products", Limit: 2, Sort: "-id"})
	if err != nil || len(rows) != 1 || rows[0].String("name") != "pen" || rows[0].Int("id") != 1 {
		t.Fatalf("%v %v", rows, err)
	}
	call := f.calls()[0]
	if call.call != "db.gen.getAllGen" || call.headers.Get("apikey") != "sb_secret_test" || call.headers.Get("authorization") != "" {
		t.Fatalf("%+v", call)
	}
	if call.headers.Get("x-am-values") != "" {
		t.Fatal("plain JSON, the values of Go")
	}
	sent, _ := json.Marshal(call.args)
	if string(sent) != `[{"collection":"public.products","database":"postgres","instance":"supabase","queryParams":{"limit":2,"sort":"-id"}}]` {
		t.Fatalf("sent %s", sent)
	}
	if _, err := g.Sys.Db.Gen.Full.CountGen(am.Count{Instance: "i", Database: "d", Collection: "c"}); err != nil {
		t.Fatal(err)
	}
	last := f.calls()[1].args
	if mark, _ := last[len(last)-1].(map[string]any); mark["$full"] != true {
		t.Fatalf("a whole answer is asked for by a last argument of its own : %v", last)
	}
	info, err := g.Engine()
	if err != nil || info != (EngineInfo{API: f.server.URL, Attached: false}) {
		t.Fatalf("%+v %v", info, err)
	}
}

func TestACallWhichFailsGivesItsErrors(t *testing.T) {
	quiet(t)
	f := newFake(t, func(call string, args []any) any {
		if call == "db.getAll" {
			return map[string]any{"ok": false, "errors": []any{map[string]any{"code": 400, "message": "Schema is not defined for this collection 'x'."}}}
		}
		return fakeStatus{status: 404, text: "<html>Not Found</html>"}
	})
	g := remoteG(f)
	_, err := g.Sys.Db.GetAll(am.GetAll{Instance: "supabase", Database: "postgres", Collection: "x"})
	var refused *am.Errors
	if !errors.As(err, &refused) || refused.Code() != 400 || !strings.Contains(refused.Error(), "Schema is not defined") {
		t.Fatalf("%v", err)
	}
	_, err = g.Sys.Cache.GetKey("k")
	if !errors.As(err, &refused) || refused.Code() != 404 || !strings.Contains(refused.Error(), "it needs API Maker 4.7 or newer") {
		t.Fatalf("%v", err)
	}
	f.server.Close()
	_, err = g.Sys.Cache.GetKey("k")
	if !errors.As(err, &refused) || refused.Code() != 503 || !strings.Contains(refused.Error(), "did not answer") {
		t.Fatalf("%v", err)
	}
}

func streamFake(t *testing.T) *fake {
	cases := map[string]any{
		"rows":    []string{`{"rows":[{"id":1},{"id":2}]}`, `{"to":3,"rows":[{"id":3}]}`, `{"done":{"ok":true,"value":null}}`},
		"refused": map[string]any{"ok": false, "errors": []any{map[string]any{"code": 404, "message": "No table"}}},
		"broke":   []string{`{"rows":[{"id":1}]}`, `{"done":{"ok":false,"errors":[{"code":500,"message":"The connection broke"}]}}`},
		"cut":     []string{`{"rows":[{"id":1}]}`},
	}
	many := []string{}
	for index := 0; index < 100; index++ {
		many = append(many, fmt.Sprintf(`{"rows":[{"id":%d}]}`, index))
	}
	cases["many"] = append(many, `{"done":{"ok":true}}`)
	return newFake(t, func(call string, args []any) any {
		query, _ := args[0].(map[string]any)
		return cases[query["case"].(string)]
	})
}

func TestTheRowsOfAStreamReachTheFunctionOneByOne(t *testing.T) {
	quiet(t)
	f := streamFake(t)
	g := remoteG(f)
	seen := []int64{}
	err := g.Sys.Db.Gen.QueryByStreamGen(am.Query{Instance: "i", Other: map[string]any{"case": "rows"}}, func(row am.M) error {
		seen = append(seen, row.Int("id"))
		return nil
	})
	if err != nil || fmt.Sprint(seen) != "[1 2 3]" {
		t.Fatalf("%v %v", seen, err)
	}
	call := f.calls()[0]
	if call.call != "db.gen.queryByStreamGen" || len(call.args) != 1 {
		t.Fatalf("the function stays here : %+v", call)
	}
}

func TestAStreamWhichFailsGivesItsErrors(t *testing.T) {
	quiet(t)
	g := remoteG(streamFake(t))
	var refused *am.Errors
	err := g.Sys.Db.GetAllByStream(am.GetAll{Instance: "i", Other: map[string]any{"case": "refused"}}, func(am.M) error { return nil })
	if !errors.As(err, &refused) || refused.Error() != "No table" {
		t.Fatalf("%v", err)
	}
	seen := 0
	err = g.Sys.Db.QueryByStream(am.Query{Instance: "i", Other: map[string]any{"case": "broke"}}, func(am.M) error { seen++; return nil })
	if !errors.As(err, &refused) || refused.Error() != "The connection broke" || seen != 1 {
		t.Fatalf("%v %d", err, seen)
	}
	err = g.Sys.Db.GetAllByStream(am.GetAll{Instance: "i", Other: map[string]any{"case": "cut"}}, func(am.M) error { return nil })
	if !errors.As(err, &refused) || !strings.Contains(refused.Error(), "stopped before the end of the rows") {
		t.Fatalf("%v", err)
	}
}

func TestWhatTheFunctionReturnsAsAnErrorEndsTheCall(t *testing.T) {
	quiet(t)
	g := remoteG(streamFake(t))
	enough := errors.New("enough")
	taken := 0
	err := g.Sys.Db.Gen.GetAllByStreamGen(am.GetAll{Instance: "i", Other: map[string]any{"case": "many"}}, func(row am.M) error {
		taken++
		if row.Int("id") == 2 {
			return enough
		}
		return nil
	})
	if !errors.Is(err, enough) || taken != 3 {
		t.Fatalf("%v %d", err, taken)
	}
	seen := 0
	if err := g.Sys.Db.Gen.QueryByStreamGen(am.Query{Other: map[string]any{"case": "rows"}}, func(am.M) error { seen++; return nil }); err != nil || seen != 3 {
		t.Fatalf("the next call : %v %d", err, seen)
	}
}

// app is an app with an api_maker folder.
func app(t *testing.T) string {
	t.Helper()
	root := t.TempDir()
	if err := os.MkdirAll(filepath.Join(root, "api_maker"), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(root, "api_maker", "config.toml"), []byte("[project]\nname = \"demo\"\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	return root
}

func TestTheEngineOfTheFolderRunsInThisProcessWithoutItsLibraryTheCallSaysWhereItLooks(t *testing.T) {
	if libraryLoaded() {
		t.Skip("the library of the engine is loaded in this process already (a live test ran) : it is loaded once")
	}
	quiet(t)
	root := app(t)
	t.Setenv("AM_ENGINE_LIBRARY", filepath.Join(root, "nowhere", LibraryFile()))
	_, err := NewG(GOptions{Cwd: root}).Sys.Cache.GetKey("k")
	var errs *am.Errors
	// Built without cgo, the library can not be loaded at all : that is what is said then.
	if !errors.As(err, &errs) || len(errs.List) != 1 || !(strings.Contains(err.Error(), "nowhere") || strings.Contains(err.Error(), "CGO_ENABLED")) {
		t.Fatalf("%v", err)
	}
	t.Setenv("SUPABASE_URL", "http://localhost:54321")
	t.Setenv("SUPABASE_SECRET_KEY", "sb_secret_env")
	if _, err := NewG(GOptions{Cwd: root}).Sys.Cache.GetKey("k"); err == nil || !(strings.Contains(err.Error(), "AM_ENGINE_LIBRARY") || strings.Contains(err.Error(), "CGO_ENABLED")) {
		t.Fatalf("a local URL is the folder's too : %v", err)
	}
}

func TestAURLOfAnotherMachineAndRemoteModeGoOverHTTPWithTheSecretKey(t *testing.T) {
	quiet(t)
	f := newFake(t, func(string, []any) any { return map[string]any{"ok": true, "value": "2"} })
	root := app(t)
	t.Setenv("AM_ENGINE_LIBRARY", filepath.Join(root, "nowhere", LibraryFile()))
	t.Setenv("SUPABASE_URL", "http://localhost:54321")
	t.Setenv("SUPABASE_SECRET_KEY", "sb_secret_env")
	remote := NewG(GOptions{Cwd: root, Engine: "remote", URL: f.server.URL})
	if value, err := remote.Sys.Cache.GetKey("k"); err != nil || value == nil || *value != "2" {
		t.Fatalf("%v %v", value, err)
	}
	if key := f.calls()[len(f.calls())-1].headers.Get("apikey"); key != "sb_secret_env" {
		t.Fatal("remote mode : the URL and the key of the environment")
	}
	if info, _ := remote.Engine(); info.InProcess || info.Attached || info.API != f.server.URL {
		t.Fatalf("%+v", info)
	}
	t.Setenv("SUPABASE_URL", f.server.URL)
	t.Setenv("SUPABASE_SECRET_KEY", "")
	t.Setenv("SUPABASE_SERVICE_ROLE_KEY", "eyJ.role")
	_, _ = NewG(GOptions{Cwd: t.TempDir()}).Sys.Cache.GetKey("k")
	if key := f.calls()[len(f.calls())-1].headers.Get("apikey"); key != "eyJ.role" {
		t.Fatalf("no folder : the URL, with the legacy key (%s)", key)
	}
}

func TestNoEngineNoKeyOrAPIMakerOffSayWhatToDo(t *testing.T) {
	quiet(t)
	empty := t.TempDir()
	for _, one := range []struct {
		g    *G
		said string
	}{
		{NewG(GOptions{Cwd: empty}), "No engine for g"},
		{NewG(GOptions{Cwd: empty, Engine: "local"}), "No api_maker folder"},
		{NewG(GOptions{URL: "https://api.example.com"}), "No secret key"},
		{NewG(GOptions{Engine: "cloud"}), "not \"cloud\""},
	} {
		if _, err := one.g.Sys.Cache.GetKey("k"); err == nil || !strings.Contains(err.Error(), one.said) {
			t.Errorf("%s : %v", one.said, err)
		}
	}
	t.Setenv("API_MAKER", "off")
	if _, err := NewG(GOptions{URL: "http://127.0.0.1:9", Key: "k"}).Sys.Cache.GetKey("k"); err == nil || !strings.Contains(err.Error(), "API_MAKER=off") {
		t.Errorf("%v", err)
	}
}

// The package am makes the calls of g.Sys of the runner of JavaScript, every one and no other (clients/g_library.py).
func TestThePackageAmMakesTheCallsOfTheRunner(t *testing.T) {
	python, err := exec.LookPath("python3")
	if err != nil {
		t.Skip("no python3 : python3 clients/g_library.py check")
	}
	said, err := exec.Command(python, filepath.Join("..", "g_library.py"), "check").CombinedOutput()
	if err != nil {
		t.Fatalf("python3 clients/g_library.py check : %v\n%s", err, said)
	}
	for _, name := range []string{"am.go", "json.go", "typed.go"} {
		text, err := os.ReadFile(filepath.Join("am", name))
		if err != nil {
			t.Fatal(err)
		}
		if !strings.Contains("\n"+string(text), "\npackage am\n") {
			t.Errorf("am/%s is not of the package am", name)
		}
	}
}
