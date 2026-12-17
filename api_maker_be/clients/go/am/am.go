// Package am is the library of g in Go : the calls of g.Sys with their types (typed.go, written from types.ts), the
// values of JSON and the errors. The app gets g from apimaker.NewG : what a call takes is a struct of its own
// ([GetAll], [GetById], [Query]…), what it answers has a type : rows are a []M. The values are plain JSON : an
// object is an [M], a list is a []any, a number is a float64.
package am

import (
	"encoding/base64"
	"encoding/json"
	"errors"
	"fmt"
	"math"
	"os"
	"reflect"
	"slices"
	"strings"
	"sync"
	"sync/atomic"
)

// M is an object of JSON.
type M map[string]any

// AsM is a value as an object : the object it is, else an empty one.
func AsM(value any) M {
	switch object := value.(type) {
	case M:
		return object
	case map[string]any:
		return M(object)
	}
	return M{}
}

// Get is the value of a key : nil when it is not there.
func (m M) Get(key string) any { return m[key] }

// Map is the object at a key : nil when there is none. Changing it changes the object it is in.
func (m M) Map(key string) M {
	switch object := m[key].(type) {
	case M:
		return object
	case map[string]any:
		return M(object)
	}
	return nil
}

// List is the list at a key : nil when there is none.
func (m M) List(key string) []any {
	list, _ := m[key].([]any)
	return list
}

// String is the text at a key : "" when it is no text.
func (m M) String(key string) string {
	text, _ := m[key].(string)
	return text
}

// Float is the number at a key : 0 when it is no number.
func (m M) Float(key string) float64 { return asFloat(m[key]) }

// Int is the number at a key as a whole number : 0 when it is no number.
func (m M) Int(key string) int64 { return int64(m.Float(key)) }

// Bool is whether the value at a key is true.
func (m M) Bool(key string) bool {
	value, _ := m[key].(bool)
	return value
}

// ───────────────────────────────────────── errors ─────────────────────────────────────────

// Errors are what a call of `g.Sys` answers when it fails, and what code returns to answer with
// errors.
type Errors struct {
	// The errors as JSON : objects with a code and a message.
	List []M
}

// Code is the code of the first error : 500 when it has none.
func (e *Errors) Code() int {
	if len(e.List) == 0 || e.List[0]["code"] == nil {
		return 500
	}
	return int(e.List[0].Int("code"))
}

// Details are the errors, each with what it says : its code, its message, its field, its type.
func (e *Errors) Details() []ResponseError {
	details := make([]ResponseError, len(e.List))
	for index, item := range e.List {
		details[index] = responseErrorOf(item)
	}
	return details
}

func (e *Errors) Error() string {
	if len(e.List) == 0 {
		return "Error in code."
	}
	if message, ok := e.List[0]["message"].(string); ok {
		return message
	}
	return fmt.Sprint(e.List[0]["message"])
}

// Fail is an error the API answers with : `return nil, am.Fail(409, "The order is closed.")`.
func Fail(code int, message string) error {
	return &Errors{List: []M{{"code": code, "message": message}}}
}

// ───────────────────────────────────────── frames ─────────────────────────────────────────

var (
	frames      *os.File
	framesLock  sync.Mutex
	sequence    atomic.Int64
	pending     sync.Map // id of a call → chan M
	rowTakers   sync.Map // the name a function of rows was given → func(any) error
	rowSequence atomic.Int64
)

// Start is for the runner : the frames are written to `out`.
func Start(out *os.File) { frames = out }

// plain is a value as JSON can hold it : a number which is no number is null.
func plain(value any, depth int) any {
	if depth > 200 {
		panic("the value is nested too deep to be written as JSON : does it contain itself?")
	}
	switch v := value.(type) {
	case float64:
		if math.IsNaN(v) || math.IsInf(v, 0) {
			return nil
		}
	case float32:
		if math.IsNaN(float64(v)) || math.IsInf(float64(v), 0) {
			return nil
		}
	case M:
		out := make(map[string]any, len(v))
		for key, item := range v {
			out[key] = plain(item, depth+1)
		}
		return out
	case map[string]any:
		out := make(map[string]any, len(v))
		for key, item := range v {
			out[key] = plain(item, depth+1)
		}
		return out
	case []any:
		out := make([]any, len(v))
		for index, item := range v {
			out[index] = plain(item, depth+1)
		}
		return out
	case error:
		if _, ok := v.(json.Marshaler); !ok {
			return ErrorOf(v, nil)
		}
	}
	return value
}

// The agent of the sandbox (the core of the server in the process of the runner), when the runner handed it the pipe
// to its backend : how a message is said through it, and how a call of `g.Sys` is made of it in this process, to be
// answered later under its number.
var (
	agentSays  func(local bool, frame []byte)
	agentCalls func(local bool, run uint64, api string, args []byte, id uint64) bool
	answers    sync.Map // number of a call the agent answers → chan []byte
)

// Attach is for the runner : its agent has the pipe from now on. Every message is said through it, and it answers
// the calls of the runs which are its own.
func Attach(says func(local bool, frame []byte), calls func(local bool, run uint64, api string, args []byte, id uint64) bool) {
	agentSays, agentCalls = says, calls
}

// Answered is for the runner : the agent answered the call it was made under `id`.
func Answered(id uint64, answer []byte) {
	if waiting, ok := answers.LoadAndDelete(id); ok {
		waiting.(chan []byte) <- answer
	}
}

// SendText is for the runner : one frame for the backend.
func SendText(data []byte) { SendTextTo(false, data) }

// SendTextTo is for the runner : one message, for the agent in this process (`local`) or for the backend. A runner
// whose agent has the pipe says everything through it : a frame written here would land between its own.
func SendTextTo(local bool, data []byte) {
	if agentSays != nil {
		agentSays(local, data)
		return
	}
	if local {
		return
	}
	framesLock.Lock()
	defer framesLock.Unlock()
	head := []byte{byte(len(data) >> 24), byte(len(data) >> 16), byte(len(data) >> 8), byte(len(data))}
	_, _ = frames.Write(append(head, data...))
}

// Send is for the runner : one message for the backend.
func Send(message M) error { return SendTo(false, message) }

// SendTo is for the runner : one message, for the agent in this process (`local`) or for the backend.
func SendTo(local bool, message M) error {
	data, err := Marshal(message)
	if err != nil {
		return err
	}
	SendTextTo(local, data)
	return nil
}

// Deliver is for the runner : the answer of a call of the backend.
func Deliver(message M) {
	if waiting, ok := pending.LoadAndDelete(int64(message.Float("id"))); ok {
		waiting.(chan M) <- message
	}
}

// TakeRows is for the runner : rows of a call which hands them over as they arrive, each to its function.
func TakeRows(to int64, rows []any) error {
	taker, ok := rowTakers.Load(to)
	if !ok {
		return fmt.Errorf("no function takes the rows %d", to)
	}
	for _, row := range rows {
		if err := taker.(func(any) error)(row); err != nil {
			return err
		}
	}
	return nil
}

// MockAnswer is a function a mock of a test answers a call with (`Return` of a Mock) : it gets the arguments of the
// call, and what it returns is the answer ; an error it returns is the failure of the call. A function of one of
// these forms answers too : `func(args []any) any`, `func(query M) (any, error)`, `func(query M) any`.
type MockAnswer func(args []any) (any, error)

// MockCondition is a function which says whether a mock answers a call (an entry of `When`) : it gets the argument
// it is about. `func(query M) bool` says the same.
type MockCondition func(arg any) bool

// The functions of the mocks of the tests, by the numbers the backend is given for them (`{"$fn": n}`) : the backend
// asks for them when a mock answers a call (`mockFunction`). Each is kept with the id of the run which handed it
// over, until its test is over.
var (
	mockFunctions sync.Map // number → mockFunction
	mockNumbers   atomic.Int64
)

type mockFunction struct {
	run      string
	function any
}

// isMockFunction says whether a value is a function a mock can be given.
func isMockFunction(value any) bool {
	switch value.(type) {
	case MockAnswer, func([]any) (any, error), func([]any) any, func(M) (any, error), func(M) any,
		MockCondition, func(any) bool, func(M) bool:
		return true
	}
	return false
}

// handOver is what `test.mock` is given, its functions handed over as `{"$fn": n}` : the functions stay here.
func (r *Run) handOver(value any) (any, error) {
	if value == nil {
		return nil, nil
	}
	if isMockFunction(value) {
		number := mockNumbers.Add(1)
		mockFunctions.Store(number, mockFunction{run: fmt.Sprint(r.ID), function: value})
		return M{"$fn": number}, nil
	}
	switch v := value.(type) {
	case Mock:
		return r.handOver(v.JSON())
	case *Mock:
		return r.handOver(v.JSON())
	case []Mock:
		out := make([]any, len(v))
		for index, mock := range v {
			handed, err := r.handOver(mock.JSON())
			if err != nil {
				return nil, err
			}
			out[index] = handed
		}
		return out, nil
	case M:
		return r.handOverMap(v)
	case map[string]any:
		return r.handOverMap(v)
	case []any:
		out := make([]any, len(v))
		for index, item := range v {
			handed, err := r.handOver(item)
			if err != nil {
				return nil, err
			}
			out[index] = handed
		}
		return out, nil
	}
	if reflect.TypeOf(value).Kind() == reflect.Func {
		return nil, fmt.Errorf("a function of a mock is a func(args []any) (any, error) to answer (am.MockAnswer), or a func(arg any) bool in When (am.MockCondition) : not %T", value)
	}
	return value, nil
}

func (r *Run) handOverMap(v map[string]any) (any, error) {
	out := make(M, len(v))
	for key, item := range v {
		handed, err := r.handOver(item)
		if err != nil {
			return nil, err
		}
		out[key] = handed
	}
	return out, nil
}

// ForgetMockFunctions is for the runner : the test of a run is over, the functions of its mocks are of no use any
// more.
func ForgetMockFunctions(g *G) {
	if g == nil || g.Sys == nil || g.Sys.run == nil {
		return
	}
	run := fmt.Sprint(g.Sys.run.ID)
	mockFunctions.Range(func(number, kept any) bool {
		if kept.(mockFunction).run == run {
			mockFunctions.Delete(number)
		}
		return true
	})
}

// CallMockFunction is for the runner (`mockFunction`) : the function of a mock, called with the arguments of the call
// (or the argument a condition is about). What it gives is the answer, an error it returns the failure of the call.
func CallMockFunction(number int64, args []any) (any, error) {
	kept, ok := mockFunctions.Load(number)
	if !ok {
		return nil, errors.New("the function of this mock is gone : the test which gave it is over")
	}
	for index, arg := range args {
		args[index] = Objects(arg)
	}
	arg := func() any {
		if len(args) == 0 {
			return nil
		}
		return args[0]
	}
	switch function := kept.(mockFunction).function.(type) {
	case MockAnswer:
		return function(args)
	case func([]any) (any, error):
		return function(args)
	case func([]any) any:
		return function(args), nil
	case func(M) (any, error):
		return function(AsM(arg()))
	case func(M) any:
		return function(AsM(arg())), nil
	case MockCondition:
		return function(arg()), nil
	case func(any) bool:
		return function(arg()), nil
	case func(M) bool:
		return function(AsM(arg())), nil
	}
	return nil, errors.New("this function can not answer a mock")
}

// ───────────────────────────────────────── g ─────────────────────────────────────────

// Run is for the runner : one run of code, and what it works on.
type Run struct {
	ID  any
	Req M
	Res M
	// Local : the agent in this process started the run, its answer goes to the agent.
	Local bool
	// Native : the agent answers the calls of the code itself, in this process. The runs the agent started, and
	// the ones of the backend which say so.
	Native bool
	// Calls : where the calls of g.Sys go when neither an agent nor a runner carries them : the client of an app
	// (clients/go of API Maker), which sends them to the engine over HTTP. It answers as a runner is answered
	// (`{"ok": true, "value": …}` or `{"ok": false, "errors": […]}`) ; the rows of a stream go to TakeRows.
	Calls func(api string, args []any) (M, error)
	// Order : the objects the run came with, each with its names in the order they came (ParseFrame). What goes
	// back of them is written in that order.
	Order *Order
	// The lock of the request and of the answer. Their methods hold it to read, and who writes one of the two maps
	// holds it alone : a part which is read for the first time, a log, the runner. A map of Go which is read while
	// it is written ends the process, with every run in it.
	lock sync.RWMutex
	// The parts of the request which came as texts of their own, and `output` of the answer when it did (TakeParts).
	req, res parts
	inParts  bool
	output   [1]Part
	// A part whose text could not be read : the run answers with it.
	failed error
}

// number is the id of the run as the agent counts it.
func (r *Run) number() uint64 {
	switch id := r.ID.(type) {
	case float64:
		return uint64(id)
	case int:
		return uint64(id)
	case int64:
		return uint64(id)
	case json.Number:
		whole, _ := id.Int64()
		return uint64(whole)
	}
	return 0
}

// asked is what a call of `g.Sys` gave, as the frame of its answer says it : the agent answers the calls of the runs
// which are its own in this process, the backend the others.
func (r *Run) asked(api string, args []any) (M, error) {
	given := make([]any, len(args))
	copy(given, args)
	if r.Calls != nil {
		return r.Calls(api, given)
	}
	if r.Native && agentCalls != nil {
		// A function of the agent, no frame : the goroutine waits for the answer, which arrives under its number.
		data, err := Marshal(given)
		if err != nil {
			return nil, err
		}
		id := uint64(sequence.Add(1))
		answer := make(chan []byte, 1)
		answers.Store(id, answer)
		if !agentCalls(r.Local, r.number(), api, data, id) {
			answers.Delete(id)
			return nil, Fail(500, "The agent of this runner did not start.")
		}
		message, err := Parse(<-answer)
		if err != nil {
			return nil, fmt.Errorf("the agent answered what can not be read : %w", err)
		}
		return AsM(message), nil
	}
	id := sequence.Add(1)
	answer := make(chan M, 1)
	pending.Store(id, answer)
	if err := Send(M{"t": "call", "id": id, "run": r.ID, "api": api, "args": given}); err != nil {
		pending.Delete(id)
		return nil, err
	}
	return <-answer, nil
}

// Objects makes every object of a value an M.
func Objects(value any) any {
	switch v := value.(type) {
	case map[string]any:
		out := make(M, len(v))
		for key, item := range v {
			out[key] = Objects(item)
		}
		return out
	case []any:
		for index, item := range v {
			v[index] = Objects(item)
		}
	}
	return value
}

func (r *Run) call(api string, args []any) (any, error) {
	if api == "test.mock" {
		handed, err := r.handOver(args)
		if err != nil {
			return nil, err
		}
		args, _ = handed.([]any)
	}
	message, err := r.asked(api, args)
	if err != nil {
		return nil, err
	}
	if logs, ok := message["logs"].([]any); ok && len(logs) > 0 {
		r.lock.Lock()
		existing, _ := r.Res["logs"].([]any)
		r.Res["logs"] = append(existing, logs...)
		r.lock.Unlock()
	}
	if message.Bool("ok") {
		return message["value"], nil
	}
	refused := &Errors{}
	for _, item := range message.List("errors") {
		refused.List = append(refused.List, AsM(item))
	}
	return nil, refused
}

// full is a call which is asked for its whole answer : the errors of the API are in it.
func (r *Run) full(api string, args []any) (any, error) {
	return r.call(api, append(args, M{"$full": true}))
}

func (r *Run) stream(api string, query any, each func(row M) error) error {
	if each == nil {
		return fmt.Errorf("%s takes a query and a function which gets each row", api)
	}
	to := rowSequence.Add(1)
	rowTakers.Store(to, func(row any) error { return each(AsM(row)) })
	defer rowTakers.Delete(to)
	_, err := r.call(api, []any{query, M{"$rows": to}})
	return err
}

// ───────────────────────────────────────── what the typed calls are made with ─────────────────────────────────────────

// given are the arguments of a call : what was left out after the last one which was given is not sent.
func given(args ...any) []any {
	for len(args) > 0 && args[len(args)-1] == nil {
		args = args[:len(args)-1]
	}
	return args
}

// first is the argument which was given or not (`fromSecretName ...string`) : nil when it was not.
func first[T any](items []T) any {
	if len(items) == 0 {
		return nil
	}
	return items[0]
}

// listed is the list whose items were given one after the other : nil when none was.
func listed[T any](items []T) any {
	if len(items) == 0 {
		return nil
	}
	return items
}

// read is what a call answered, as the type it gives.
func read[T any](value any, err error, one func(any) T) (T, error) {
	if err != nil {
		var none T
		return none, err
	}
	return one(value), nil
}

// listOf is a list of what `one` reads of each item.
func listOf[T any](value any, one func(any) T) []T {
	items, _ := value.([]any)
	read := make([]T, len(items))
	for index, item := range items {
		read[index] = one(item)
	}
	return read
}

// maybe reads what can be missing with `one` : nil for nothing (`null`, a key which is not there), else a pointer to
// what `one` reads. For what has a zero of its own : the empty text is a value, nil is none.
func maybe[T any](one func(any) T) func(any) *T {
	return func(value any) *T {
		if value == nil {
			return nil
		}
		read := one(value)
		return &read
	}
}

func asAny(value any) any { return value }

// asRow is a row : nil when what was answered is no object.
func asRow(value any) M {
	switch object := value.(type) {
	case M:
		return object
	case map[string]any:
		return M(object)
	}
	return nil
}

// asRows are rows : what is no object among them is left out.
func asRows(value any) []M {
	items, _ := value.([]any)
	rows := make([]M, 0, len(items))
	for _, item := range items {
		if row := asRow(item); row != nil {
			rows = append(rows, row)
		}
	}
	return rows
}

func asList(value any) []any {
	items, _ := value.([]any)
	return items
}

func asRowLists(value any) [][]M { return listOf(value, asRows) }

func asInts(value any) []int { return listOf(value, asInt) }

// asStrings are the texts of a list : what is no text among them is left out.
func asStrings(value any) []string {
	items, _ := value.([]any)
	texts := make([]string, 0, len(items))
	for _, item := range items {
		if text, ok := item.(string); ok {
			texts = append(texts, text)
		}
	}
	return texts
}

func asString(value any) string {
	text, _ := value.(string)
	return text
}

// asFloat is a number : 0 for what is none.
func asFloat(value any) float64 {
	switch number := value.(type) {
	case float64:
		return number
	case int:
		return float64(number)
	case int64:
		return float64(number)
	case json.Number:
		read, _ := number.Float64()
		return read
	}
	return 0
}

func asInt(value any) int { return int(asFloat(value)) }

func asBool(value any) bool {
	flag, _ := value.(bool)
	return flag
}

// object is the object at a key, made and kept there when none is : what is put into it is kept.
func object(of M, key string) M {
	if inner := of.Map(key); inner != nil {
		return inner
	}
	// A value which is no object stays where it is (the rows of a save of several are the body) : an object of its
	// own is answered, which is not kept.
	if value, there := of[key]; there && value != nil {
		return M{}
	}
	made := M{}
	of[key] = made
	return made
}

// Ptr is a pointer to a value : for a field which tells what is left out from what is off or 0
// (`SkipHookRunning: am.Ptr(false)`).
func Ptr[T any](value T) *T { return &value }

// To reads a value of JSON as a type of the code : a row as a struct whose fields are its columns (their names by
// their `json` tags).
//
//	product, err := am.To[Product](row)
//	products, err := am.To[[]Product](rows)
func To[T any](value any) (T, error) {
	var read T
	data, err := Marshal(value)
	if err != nil {
		return read, err
	}
	err = json.Unmarshal(data, &read)
	return read, err
}

// Saved is what a save answers : the row which was saved when one row was given, the rows when a list was. A save
// made with `ReturnData: &no` answers how many rows it saved, and no row.
type Saved struct {
	// The saved row : the first one when several were saved, nil when none was.
	Row M
	// The saved rows : a list of one when one row was saved.
	Rows []M
	// Whether several rows were saved : a list was given.
	IsList bool
	// How many rows were saved : what a save with `ReturnData: &no` answers, the rows answered otherwise.
	SavedRowsCount int
	// Whether the save answered how many rows it saved, and no row.
	IsCount bool
	// What the API answered, as it is.
	Raw any
}

func savedOf(value any) Saved {
	if answer := asRow(value); len(answer) == 1 {
		if count, counted := answer["savedRowsCount"]; counted {
			return Saved{SavedRowsCount: asInt(count), IsCount: true, Raw: value}
		}
	}
	saved := savedRowsOf(value)
	saved.SavedRowsCount = len(saved.Rows)
	return saved
}

func savedRowsOf(value any) Saved {
	if _, several := value.([]any); several {
		rows := asRows(value)
		saved := Saved{Rows: rows, IsList: true, Raw: value}
		if len(rows) > 0 {
			saved.Row = rows[0]
		}
		return saved
	}
	saved := Saved{Row: asRow(value), Raw: value}
	if saved.Row != nil {
		saved.Rows = []M{saved.Row}
	}
	return saved
}

// MarshalJSON writes what the API answered.
func (s Saved) MarshalJSON() ([]byte, error) { return Marshal(s.Raw) }

func (r *Run) log(text string) {
	r.lock.Lock()
	defer r.lock.Unlock()
	existing, _ := r.Res["logs"].([]any)
	r.Res["logs"] = append(existing, text)
}

// Db is `g.Sys.Db` : the calls of the tables, each with its types (typed.go).
type Db struct {
	run *Run
	// The same calls on the generated APIs : `g.Sys.Db.Gen.GetAllGen(…)`.
	Gen *Gen
	// The same calls, each with its whole answer : `g.Sys.Db.Full.GetAll(…)`.
	Full *DbFull
}

// DbFull is `g.Sys.Db.Full` : the calls of `g.Sys.Db`, each with its whole answer.
type DbFull struct{ run *Run }

// Gen is `g.Sys.Db.Gen`.
type Gen struct {
	run *Run
	// The same calls, each with its whole answer.
	Full *GenFull
}

// GenFull is `g.Sys.Db.Gen.Full` : the calls of `g.Sys.Db.Gen`, each with its whole answer.
type GenFull struct{ run *Run }

// System is `g.Sys.System`.
type System struct {
	run *Run
	// The same calls, each with its whole answer.
	Full *SystemFull
}

// SystemFull is `g.Sys.System.Full` : the calls of `g.Sys.System`, each with its whole answer.
type SystemFull struct{ run *Run }

// Cache is `g.Sys.Cache`.
type Cache struct {
	run *Run
	// The same calls, each with its whole answer.
	Full *CacheFull
}

// CacheFull is `g.Sys.Cache.Full` : the calls of `g.Sys.Cache`, each with its whole answer.
type CacheFull struct{ run *Run }

// Test is one test of a test case. A test case lists its tests in the place of a `Main` :
//
//	var Tests = []am.Test{{Name: "adds the tax", Run: addsTheTax}}
//
// What `Run` returns as an error, or panics with, is the failure of the test.
type Test struct {
	Name string
	Run  func(g *G) error
}

// TestCalls is `g.Sys.Test` : what a test case uses. The backend runs the custom API and keeps the mocks of the test.
type TestCalls struct{ run *Run }

// Sys is `g.Sys` : the calls of the backend.
type Sys struct {
	Db     *Db
	System *System
	Cache  *Cache
	// Test is for a test case.
	Test *TestCalls
	run  *Run
}

// Call calls an API of the backend by its name in JavaScript (`db.getAll`).
func (s *Sys) Call(api string, args ...any) (any, error) { return s.run.call(api, args) }

// Logger is `g.Logger` : what it is given goes to the logs of the answer.
type Logger struct{ run *Run }

func (l *Logger) write(parts []any) {
	written := make([]string, 0, len(parts))
	for _, part := range parts {
		switch value := part.(type) {
		case string:
			written = append(written, value)
		case error:
			data, _ := json.MarshalIndent(ErrorOf(value, nil), "", "    ")
			written = append(written, string(data))
		default:
			kind := reflect.Indirect(reflect.ValueOf(part)).Kind()
			if kind == reflect.Map || kind == reflect.Slice || kind == reflect.Array || kind == reflect.Struct {
				data, err := json.MarshalIndent(plain(part, 0), "", "    ")
				if err == nil {
					written = append(written, string(data))
					continue
				}
			}
			written = append(written, fmt.Sprint(part))
		}
	}
	l.run.log(strings.Join(written, " "))
}

// Log writes to the logs of the answer.
func (l *Logger) Log(parts ...any) { l.write(parts) }

// Debug writes to the logs of the answer.
func (l *Logger) Debug(parts ...any) { l.write(parts) }

// Info writes to the logs of the answer.
func (l *Logger) Info(parts ...any) { l.write(parts) }

// Warn writes to the logs of the answer.
func (l *Logger) Warn(parts ...any) { l.write(parts) }

// Error writes to the logs of the answer.
func (l *Logger) Error(parts ...any) { l.write(parts) }

// Shared is `g.Shared` : values all the code of the sandbox shares, safe to use from many runs at once.
type Shared struct {
	lock   sync.Mutex
	values map[string]any
}

// Get is a value : nil when it is not there.
func (s *Shared) Get(key string) any {
	s.lock.Lock()
	defer s.lock.Unlock()
	return s.values[key]
}

// Set keeps a value.
func (s *Shared) Set(key string, value any) {
	s.lock.Lock()
	defer s.lock.Unlock()
	s.values[key] = value
}

// Update changes a value with what `change` makes of it, while no other run changes it. Gives the new value.
func (s *Shared) Update(key string, change func(old any) any) any {
	s.lock.Lock()
	defer s.lock.Unlock()
	s.values[key] = change(s.values[key])
	return s.values[key]
}

var shared = &Shared{values: map[string]any{}}

// Request is `g.Req` : the request, as the object of JSON it is ([M] : `g.Req.M["added"] = 1`, `g.Req.String("x")`),
// with a method for each key it is known to have (`g.Req.Body()`, `g.Req.Query()`). What code puts into it is the
// request of what runs after it.
type Request struct {
	M
	// The parts of the request of a run : nil for a request the code made itself.
	parts *parts
}

// Response is `g.Res` : the answer, as the object of JSON it is, with a method for each key it is known to have
// (`g.Res.SetStatusCode(201)`, `g.Res.Headers()["x-one"] = "a"`).
type Response struct {
	M
	// `output` of the answer of a run, when it came as a text of its own : nil for an answer the code made itself.
	parts *parts
}

// The readers of an object, on the request and on the answer themselves. They stand before the ones of the map
// (`g.Req.List("body")` is the one below, `g.Req.M.List("body")` the one of the map) and give what those give ; a
// part which waits to be read is read first.

// Get is the value of a key : nil when it is not there.
func (r Request) Get(key string) any { return r.parts.value(r.M, key) }

// Map is the object at a key : nil when there is none. Changing it changes the request.
func (r Request) Map(key string) M { return asRow(r.parts.value(r.M, key)) }

// List is the list at a key : nil when there is none.
func (r Request) List(key string) []any { return asList(r.parts.value(r.M, key)) }

// String is the text at a key : "" when it is no text.
func (r Request) String(key string) string { return asString(r.parts.value(r.M, key)) }

// Float is the number at a key : 0 when it is no number.
func (r Request) Float(key string) float64 { return asFloat(r.parts.value(r.M, key)) }

// Int is the number at a key as a whole number : 0 when it is no number.
func (r Request) Int(key string) int64 { return int64(asFloat(r.parts.value(r.M, key))) }

// Bool is whether the value at a key is true.
func (r Request) Bool(key string) bool { return asBool(r.parts.value(r.M, key)) }

// object is the object at a key, made and kept there when none is.
func (r *Request) object(key string) M { return r.parts.object(r.M, key) }

// set puts a value at a key.
func (r *Request) set(key string, value any) { r.parts.set(r.M, key, value) }

// Get is the value of a key : nil when it is not there.
func (r Response) Get(key string) any { return r.parts.value(r.M, key) }

// Map is the object at a key : nil when there is none. Changing it changes the answer.
func (r Response) Map(key string) M { return asRow(r.parts.value(r.M, key)) }

// List is the list at a key : nil when there is none.
func (r Response) List(key string) []any { return asList(r.parts.value(r.M, key)) }

// String is the text at a key : "" when it is no text.
func (r Response) String(key string) string { return asString(r.parts.value(r.M, key)) }

// Float is the number at a key : 0 when it is no number.
func (r Response) Float(key string) float64 { return asFloat(r.parts.value(r.M, key)) }

// Int is the number at a key as a whole number : 0 when it is no number.
func (r Response) Int(key string) int64 { return int64(asFloat(r.parts.value(r.M, key))) }

// Bool is whether the value at a key is true.
func (r Response) Bool(key string) bool { return asBool(r.parts.value(r.M, key)) }

// object is the object at a key, made and kept there when none is.
func (r *Response) object(key string) M { return r.parts.object(r.M, key) }

// set puts a value at a key.
func (r *Response) set(key string, value any) { r.parts.set(r.M, key, value) }

// G is what the code of an account gets : the request, the answer, the calls of the backend, the logger and what all
// the code of the sandbox shares.
type G struct {
	Req    *Request
	Res    *Response
	Sys    *Sys
	Logger *Logger
	Shared *Shared
}

// NewG is for the runner.
func NewG(run *Run) *G {
	// A run whose request came as one object : none of its parts waits.
	if run.req.run == nil {
		run.req = parts{run: run, of: run.Req}
	}
	if run.res.run == nil {
		run.res = parts{run: run, of: run.Res}
	}
	return &G{
		Req: &Request{M: run.Req, parts: &run.req},
		Res: &Response{M: run.Res, parts: &run.res},
		Sys: &Sys{
			Db:     &Db{run: run, Gen: &Gen{run: run, Full: &GenFull{run: run}}, Full: &DbFull{run: run}},
			System: &System{run: run, Full: &SystemFull{run: run}},
			Cache:  &Cache{run: run, Full: &CacheFull{run: run}},
			Test:   &TestCalls{run: run},
			run:    run,
		},
		Logger: &Logger{run: run},
		Shared: shared,
	}
}

// ───────────────────────────────────────── a run in parts ─────────────────────────────────────────

// A run in parts : the request does not come as one object. Each of its parts comes as a text of its own, and so does
// `output` of the answer (what an API made, for the hooks which follow it). A part is read when the code reads it for
// the first time, and what the code left of it is held against the text it came as : a part nobody read is neither
// read nor written, and only what changed goes back.
//
// A part which waits is not in the map of the request. It is there once it was read, or once the code put something
// under its name : what is in the map is what the code finds, whoever put it there, and what the text says never
// takes its place.
//
// Only a method can read a part late : Go does not tell when a map is indexed (`g.Req.M["body"]`, `range g.Req.M`).
// So the parts wait only while the code which runs reaches its request through the methods alone, which the runner
// reads in the text of the code before it runs it (package amcheck). Everything is read first otherwise (Fill) : the
// code finds what a request which came as one object has.

// Part is for the runner : a part of the request of a run in parts.
type Part struct {
	Name string
	// The text it came as : a piece of the frame, which lives as long as the part does.
	Text  []byte
	state uint8
}

// What became of a part.
const (
	// waits : not read yet. It is not in the map, unless the code put something there itself.
	waits = iota
	// wasRead : read, and its text names no key twice.
	wasRead
	// readTwice : read, and an object of its text names a key twice : it is not held against its text name by name.
	readTwice
	// wasSet : the code put something under its name before it was read.
	wasSet
	// noJSON : its text could not be read.
	noJSON
)

// parts are the parts of the request of a run, or `output` of its answer.
type parts struct {
	run *Run
	// The request, or the answer.
	of   M
	list []Part
	// How many wait.
	left int
}

// longPart : an object or a list of at least this many bytes waits to be read, as in every runner.
const longPart = 64

// made are the names the runner makes in every request which has none of them, in the order it makes them.
var made = [...]string{"body", "query", "params", "headers"}

// TakeParts is for the runner : the request of a run in parts. `list` holds its parts in the order they came ;
// `output` is the text of what an API made, nil for an answer which came with none (one which is no object and no
// list is in the answer itself).
//
// A long part which is an object or a list waits to be read. Everything else is read at once, `params` and `coverage`
// among it, which the runner reads for every run.
func (r *Run) TakeParts(list []Part, output []byte) error {
	r.lock.Lock()
	defer r.lock.Unlock()
	if r.Order == nil {
		r.Order = newOrder()
	}
	r.Req = make(M, len(list)+len(made))
	r.req = parts{run: r, of: r.Req, list: list}
	r.res = parts{run: r, of: r.Res}
	r.inParts = true
	for at := range list {
		one := &list[at]
		for _, before := range list[:at] {
			if before.Name == one.Name {
				return fmt.Errorf("the request names its part '%s' twice", one.Name)
			}
		}
		if len(one.Text) >= longPart && (one.Text[0] == '{' || one.Text[0] == '[') && one.Name != "params" && one.Name != "coverage" {
			one.state = waits
			r.req.left++
			continue
		}
		value, twice, err := r.Order.read(one.Text)
		if err != nil {
			return fmt.Errorf("the part '%s' of the request can not be read : %w", one.Name, err)
		}
		r.Req[one.Name] = value
		one.state = wasRead
		if twice {
			one.state = readTwice
		}
	}
	if output != nil {
		// Its place among the names of the answer is kept by their order : the map has it once it was read.
		delete(r.Res, "output")
		r.output[0] = Part{Name: "output", Text: output}
		r.res.list, r.res.left = r.output[:], 1
	}
	return nil
}

// waiting is where the part of a name is among the parts, when it waits : -1 when no part of that name does.
func (p *parts) waiting(name string) int {
	if p.left == 0 {
		return -1
	}
	for at := range p.list {
		if p.list[at].state == waits && p.list[at].Name == name {
			return at
		}
	}
	return -1
}

// at is where the part of a name is among the parts : -1 for a name which is no part.
func (p *parts) at(name string) int {
	for at := range p.list {
		if p.list[at].Name == name {
			return at
		}
	}
	return -1
}

// read reads a part which waits, by who holds the lock alone. What the code put under its name itself stays.
func (p *parts) read(name string) {
	at := p.waiting(name)
	if at < 0 {
		return
	}
	one := &p.list[at]
	p.left--
	if _, there := p.of[name]; there {
		one.state = wasSet
		return
	}
	if p.run.Order == nil {
		p.run.Order = newOrder()
	}
	value, twice, err := p.run.Order.read(one.Text)
	if err != nil {
		one.state = noJSON
		if p.run.failed == nil {
			p.run.failed = fmt.Errorf("the part '%s' can not be read : %w", name, err)
		}
		return
	}
	p.of[name] = value
	one.state = wasRead
	if twice {
		one.state = readTwice
	}
}

// value is what a request or an answer has under a name : a part which waits is read first. `p` is nil for the
// request and the answer the code makes itself : they are their maps.
func (p *parts) value(m M, key string) any {
	if p == nil || p.run == nil {
		return m[key]
	}
	lock := &p.run.lock
	lock.RLock()
	value, there := m[key]
	late := !there && p.waiting(key) >= 0
	lock.RUnlock()
	if !late {
		return value
	}
	lock.Lock()
	p.read(key)
	value = m[key]
	lock.Unlock()
	return value
}

// object is the object a request or an answer has under a name, made and kept there when it has none : what is put
// into it is kept.
func (p *parts) object(m M, key string) M {
	if p == nil || p.run == nil {
		return object(m, key)
	}
	lock := &p.run.lock
	lock.RLock()
	value, there := m[key]
	lock.RUnlock()
	if there && value != nil {
		// A value which is no object stays where it is : an object of its own is answered, which is not kept.
		if inner := asRow(value); inner != nil {
			return inner
		}
		return M{}
	}
	lock.Lock()
	if !there {
		p.read(key)
	}
	inner := object(m, key)
	lock.Unlock()
	return inner
}

// set puts a value under a name of a request or of an answer. A part of that name which waits is never read : what
// the code put there is what is there.
func (p *parts) set(m M, key string, value any) {
	if p == nil || p.run == nil {
		m[key] = value
		return
	}
	p.run.lock.Lock()
	m[key] = value
	if at := p.waiting(key); at >= 0 {
		p.list[at].state = wasSet
		p.left--
	}
	p.run.lock.Unlock()
}

// Fill is for the runner : every part which waits is read now. Before code runs which may read the map of its request
// itself : it finds there what a request which came as one object has.
func (r *Run) Fill() {
	r.lock.RLock()
	waiting := r.req.left + r.res.left
	r.lock.RUnlock()
	if waiting == 0 {
		return
	}
	r.lock.Lock()
	for _, of := range [...]*parts{&r.req, &r.res} {
		for at := range of.list {
			if of.list[at].state == waits {
				of.read(of.list[at].Name)
			}
		}
	}
	r.lock.Unlock()
}

// Waiting is for the runner : what the text of a part of the request which waits starts with (`{` for an object, `[`
// for a list). 0 when no part of that name waits : what the request has under the name is in its map.
func (r *Run) Waiting(name string) byte {
	r.lock.RLock()
	defer r.lock.RUnlock()
	if _, there := r.Req[name]; there {
		return 0
	}
	if at := r.req.waiting(name); at >= 0 {
		return r.req.list[at].Text[0]
	}
	return 0
}

// NamesOfAnswer is for the runner : the names it gives the answer itself, when the answer came without them. They are
// written after the ones the answer came with, in this order ; what the code adds follows.
func (r *Run) NamesOfAnswer(names ...string) {
	r.lock.Lock()
	if r.Order == nil {
		r.Order = newOrder()
	}
	r.Order.Add(r.Res, names...)
	r.lock.Unlock()
}

// SetReq is for the runner : it puts a value under a name of the request.
func (r *Run) SetReq(key string, value any) { r.req.set(r.Req, key, value) }

// SetRes is for the runner : it puts a value under a name of the answer.
func (r *Run) SetRes(key string, value any) { r.res.set(r.Res, key, value) }

// same is whether a part of the request is still what the text it came as says : whether the writer writes of it
// what it writes of what the reader reads of the text, the names of an object in any order.
func (one *Part) same(value any) (bool, error) {
	twice := one.state == readTwice
	if one.state == waits || one.state == wasSet {
		// The code put something under its name without reading it : its text is read now, to be held against.
		reader := parser{data: one.Text}
		if _, err := reader.whole(); err != nil {
			return false, fmt.Errorf("the part '%s' can not be read : %w", one.Name, err)
		}
		twice = reader.twice
	}
	if !twice {
		if same, sure := sameAs(one.Text, value); sure {
			return same, nil
		}
	}
	return sameWritten(one.Text, value), nil
}

// changed writes what the code changed of a request in parts, as an object : each part which is in the request and
// is no longer what its text says, and each name which was no part. A part which waits still was neither read nor
// set : nothing is made of it. One which was taken away is not said either : the server keeps it.
//
// They stand in the order the parts came, then the names the runner makes for every request, then the ones the code
// added, in the order of their letters.
func (p *parts) changed(out []byte, w *writer) ([]byte, error) {
	out = append(out, '{')
	first, there := true, 0
	for at := range p.list {
		one := &p.list[at]
		value, has := p.of[one.Name]
		if !has {
			continue
		}
		there++
		same, err := one.same(value)
		if err != nil {
			return out, err
		}
		if same {
			continue
		}
		if out, err = w.member(out, first, one.Name, value, 0); err != nil {
			return out, err
		}
		first = false
	}
	if there == len(p.of) {
		return append(out, '}'), nil
	}
	var err error
	for _, name := range made {
		if value, has := p.of[name]; has && p.at(name) < 0 {
			if out, err = w.member(out, first, name, value, 0); err != nil {
				return out, err
			}
			first = false
		}
	}
	var few [8]string
	others := few[:0]
	for name := range p.of {
		if p.at(name) < 0 && !slices.Contains(made[:], name) {
			others = append(others, name)
		}
	}
	slices.Sort(others)
	for _, name := range others {
		if out, err = w.member(out, first, name, p.of[name], 0); err != nil {
			return out, err
		}
		first = false
	}
	return append(out, '}'), nil
}

// untouched is whether what an API made is still what the text it came as says : it waits still, or the code read
// it and left it as it is. It does not go back then : the server has it, with the values JSON has no text for (a
// date, an id) as they are. What the code put there itself goes back as it is.
func (p *parts) untouched() bool {
	if len(p.list) == 0 {
		return false
	}
	one := &p.list[0]
	value, there := p.of[one.Name]
	if !there || one.state == waits || one.state == wasSet {
		return !there
	}
	same, err := one.same(value)
	return err == nil && same
}

// Done is for the runner : how the run ended, as its frame : what the code changed of the request, and the answer.
// The kind and the id stand first, as every runner writes them : who reads the frame knows whom it is for from its
// first bytes.
//
// `changed` is what the code changed of a request which came as one object ; the parts of a run in parts tell it
// themselves. What goes back is written with the names of the objects the run came with in the order they came.
func (r *Run) Done(changed M) ([]byte, error) {
	id, err := Marshal(r.ID)
	if err != nil {
		return nil, err
	}
	// Code can leave goroutines behind which still use its request and its answer, and a call of theirs which ends
	// now writes its logs : nothing is written to the two maps while they are read here. The lock is held to read,
	// not alone : what a value of the code writes of itself (`MarshalJSON`) may read the request.
	r.lock.Lock()
	r.Order.gather()
	r.lock.Unlock()
	r.lock.RLock()
	defer r.lock.RUnlock()
	if r.failed != nil {
		return nil, r.failed
	}
	w := writer{order: r.Order}
	frame := make([]byte, 0, 512)
	frame = append(frame, `{"t":"done","id":`...)
	frame = append(frame, id...)
	frame = append(frame, `,"req":`...)
	if r.inParts {
		frame, err = r.req.changed(frame, &w)
	} else {
		frame, err = w.object(frame, changed, 0, "")
	}
	if err != nil {
		return nil, err
	}
	frame = append(frame, `,"res":`...)
	without := ""
	if r.res.untouched() {
		without = "output"
	}
	// Bytes which are the output (a picture a proxy of files sends) are written as a run which is not plain writes
	// them : plain JSON has nothing which stands for bytes, and `encoding/json` writes them as a text.
	raw, isBytes := r.Res["output"].([]byte)
	if isBytes && without == "" {
		without = "output"
	} else {
		isBytes = false
	}
	if frame, err = w.object(frame, r.Res, 0, without); err != nil {
		return nil, err
	}
	if isBytes {
		frame = withBytesOutput(frame, raw)
	}
	return append(frame, `,"plain":true}`...), nil
}

// withBytesOutput adds bytes as the output of the answer the frame ends with : `{"$am":"b","v":"<base64>"}`.
func withBytesOutput(frame []byte, raw []byte) []byte {
	frame = frame[:len(frame)-1]
	if frame[len(frame)-1] != '{' {
		frame = append(frame, ',')
	}
	frame = append(frame, `"output":{"$am":"b","v":"`...)
	frame = append(frame, base64.StdEncoding.EncodeToString(raw)...)
	return append(frame, `"}}`...)
}

// ErrorOf is for the runner : an error as an error of an answer.
func ErrorOf(err error, stack []string) M {
	message := err.Error()
	return M{"code": 500, "message": message, "stack": append([]string{message}, stack...)}
}

// coveredClassFiles are the counters of `go tool cover` of the files of the utility classes built for test runs, by
// the path of each file : a package of such a class gives its own when it is loaded.
var coveredClassFiles sync.Map

// CoverClassFile is for the runner : a file of a utility class built for a test run gives the counters `go tool
// cover` put in it (a pointer to its `AmCoverage…`).
func CoverClassFile(path string, counters any) {
	coveredClassFiles.Store(path, counters)
}

// CoveredClassFile is for the runner : the counters a file of a utility class built for a test run gave, nil when
// its package was not loaded.
func CoveredClassFile(path string) any {
	counters, _ := coveredClassFiles.Load(path)
	return counters
}
