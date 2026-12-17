package apimaker

// g on a real engine : the engine of a project folder (AM_TEST_G_PROJECT, an api_maker folder), inside this process as
// an app runs it (AM_ENGINE_LIBRARY the library of the engine). A table of its own is made and dropped :
// public.am_g_live_go.
//
//	AM_TEST_G_PROJECT=/path/to/api_maker AM_ENGINE_LIBRARY=/path/to/libam_engine.so go test -run Live ./...

import (
	"errors"
	"os"
	"strings"
	"sync"
	"testing"

	"github.com/sava-info-systems/api-maker-client/v4/am"
)

func TestLiveCallsOfARealEngine(t *testing.T) {
	project := os.Getenv("AM_TEST_G_PROJECT")
	if project == "" {
		t.Skip("AM_TEST_G_PROJECT names no api_maker folder")
	}
	g := NewG(GOptions{Project: project, Engine: "local"})
	const table = "public.am_g_live_go"
	sql := func(text string, values ...any) []any {
		t.Helper()
		rows, err := g.Sys.System.ExecuteQuery(am.ExecuteQuery{Instance: "supabase", Database: "postgres", Query: am.M{"text": text, "values": append([]any{}, values...)}})
		if err != nil {
			t.Fatalf("%s : %v", text, err)
		}
		list, _ := rows.([]any)
		return list
	}
	sql("drop table if exists " + table)
	sql("create table " + table + " (id bigint generated always as identity primary key, name text not null, qty integer not null default 0, made_at timestamptz not null default now())")
	t.Cleanup(func() { sql("drop table if exists " + table) })

	where := am.GetAll{Instance: "supabase", Database: "postgres", Collection: table}
	saved, err := g.Sys.Db.Gen.SaveSingleOrMultipleGen(am.Save{Instance: "supabase", Database: "postgres", Collection: table, SaveData: []any{am.M{"name": "pen", "qty": 2}, am.M{"name": "ink", "qty": 5}}})
	if err != nil || len(saved.Rows) != 2 || saved.Rows[0].String("name") != "pen" {
		t.Fatalf("%+v %v", saved, err)
	}
	if !strings.HasPrefix(saved.Rows[0].String("made_at"), "20") {
		t.Fatalf("a date is its text in plain JSON : %v", saved.Rows[0])
	}
	rows, err := g.Sys.Db.Gen.GetAllGen(am.GetAll{Instance: "supabase", Database: "postgres", Collection: table, Find: am.M{"qty": am.M{"$gte": 2}}, Sort: "name", Select: "name,qty"})
	if err != nil || len(rows) != 2 || rows[0].String("name") != "ink" || rows[1].Int("qty") != 2 {
		t.Fatalf("%v %v", rows, err)
	}
	count, err := g.Sys.Db.Gen.CountGen(am.Count{Instance: "supabase", Database: "postgres", Collection: table})
	if err != nil || count != 2 {
		t.Fatalf("%v %v", count, err)
	}
	_, err = g.Sys.Db.GetAll(where)
	var refused *am.Errors
	if !errors.As(err, &refused) || refused.Code() != 400 || !strings.Contains(refused.Error(), "Schema is not defined") {
		t.Fatalf("a table without a schema of API Maker : %v", err)
	}

	sql("truncate " + table)
	sql("insert into " + table + " (name, qty) select 'row ' || n, n from generate_series(1, 2500) n")
	last, seen := int64(0), 0
	err = g.Sys.Db.Gen.QueryByStreamGen(am.Query{Instance: "supabase", Database: "postgres", Collection: table, Sort: "qty"}, func(row am.M) error {
		if row.Int("qty") <= last {
			return errors.New("out of order")
		}
		last = row.Int("qty")
		seen++
		return nil
	})
	if err != nil || seen != 2500 {
		t.Fatalf("%v %d", err, seen)
	}
	enough := errors.New("enough")
	taken := 0
	err = g.Sys.Db.Gen.GetAllByStreamGen(where, func(am.M) error {
		taken++
		if taken == 10 {
			return enough
		}
		return nil
	})
	if !errors.Is(err, enough) || taken != 10 {
		t.Fatalf("%v %d", err, taken)
	}

	var wait sync.WaitGroup
	counts := make([]int, 20)
	for index := range counts {
		wait.Add(1)
		go func(index int) {
			defer wait.Done()
			counts[index], _ = g.Sys.Db.Gen.CountGen(am.Count{Instance: "supabase", Database: "postgres", Collection: table})
		}(index)
	}
	wait.Wait()
	for _, one := range counts {
		if one != 2500 {
			t.Fatalf("side by side : %v", counts)
		}
	}

	sealed, err := g.Sys.System.Encrypt(am.M{"secret": "pen"})
	if err != nil {
		t.Fatal(err)
	}
	opened, err := g.Sys.System.Decrypt(sealed)
	if err != nil || am.AsM(opened).String("secret") != "pen" {
		t.Fatalf("%v %v", opened, err)
	}
	if _, err := g.Sys.Cache.SetKey("am-g-live-go", "kept", 60); err != nil {
		t.Fatal(err)
	}
	if kept, err := g.Sys.Cache.GetKey("am-g-live-go"); err != nil || kept == nil || *kept != "kept" {
		t.Fatalf("%v %v", kept, err)
	}
	if removed, err := g.Sys.Cache.RemoveKey("am-g-live-go"); err != nil || !removed {
		t.Fatalf("%v %v", removed, err)
	}
}
