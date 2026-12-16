package apimaker

import (
	"encoding/json"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"testing"
)

// The decisions of every adapter (clients/spec/cases.json), against a fake engine program which says how it was
// called and describes an engine.
type cases struct {
	Local       []string `json:"local"`
	NotLocal    []string `json:"notLocal"`
	Description struct {
		Printed string `json:"printed"`
		API     string `json:"api"`
	} `json:"description"`
	EngineURL []struct {
		Name     string            `json:"name"`
		URL      string            `json:"url"`
		Env      map[string]string `json:"env"`
		Options  map[string]string `json:"options"`
		Folder   any               `json:"folder"`
		Attaches bool              `json:"attaches"`
	} `json:"engineUrl"`
	EngineCommand []struct {
		Name    string   `json:"name"`
		Named   bool     `json:"named"`
		OnPath  []string `json:"onPath"`
		Command []string `json:"command"`
	} `json:"engineCommand"`
}

func readCases(t *testing.T) cases {
	t.Helper()
	text, err := os.ReadFile(filepath.Join("..", "spec", "cases.json"))
	if err != nil {
		t.Fatal(err)
	}
	var read cases
	if err := json.Unmarshal(text, &read); err != nil {
		t.Fatal(err)
	}
	return read
}

func TestLocalURLsAreTheOnesOfThisMachine(t *testing.T) {
	read := readCases(t)
	for _, address := range read.Local {
		if !IsLocal(address) {
			t.Errorf("%s is local", address)
		}
	}
	for _, address := range read.NotLocal {
		if IsLocal(address) {
			t.Errorf("%s is not local", address)
		}
	}
}

func TestADescriptionIsReadAfterWhatCameFirst(t *testing.T) {
	read := readCases(t)
	engine, err := Describe(read.Description.Printed)
	if err != nil || engine.API != read.Description.API || engine.PID != 7 || engine.Keys["publishable"] != "sb_publishable_x" {
		t.Fatalf("%+v %v", engine, err)
	}
	if _, err := Describe("nothing"); err == nil {
		t.Fatal("no description is an error")
	}
}

func TestEveryDecisionOfTheSpec(t *testing.T) {
	if runtime.GOOS == "windows" {
		t.Skip("the fake engine is a shell script")
	}
	read := readCases(t)
	for _, one := range read.EngineURL {
		t.Run(one.Name, func(t *testing.T) {
			root := t.TempDir()
			folder := ""
			switch named := one.Folder.(type) {
			case bool:
				if named {
					folder = filepath.Join(root, "api_maker")
				}
			case string:
				folder = filepath.Join(root, named)
			}
			if folder != "" {
				if err := os.MkdirAll(folder, 0o755); err != nil {
					t.Fatal(err)
				}
				if err := os.WriteFile(filepath.Join(folder, "config.toml"), []byte("[project]\nname = \"demo\"\n"), 0o644); err != nil {
					t.Fatal(err)
				}
			}
			program := filepath.Join(root, "api_maker_be")
			script := "#!/bin/sh\necho \"$*\" > \"" + root + "/called\"\nprintf '%s' '" + strings.ReplaceAll(read.Description.Printed, "'", "'\\''") + "'\n"
			if err := os.WriteFile(program, []byte(script), 0o755); err != nil {
				t.Fatal(err)
			}
			t.Setenv("AM_ENGINE_PATH", program)
			t.Setenv("API_MAKER", "")
			t.Setenv("API_MAKER_PROJECT", "")
			// <root> is the temporary folder of the case : a folder named by its full path.
			rooted := func(value string) string { return strings.ReplaceAll(value, "<root>", root) }
			for name, value := range one.Env {
				t.Setenv(name, rooted(value))
			}
			cwd, _ := os.Getwd()
			if err := os.Chdir(root); err != nil {
				t.Fatal(err)
			}
			defer os.Chdir(cwd)
			got, err := EngineURL(one.URL, Options{Engine: rooted(one.Options["engine"]), Project: rooted(one.Options["project"])})
			if err != nil {
				t.Fatal(err)
			}
			called, _ := os.ReadFile(filepath.Join(root, "called"))
			if one.Attaches {
				if got != read.Description.API {
					t.Fatalf("the engine's address, not %s", got)
				}
				resolved, _ := filepath.EvalSymlinks(folder)
				said := strings.TrimSpace(string(called))
				if said != "project attach --json --dir="+folder && said != "project attach --json --dir="+resolved {
					t.Fatalf("called with %q", said)
				}
			} else {
				if got != one.URL {
					t.Fatalf("the URL as it is, not %s", got)
				}
				if len(called) != 0 {
					t.Fatalf("nothing is started, it was called with %s", called)
				}
			}
		})
	}
}

func TestAnEngineWhichFailsSaysWhy(t *testing.T) {
	if runtime.GOOS == "windows" {
		t.Skip("the fake engine is a shell script")
	}
	root := t.TempDir()
	program := filepath.Join(root, "api_maker_be")
	// More than a pipe holds goes to the errors first : the engine is never left waiting for its reader.
	script := "#!/bin/sh\nhead -c 200000 /dev/zero | tr '\\0' 'x' >&2\necho >&2\necho 'the port is taken' >&2\nexit 3\n"
	if err := os.WriteFile(program, []byte(script), 0o755); err != nil {
		t.Fatal(err)
	}
	t.Setenv("AM_ENGINE_PATH", program)
	if _, err := Attach(root); err == nil || !strings.HasSuffix(err.Error(), "the port is taken") {
		t.Fatalf("%.200v", err)
	}
}

func TestTheEngineIsFoundInItsOrder(t *testing.T) {
	if runtime.GOOS == "windows" {
		t.Skip("the names of the programs differ on Windows")
	}
	for _, one := range readCases(t).EngineCommand {
		t.Run(one.Name, func(t *testing.T) {
			root := t.TempDir()
			path := filepath.Join(root, "bin")
			if err := os.MkdirAll(path, 0o755); err != nil {
				t.Fatal(err)
			}
			for _, program := range one.OnPath {
				if err := os.WriteFile(filepath.Join(path, program), []byte("#!/bin/sh\nexit 0\n"), 0o755); err != nil {
					t.Fatal(err)
				}
			}
			named := filepath.Join(root, "named", "api_maker_be")
			if one.Named {
				t.Setenv("AM_ENGINE_PATH", named)
			} else {
				t.Setenv("AM_ENGINE_PATH", "")
			}
			t.Setenv("PATH", path)
			got, err := EngineCommand()
			if one.Command == nil {
				if err == nil || !strings.Contains(err.Error(), "engine is not found") || !strings.Contains(err.Error(), "AM_ENGINE_PATH") || !strings.Contains(err.Error(), "npm install "+enginePackage) {
					t.Fatalf("an error which says what to do, not %q %v", got, err)
				}
				return
			}
			if err != nil {
				t.Fatal(err)
			}
			replacer := strings.NewReplacer("<named>", named, "<path>", path)
			want := make([]string, len(one.Command))
			for i, part := range one.Command {
				want[i] = replacer.Replace(part)
			}
			if strings.Join(got, "\x00") != strings.Join(want, "\x00") {
				t.Fatalf("%q, not %q", got, want)
			}
		})
	}
}
