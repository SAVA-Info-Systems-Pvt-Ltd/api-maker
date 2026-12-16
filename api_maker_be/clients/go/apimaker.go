// Package apimaker lets a Go app keep its Supabase client and talk to the API Maker engine of its api_maker/ folder.
//
//	url, err := apimaker.EngineURL(os.Getenv("SUPABASE_URL"), apimaker.Options{})
//	client, err := supabase.NewClient(url, os.Getenv("SUPABASE_ANON_KEY"), nil)
//
// For a local URL, the engine of ./api_maker is attached first (started when it does not run) and its address is given
// back ; API_MAKER=off gives the URL as it is. The rules are the ones of every adapter (clients/spec). The package needs
// nothing but Go's own library, so it goes with any Supabase client of Go.
package apimaker

import (
	"encoding/json"
	"errors"
	"fmt"
	"net/url"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"strings"
)

// Options say where the engine comes from, when the defaults do not fit.
type Options struct {
	// Engine is "auto" (the default : the engine of the folder for a local URL), "local" (always), "remote" (the URL
	// only) or "off" (plain Supabase).
	Engine string
	// Project is the api_maker folder (default ./api_maker, or API_MAKER_PROJECT).
	Project string
}

// Engine is what a running engine says of itself (.run/engine.json).
type Engine struct {
	PID     int               `json:"pid"`
	Version string            `json:"version"`
	Project string            `json:"project"`
	Folder  string            `json:"folder"`
	API     string            `json:"api"`
	Panel   string            `json:"panel"`
	Mail    string            `json:"mail"`
	Keys    map[string]string `json:"keys"`
}

// IsLocal says whether a URL is one of this machine, where an engine next to the app answers.
func IsLocal(address string) bool {
	parsed, err := url.Parse(address)
	if err != nil {
		return false
	}
	switch parsed.Hostname() {
	case "127.0.0.1", "localhost", "::1":
		return true
	}
	return false
}

// ProjectFolder is the api_maker folder of the app : the one named, else API_MAKER_PROJECT, else ./api_maker, from
// cwd (the current folder when empty). "" when it holds no config.toml.
func ProjectFolder(named, cwd string) string {
	if cwd == "" {
		cwd, _ = os.Getwd()
	}
	if named == "" {
		named = os.Getenv("API_MAKER_PROJECT")
	}
	if named == "" {
		named = "api_maker"
	}
	folder := named
	if !filepath.IsAbs(folder) {
		folder = filepath.Join(cwd, named)
	}
	if info, err := os.Stat(filepath.Join(folder, "config.toml")); err != nil || info.IsDir() {
		return ""
	}
	if absolute, err := filepath.Abs(folder); err == nil {
		return absolute
	}
	return folder
}

// EngineCommand is how the engine's commands are run : AM_ENGINE_PATH, else api_maker_be on the PATH (both take
// `project <verb>`), else the npm launcher (`npx --no-install api-maker <verb>`).
func EngineCommand() ([]string, error) {
	if named := os.Getenv("AM_ENGINE_PATH"); named != "" {
		return []string{named, "project"}, nil
	}
	if program, err := exec.LookPath("api_maker_be"); err == nil {
		return []string{program, "project"}, nil
	}
	npx := "npx"
	if runtime.GOOS == "windows" {
		npx = "npx.cmd"
	}
	if program, err := exec.LookPath(npx); err == nil {
		return []string{program, "--no-install", "api-maker"}, nil
	}
	return nil, errors.New("the API Maker engine is not found : set AM_ENGINE_PATH to an api_maker_be program, or install the engine package (npm install " + enginePackage + ")")
}

// Describe reads the description an engine printed : lines may come first, the JSON object starts at the first {.
func Describe(printed string) (Engine, error) {
	var engine Engine
	start := strings.Index(printed, "{")
	if start < 0 {
		return engine, fmt.Errorf("the engine did not describe itself : %s", strings.TrimSpace(printed))
	}
	if err := json.NewDecoder(strings.NewReader(printed[start:])).Decode(&engine); err != nil {
		return engine, fmt.Errorf("the description of the engine is no JSON : %w", err)
	}
	return engine, nil
}

// Attach gives the running engine of a folder, else one started : what its .run/engine.json says.
func Attach(folder string) (Engine, error) {
	command, err := EngineCommand()
	if err != nil {
		return Engine{}, err
	}
	arguments := append(append([]string{}, command[1:]...), "attach", "--json", "--dir="+folder)
	run := exec.Command(command[0], arguments...)
	var errorsSaid strings.Builder
	run.Stderr = &errorsSaid
	printed, err := run.Output()
	if err != nil {
		return Engine{}, fmt.Errorf("the engine could not be attached : %v %s", err, strings.TrimSpace(errorsSaid.String()))
	}
	return Describe(string(printed))
}

// EngineURL is the URL a Supabase client of the app is given : the engine of the folder's address when the mode and
// the URL say so (it is attached, started when it does not run), the URL as it is otherwise.
func EngineURL(supabaseURL string, options Options) (string, error) {
	mode := options.Engine
	if mode == "" {
		mode = "auto"
	}
	if os.Getenv("API_MAKER") == "off" {
		mode = "off"
	}
	if mode == "off" || mode == "remote" {
		return supabaseURL, nil
	}
	folder := ProjectFolder(options.Project, "")
	if folder == "" || (mode == "auto" && !IsLocal(supabaseURL)) {
		return supabaseURL, nil
	}
	engine, err := Attach(folder)
	if err != nil {
		return "", err
	}
	if engine.API == "" {
		return supabaseURL, nil
	}
	return engine.API, nil
}
