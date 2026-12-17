package am

// The JSON of the runner : read into the values the code works with (an object is an M, a list a []any, a number a
// float64), and written from them. Every request passes through here several times (the request, what `g.Sys`
// answers, the answer of the code), so both are written for these values alone : no reflection, one pass.
//
// What is written is what `encoding/json` writes of the same values, byte for byte (the keys of an object in the
// order of their letters, a number as JavaScript writes it, `<`, `>` and `&` as their escapes). A value of another
// type (a struct of the code, a map with other keys) is written by `encoding/json` itself, where it stands.
//
// One thing is written another way : an object a run came with has its names in the order they came (Order). A map
// of Go has no order, and the server reads one in what comes back : the keys of a sort, the stages of a pipeline, the
// keys of an index.
//
// A part of a request is held against the text it came as without being written (sameAs) : that is how the runner
// tells what its code changed.

import (
	"bytes"
	"encoding/json"
	"errors"
	"math"
	"slices"
	"strconv"
	"unicode/utf16"
	"unicode/utf8"
	"unsafe"
)

// maxDepth is how deep objects and lists may be in each other in what is read, writeDepth in what is written : what
// is deeper holds itself. readDepth is how deep the server reads : what `encoding/json` wrote of a type of the code
// may be deeper.
const (
	maxDepth   = 1000
	writeDepth = 200
	readDepth  = 500
)

// Parse reads JSON : an object is an M, a list a []any, a number a float64, a text a string.
func Parse(data []byte) (any, error) {
	p := parser{data: data}
	return p.whole()
}

// ParseFrame is for the runner : a frame of the backend. What stands under `req` and `res` of the object it is came
// with a run : its objects are noted with their names in the order they came. Nil for a frame which has neither.
func ParseFrame(data []byte) (any, *Order, error) {
	p := parser{data: data, frame: true}
	value, err := p.whole()
	return value, p.kept, err
}

type parser struct {
	data []byte
	at   int
	// Who notes the objects which are read now, with their names in the order they come : nobody for what a call
	// answers.
	order *Order
	// A frame is read : what stands under `req` and `res` of its object is noted (kept, made when there is one).
	frame bool
	kept  *Order
	// An object named a key twice : the last value is the one it has.
	twice bool
}

func (p *parser) whole() (any, error) {
	p.space()
	value, err := p.value(0)
	if err != nil {
		return nil, err
	}
	p.space()
	if p.at != len(p.data) {
		return nil, p.fail("something follows the value")
	}
	return value, nil
}

func (p *parser) fail(what string) error {
	return errors.New("JSON which can not be read : " + what + " at byte " + strconv.Itoa(p.at))
}

func (p *parser) space() {
	for p.at < len(p.data) {
		switch p.data[p.at] {
		case ' ', '\n', '\t', '\r':
			p.at++
		default:
			return
		}
	}
}

func (p *parser) value(depth int) (any, error) {
	if p.at >= len(p.data) {
		return nil, p.fail("it ends too early")
	}
	switch c := p.data[p.at]; {
	case c == '{':
		return p.object(depth)
	case c == '[':
		return p.list(depth)
	case c == '"':
		return p.text()
	case c == '-' || (c >= '0' && c <= '9'):
		return p.number()
	case c == 't':
		return true, p.word("true")
	case c == 'f':
		return false, p.word("false")
	case c == 'n':
		return nil, p.word("null")
	}
	return nil, p.fail("a value is expected")
}

func (p *parser) word(word string) error {
	if len(p.data)-p.at < len(word) || string(p.data[p.at:p.at+len(word)]) != word {
		return p.fail("a value is expected")
	}
	p.at += len(word)
	return nil
}

func (p *parser) object(depth int) (any, error) {
	if depth >= maxDepth {
		return nil, p.fail("it is nested too deep")
	}
	p.at++
	object := M{}
	p.space()
	if p.at < len(p.data) && p.data[p.at] == '}' {
		p.at++
		return object, nil
	}
	// Who notes this object : its names wait above the ones of the objects it is in, until it ends.
	noted, from, count := p.order, 0, 0
	if noted != nil {
		from = len(noted.pending)
	}
	for {
		p.space()
		if p.at >= len(p.data) || p.data[p.at] != '"' {
			return nil, p.fail("a key is expected")
		}
		key, err := p.text()
		if err != nil {
			return nil, err
		}
		p.space()
		if p.at >= len(p.data) || p.data[p.at] != ':' {
			return nil, p.fail("':' is expected")
		}
		p.at++
		p.space()
		if p.frame && depth == 0 {
			// What a run came with stands under these two names of its frame.
			p.order = nil
			if key == "req" || key == "res" {
				if p.kept == nil {
					p.kept = newOrder()
				}
				p.order = p.kept
			}
		}
		value, err := p.value(depth + 1)
		if err != nil {
			return nil, err
		}
		object[key] = value
		count++
		if noted != nil {
			noted.pending = append(noted.pending, key)
		}
		p.space()
		if p.at >= len(p.data) {
			return nil, p.fail("it ends too early")
		}
		switch p.data[p.at] {
		case ',':
			p.at++
		case '}':
			p.at++
			if count != len(object) {
				p.twice = true
			}
			if noted != nil {
				noted.take(object, from, count != len(object))
			}
			return object, nil
		default:
			return nil, p.fail("',' or '}' is expected")
		}
	}
}

func (p *parser) list(depth int) (any, error) {
	if depth >= maxDepth {
		return nil, p.fail("it is nested too deep")
	}
	p.at++
	list := []any{}
	p.space()
	if p.at < len(p.data) && p.data[p.at] == ']' {
		p.at++
		return list, nil
	}
	for {
		p.space()
		value, err := p.value(depth + 1)
		if err != nil {
			return nil, err
		}
		list = append(list, value)
		p.space()
		if p.at >= len(p.data) {
			return nil, p.fail("it ends too early")
		}
		switch p.data[p.at] {
		case ',':
			p.at++
		case ']':
			p.at++
			return list, nil
		default:
			return nil, p.fail("',' or ']' is expected")
		}
	}
}

// text reads a text : the common one, without an escape, is one copy of its bytes.
func (p *parser) text() (string, error) {
	p.at++
	start := p.at
	for p.at < len(p.data) {
		c := p.data[p.at]
		if c == '"' {
			text := string(p.data[start:p.at])
			p.at++
			if !utf8.ValidString(text) {
				text = string([]rune(text))
			}
			return text, nil
		}
		if c == '\\' {
			return p.escaped(start)
		}
		if c < 0x20 {
			return "", p.fail("a text holds a control character")
		}
		p.at++
	}
	return "", p.fail("a text does not end")
}

// escaped reads a text which has an escape : `start` is where the text starts, the reader stands at its first escape.
func (p *parser) escaped(start int) (string, error) {
	out := make([]byte, 0, p.at-start+32)
	out = append(out, p.data[start:p.at]...)
	for p.at < len(p.data) {
		c := p.data[p.at]
		switch {
		case c == '"':
			p.at++
			text := string(out)
			if !utf8.ValidString(text) {
				text = string([]rune(text))
			}
			return text, nil
		case c < 0x20:
			return "", p.fail("a text holds a control character")
		case c != '\\':
			out = append(out, c)
			p.at++
		default:
			p.at++
			if p.at >= len(p.data) {
				return "", p.fail("a text does not end")
			}
			escape := p.data[p.at]
			p.at++
			switch escape {
			case '"', '\\', '/':
				out = append(out, escape)
			case 'b':
				out = append(out, '\b')
			case 'f':
				out = append(out, '\f')
			case 'n':
				out = append(out, '\n')
			case 'r':
				out = append(out, '\r')
			case 't':
				out = append(out, '\t')
			case 'u':
				first, ok := p.hex()
				if !ok {
					return "", p.fail("an escape names no character")
				}
				char := first
				if utf16.IsSurrogate(first) {
					// Two halves make one character : a half alone is none.
					char = utf8.RuneError
					if p.at+1 < len(p.data) && p.data[p.at] == '\\' && p.data[p.at+1] == 'u' {
						before := p.at
						p.at += 2
						second, ok := p.hex()
						if !ok {
							return "", p.fail("an escape names no character")
						}
						if both := utf16.DecodeRune(first, second); both != utf8.RuneError {
							char = both
						} else {
							p.at = before
						}
					}
				}
				out = utf8.AppendRune(out, char)
			default:
				return "", p.fail("an escape names no character")
			}
		}
	}
	return "", p.fail("a text does not end")
}

func (p *parser) hex() (rune, bool) {
	if len(p.data)-p.at < 4 {
		return 0, false
	}
	var char rune
	for _, c := range p.data[p.at : p.at+4] {
		switch {
		case c >= '0' && c <= '9':
			char = char<<4 | rune(c-'0')
		case c >= 'a' && c <= 'f':
			char = char<<4 | rune(c-'a'+10)
		case c >= 'A' && c <= 'F':
			char = char<<4 | rune(c-'A'+10)
		default:
			return 0, false
		}
	}
	p.at += 4
	return char, true
}

func (p *parser) number() (any, error) {
	number, err := p.float()
	if err != nil {
		return nil, err
	}
	return number, nil
}

// float reads a number : a whole number of few digits, as most are, is counted as it is read.
func (p *parser) float() (float64, error) {
	start := p.at
	if p.data[p.at] == '-' {
		p.at++
	}
	digits := p.at
	whole := uint64(0)
	for p.at < len(p.data) && p.data[p.at] >= '0' && p.data[p.at] <= '9' {
		whole = whole*10 + uint64(p.data[p.at]-'0')
		p.at++
	}
	if p.at == digits || (p.data[digits] == '0' && p.at-digits > 1) {
		return 0, p.fail("a number is expected")
	}
	plain := p.at >= len(p.data) || (p.data[p.at] != '.' && p.data[p.at] != 'e' && p.data[p.at] != 'E')
	if plain && p.at-digits <= 15 {
		if start != digits {
			// "-0" is the zero which is negative.
			if whole == 0 {
				return math.Copysign(0, -1), nil
			}
			return -float64(whole), nil
		}
		return float64(whole), nil
	}
	if !plain {
		if p.data[p.at] == '.' {
			p.at++
			fraction := p.at
			for p.at < len(p.data) && p.data[p.at] >= '0' && p.data[p.at] <= '9' {
				p.at++
			}
			if p.at == fraction {
				return 0, p.fail("a number is expected")
			}
		}
		if p.at < len(p.data) && (p.data[p.at] == 'e' || p.data[p.at] == 'E') {
			p.at++
			if p.at < len(p.data) && (p.data[p.at] == '+' || p.data[p.at] == '-') {
				p.at++
			}
			exponent := p.at
			for p.at < len(p.data) && p.data[p.at] >= '0' && p.data[p.at] <= '9' {
				p.at++
			}
			if p.at == exponent {
				return 0, p.fail("a number is expected")
			}
		}
	}
	// The digits are read where they are : nothing keeps them.
	number, err := strconv.ParseFloat(unsafe.String(&p.data[start], p.at-start), 64)
	if err != nil && !errors.Is(err, strconv.ErrRange) {
		return 0, p.fail("a number is expected")
	}
	if math.IsInf(number, 0) {
		return 0, p.fail("a number is too large")
	}
	return number, nil
}

// ───────────────────────────────────────── writing ─────────────────────────────────────────

const hexDigits = "0123456789abcdef"

// appendText writes a text as `encoding/json` does : `<`, `>`, `&` and the two line separators of JavaScript as
// their escapes, what is no UTF-8 as the character which stands for it.
func appendText(out []byte, text string) []byte {
	out = append(out, '"')
	start := 0
	for at := 0; at < len(text); {
		c := text[at]
		if c < utf8.RuneSelf {
			if c >= 0x20 && c != '"' && c != '\\' && c != '<' && c != '>' && c != '&' {
				at++
				continue
			}
			out = append(out, text[start:at]...)
			switch c {
			case '"', '\\':
				out = append(out, '\\', c)
			case '\b':
				out = append(out, '\\', 'b')
			case '\f':
				out = append(out, '\\', 'f')
			case '\n':
				out = append(out, '\\', 'n')
			case '\r':
				out = append(out, '\\', 'r')
			case '\t':
				out = append(out, '\\', 't')
			default:
				out = append(out, '\\', 'u', '0', '0', hexDigits[c>>4], hexDigits[c&0xf])
			}
			at++
			start = at
			continue
		}
		char, size := utf8.DecodeRuneInString(text[at:])
		if char == utf8.RuneError && size == 1 {
			out = append(out, text[start:at]...)
			out = append(out, `�`...)
			at += size
			start = at
			continue
		}
		if char == ' ' || char == ' ' {
			out = append(out, text[start:at]...)
			out = append(out, '\\', 'u', '2', '0', '2', hexDigits[char&0xf])
			at += size
			start = at
			continue
		}
		at += size
	}
	out = append(out, text[start:]...)
	return append(out, '"')
}

// appendNumber writes a number as `encoding/json` does, which is how JavaScript writes it. A number which is none
// (NaN, an infinity) is null.
func appendNumber(out []byte, number float64) []byte {
	if math.IsNaN(number) || math.IsInf(number, 0) {
		return append(out, "null"...)
	}
	size := math.Abs(number)
	format := byte('f')
	if size != 0 && (size < 1e-6 || size >= 1e21) {
		format = 'e'
	}
	out = strconv.AppendFloat(out, number, format, -1, 64)
	if format == 'e' {
		// e-09 is written e-9.
		if n := len(out); n >= 4 && out[n-4] == 'e' && out[n-3] == '-' && out[n-2] == '0' {
			out[n-2] = out[n-1]
			out = out[:n-1]
		}
	}
	return out
}

// tooDeep is what is said of a value which is nested deeper than anything is : it holds itself.
const tooDeep = "the value is nested too deep to be written as JSON : does it contain itself?"

// errOther ends the writing of a writer which writes alone, at a value of another type.
var errOther = errors.New("a value of another type")

// writer writes values. An object a run came with is written with its names in the order they came (order : nil
// when nothing is written for a run), every other object in the order of its letters.
type writer struct {
	order *Order
	// alone : a value of another type ends the writing, where it is handed to `encoding/json` otherwise. A list of a
	// type of its own is tried so first : `encoding/json` writes it whole when it holds such a value.
	alone bool
}

// member writes a member of an object : its name, and its value.
func (w *writer) member(out []byte, first bool, key string, value any, depth int) ([]byte, error) {
	if !first {
		out = append(out, ',')
	}
	out = appendText(out, key)
	out = append(out, ':')
	return w.value(out, value, depth+1)
}

// object writes an object : the names it came with in the order they came, as far as they are still there, then the
// names the code gave it, in the order of their letters. `without` names a member which is left out (none : "").
func (w *writer) object(out []byte, object map[string]any, depth int, without string) ([]byte, error) {
	if len(object) == 0 {
		return append(out, '{', '}'), nil
	}
	out = append(out, '{')
	first := true
	var err error
	came, known := w.order.of(object)
	found := 0
	for _, key := range came {
		value, there := object[key]
		if !there {
			continue
		}
		found++
		if without != "" && key == without {
			continue
		}
		if out, err = w.member(out, first, key, value, depth); err != nil {
			return out, err
		}
		first = false
	}
	if found == len(object) {
		return append(out, '}'), nil
	}
	var few [16]string
	keys := few[:0]
	if known {
		keys = added(object, came, keys)
	} else {
		for key := range object {
			keys = append(keys, key)
		}
		slices.Sort(keys)
	}
	for _, key := range keys {
		if without != "" && key == without {
			continue
		}
		if out, err = w.member(out, first, key, object[key], depth); err != nil {
			return out, err
		}
		first = false
	}
	return append(out, '}'), nil
}

// added are the names of an object which are not among the ones it came with, in the order of their letters.
func added(object map[string]any, came []string, keys []string) []string {
	if len(came) > 32 {
		was := make(map[string]struct{}, len(came))
		for _, key := range came {
			was[key] = struct{}{}
		}
		for key := range object {
			if _, there := was[key]; !there {
				keys = append(keys, key)
			}
		}
	} else {
		for key := range object {
			if !slices.Contains(came, key) {
				keys = append(keys, key)
			}
		}
	}
	slices.Sort(keys)
	return keys
}

// value writes a value. What the code works with is written here ; a value of another type by `encoding/json`, or
// with what says why it can not be written.
func (w *writer) value(out []byte, value any, depth int) ([]byte, error) {
	if depth > writeDepth {
		return out, errors.New(tooDeep)
	}
	switch v := value.(type) {
	case nil:
		return append(out, "null"...), nil
	case string:
		return appendText(out, v), nil
	case bool:
		if v {
			return append(out, "true"...), nil
		}
		return append(out, "false"...), nil
	case float64:
		return appendNumber(out, v), nil
	case int:
		return strconv.AppendInt(out, int64(v), 10), nil
	case int64:
		return strconv.AppendInt(out, v, 10), nil
	case M:
		return w.object(out, v, depth, "")
	case map[string]any:
		return w.object(out, v, depth, "")
	case []any:
		out = append(out, '[')
		for index, item := range v {
			if index > 0 {
				out = append(out, ',')
			}
			var err error
			if out, err = w.value(out, item, depth+1); err != nil {
				return out, err
			}
		}
		return append(out, ']'), nil
	case []M:
		// A list which is none is null, as `encoding/json` writes it.
		if v == nil {
			return append(out, "null"...), nil
		}
		if !w.alone {
			// `encoding/json` writes the whole list when one of its objects holds a value of another type.
			alone := writer{order: w.order, alone: true}
			if written, err := alone.value(out, value, depth); err == nil {
				return written, nil
			}
			return w.other(out, value, depth)
		}
		out = append(out, '[')
		for index, item := range v {
			if index > 0 {
				out = append(out, ',')
			}
			var err error
			if out, err = w.object(out, item, depth+1, ""); err != nil {
				return out, err
			}
		}
		return append(out, ']'), nil
	case []string:
		if v == nil {
			return append(out, "null"...), nil
		}
		out = append(out, '[')
		for index, item := range v {
			if index > 0 {
				out = append(out, ',')
			}
			out = appendText(out, item)
		}
		return append(out, ']'), nil
	}
	if w.alone {
		return out, errOther
	}
	return w.other(out, value, depth)
}

// other writes a value of another type as `encoding/json` does : a number which is no number is null.
//
// What a type of the code writes of itself (`MarshalJSON`, a `json.RawMessage`) passes through `encoding/json` as it
// is, and can hold what the server does not read. The server takes a frame it does not read for an answer which
// holds nothing : such a text is read here and written again, as the runner writes.
func (w *writer) other(out []byte, value any, depth int) (data []byte, err error) {
	defer func() {
		if failed := recover(); failed != nil {
			data, err = out, errors.New(toText(failed))
		}
	}()
	written, err := json.Marshal(plain(value, depth))
	if err != nil {
		return out, err
	}
	if readable(written, depth) {
		return append(out, written...), nil
	}
	again, err := Parse(written)
	if err != nil {
		return out, err
	}
	var plainly writer
	return plainly.value(out, again, depth)
}

// readable is whether the server reads a text `encoding/json` wrote, which stands `depth` deep in what is written :
// no bytes which are no UTF-8, no half of a pair of UTF-16 written as an escape, nothing deeper than it reads.
func readable(text []byte, depth int) bool {
	if !utf8.Valid(text) {
		return false
	}
	for at := 0; at < len(text); at++ {
		switch text[at] {
		case '{', '[':
			if depth++; depth > readDepth {
				return false
			}
		case '}', ']':
			depth--
		case '"':
			for at++; at < len(text) && text[at] != '"'; at++ {
				if text[at] != '\\' {
					continue
				}
				if at++; at >= len(text) || text[at] != 'u' {
					continue
				}
				first, ok := hexAt(text, at+1)
				if !ok {
					return false
				}
				at += 4
				if !utf16.IsSurrogate(first) {
					continue
				}
				// The first half of a pair, and its second half right after it.
				if first >= 0xdc00 || at+2 >= len(text) || text[at+1] != '\\' || text[at+2] != 'u' {
					return false
				}
				if second, ok := hexAt(text, at+3); !ok || second < 0xdc00 || second > 0xdfff {
					return false
				}
				at += 6
			}
		}
	}
	return true
}

// hexAt is the character four hex digits name.
func hexAt(text []byte, from int) (rune, bool) {
	if from < 0 || len(text)-from < 4 {
		return 0, false
	}
	p := parser{data: text, at: from}
	return p.hex()
}

// Marshal is a value as plain JSON : the values the code works with are written at once, a value of another type by
// `encoding/json`.
func Marshal(value any) ([]byte, error) {
	var w writer
	out, err := w.value(make([]byte, 0, 512), value, 0)
	if err != nil {
		return nil, err
	}
	return out, nil
}

func toText(failed any) string {
	switch said := failed.(type) {
	case string:
		return said
	case error:
		return said.Error()
	}
	return "the value can not be written as JSON"
}

// ───────────────────────────────────────── the order names came in ─────────────────────────────────────────

// Order is for the runner : the objects a run came with (in its request, in its answer), each with its names in the
// order they came.
//
// The reader notes every object it reads for a run. The writer writes an object it finds here with those names
// first, in that order, as far as they are still there ; the names the code gave it follow, in the order of their
// letters. An object the code made itself is not here : it is written in the order of its letters, as ever.
//
// The table holds the objects : none of them goes, and leaves its place to another, while the run lasts. It goes
// with its run. Who reads or writes for a run holds the lock of the run.
type Order struct {
	// Where each object is (an object is told from every other by its place), and where its names end in `names`.
	objects []unsafe.Pointer
	ends    []uint32
	names   []string
	// The names of the objects which are being read : those of an object wait here until it ends.
	pending []string
	// The first `indexed` objects by their places, once there are many (gather).
	index   map[unsafe.Pointer]uint32
	indexed int
	// The room a run of few objects needs : taken with the table.
	room struct {
		objects [8]unsafe.Pointer
		ends    [8]uint32
		names   [32]string
		pending [16]string
	}
}

// fewObjects is up to how many objects one is looked for among all of them, one after the other.
const fewObjects = 16

func newOrder() *Order {
	o := &Order{}
	o.objects, o.ends, o.names, o.pending = o.room.objects[:0], o.room.ends[:0], o.room.names[:0], o.room.pending[:0]
	return o
}

// placeOf is where an object is : a map of Go is the place of what it holds.
func placeOf(object map[string]any) unsafe.Pointer {
	return *(*unsafe.Pointer)(unsafe.Pointer(&object))
}

// read reads a text a run came with : its objects are noted. `twice` : an object of it names a key twice.
func (o *Order) read(text []byte) (value any, twice bool, err error) {
	o.pending = o.pending[:0]
	p := parser{data: text, order: o}
	value, err = p.whole()
	return value, p.twice, err
}

// take notes an object which was read : its names are the ones which wait from `from` on. A name which was written
// twice keeps its first place.
func (o *Order) take(object map[string]any, from int, twice bool) {
	names := o.pending[from:]
	if twice {
		kept := names[:0]
		for _, name := range names {
			if !slices.Contains(kept, name) {
				kept = append(kept, name)
			}
		}
		names = kept
	}
	o.note(object, names)
	o.pending = o.pending[:from]
}

// note keeps the names of an object. What is noted last of an object is what is known of it.
func (o *Order) note(object map[string]any, names []string) {
	o.objects = append(o.objects, placeOf(object))
	o.names = append(o.names, names...)
	o.ends = append(o.ends, uint32(len(o.names)))
}

// Add is for the runner : names it gives an object itself. They are written after the ones the object came with, in
// this order.
func (o *Order) Add(object M, names ...string) {
	came, _ := o.of(object)
	// (Nothing is being read : the room of the names which wait is free.)
	given := append(o.pending[:0], came...)
	for _, name := range names {
		if !slices.Contains(given, name) {
			given = append(given, name)
		}
	}
	o.note(object, given)
	o.pending = given[:0]
}

// gather is for who is about to write : many objects are found by their places from now on, not looked for among
// all of them. By who holds the lock of the run alone.
func (o *Order) gather() {
	if o == nil || len(o.objects) <= fewObjects {
		return
	}
	if o.index == nil {
		o.index = make(map[unsafe.Pointer]uint32, len(o.objects))
	}
	for ; o.indexed < len(o.objects); o.indexed++ {
		o.index[o.objects[o.indexed]] = uint32(o.indexed)
	}
}

// of gives the names an object came with, in the order they came. False for an object which did not come with the
// run : the code made it. Nothing is changed here : several may ask at a time.
func (o *Order) of(object map[string]any) ([]string, bool) {
	if o == nil || len(o.objects) == 0 || object == nil {
		return nil, false
	}
	place := placeOf(object)
	// The ones which were noted since the last gathering (all of them, while they are few), the last one first.
	at := -1
	for index := len(o.objects) - 1; index >= o.indexed; index-- {
		if o.objects[index] == place {
			at = index
			break
		}
	}
	if at < 0 && o.indexed > 0 {
		if found, there := o.index[place]; there {
			at = int(found)
		}
	}
	if at < 0 {
		return nil, false
	}
	from := uint32(0)
	if at > 0 {
		from = o.ends[at-1]
	}
	return o.names[from:o.ends[at]], true
}

// Marshal is for the runner : a value as plain JSON, the objects the run came with in the order of their names.
func (o *Order) Marshal(value any) ([]byte, error) {
	o.gather()
	w := writer{order: o}
	out, err := w.value(make([]byte, 0, 512), value, 0)
	if err != nil {
		return nil, err
	}
	return out, nil
}

// ───────────────────────────────────────── a text against a value ─────────────────────────────────────────

// sameAs is whether a text of JSON says a value : whether the writer writes of the value what it writes of what the
// reader reads of the text, the names of an object in any order. Nothing is written, and nothing is made of the
// text. The text is JSON which names no key twice in an object : who asks has read it.
//
// `sure` is false when it can not be told so : the value holds what `encoding/json` writes (a struct of the code),
// a whole number past 2^53, or a text which is no UTF-8. Both are written then, and the two texts tell.
func sameAs(text []byte, value any) (same, sure bool) {
	c := comparer{parser: parser{data: text}}
	c.space()
	same = c.same(value, 0)
	if c.unsure {
		return false, false
	}
	if !same {
		return false, true
	}
	c.space()
	return c.at == len(c.data), true
}

// sameWritten is whether a text of JSON says a value, told by writing both : what is read of the text, and the
// value, in the order of the letters of their names. What can not be written is the same as what can not be.
func sameWritten(text []byte, value any) bool {
	was, err := Parse(text)
	if err != nil {
		return false
	}
	before, failedBefore := Marshal(was)
	now, failedNow := Marshal(value)
	if failedBefore != nil || failedNow != nil {
		return failedBefore != nil && failedNow != nil
	}
	return bytes.Equal(before, now)
}

// comparer reads a text, and holds what it reads against a value.
type comparer struct {
	parser
	unsure bool
}

// doubt : the two can not be told apart here.
func (c *comparer) doubt() bool {
	c.unsure = true
	return false
}

func (c *comparer) same(value any, depth int) bool {
	if c.at >= len(c.data) || depth >= maxDepth {
		return c.doubt()
	}
	// What the writer hands to `encoding/json` is not known here.
	switch value.(type) {
	case nil, string, bool, float64, int, int64, M, map[string]any, []any, []M, []string:
	default:
		return c.doubt()
	}
	switch first := c.data[c.at]; {
	case first == '{':
		switch object := value.(type) {
		case M:
			return c.object(object, depth)
		case map[string]any:
			return c.object(object, depth)
		}
		return false
	case first == '[':
		switch list := value.(type) {
		case []any:
			return c.list(len(list), func(index int) bool { return c.same(list[index], depth+1) })
		case []M:
			// A list which is none is written null.
			return list != nil && c.list(len(list), func(index int) bool { return c.same(list[index], depth+1) })
		case []string:
			return list != nil && c.list(len(list), func(index int) bool {
				return c.at < len(c.data) && c.data[c.at] == '"' && c.text(list[index])
			})
		}
		return false
	case first == '"':
		text, is := value.(string)
		return is && c.text(text)
	case first == '-' || (first >= '0' && first <= '9'):
		said, err := c.float()
		if err != nil {
			return c.doubt()
		}
		switch number := value.(type) {
		case float64:
			return math.Float64bits(number) == math.Float64bits(said)
		case int:
			return c.whole(int64(number), said)
		case int64:
			return c.whole(number, said)
		}
		return false
	case first == 't':
		if c.word("true") != nil {
			return c.doubt()
		}
		flag, is := value.(bool)
		return is && flag
	case first == 'f':
		if c.word("false") != nil {
			return c.doubt()
		}
		flag, is := value.(bool)
		return is && !flag
	case first == 'n':
		if c.word("null") != nil {
			return c.doubt()
		}
		// What is written null : nothing, a number which is none, a list of a type of its own which is none.
		switch nothing := value.(type) {
		case nil:
			return true
		case float64:
			return math.IsNaN(nothing) || math.IsInf(nothing, 0)
		case []M:
			return nothing == nil
		case []string:
			return nothing == nil
		}
		return false
	}
	return c.doubt()
}

// whole holds a whole number of the code against the number a text says. Past 2^53 the writer writes digits which
// no number read from a text has.
func (c *comparer) whole(number int64, said float64) bool {
	if number > 1<<53 || number < -(1<<53) {
		return c.doubt()
	}
	if number == 0 {
		// 0 is written `0` : the zero which is negative is `-0`.
		return math.Float64bits(said) == 0
	}
	return float64(number) == said
}

func (c *comparer) object(object map[string]any, depth int) bool {
	c.at++
	c.space()
	if c.at < len(c.data) && c.data[c.at] == '}' {
		c.at++
		return len(object) == 0
	}
	for seen := 1; ; seen++ {
		c.space()
		if c.at >= len(c.data) || c.data[c.at] != '"' {
			return c.doubt()
		}
		value, has, read := c.member(object)
		if !read {
			return c.doubt()
		}
		if !has {
			return false
		}
		c.space()
		if c.at >= len(c.data) || c.data[c.at] != ':' {
			return c.doubt()
		}
		c.at++
		c.space()
		if !c.same(value, depth+1) {
			return false
		}
		c.space()
		if c.at >= len(c.data) {
			return c.doubt()
		}
		switch c.data[c.at] {
		case ',':
			c.at++
		case '}':
			c.at++
			// Every name of the text is one of the object : it has no other when it has as many.
			return seen == len(object)
		default:
			return c.doubt()
		}
	}
}

// member reads a key of the text, and gives what the object has under it. A key without an escape, as most are, is
// looked for where it stands : nothing is made of it.
func (c *comparer) member(object map[string]any) (value any, has bool, read bool) {
	start := c.at + 1
	for at := start; at < len(c.data); at++ {
		switch b := c.data[at]; {
		case b == '"':
			c.at = at + 1
			value, has = object[string(c.data[start:at])]
			// A key which is no UTF-8 is read as the characters which stand for its bytes.
			if !has && !utf8.Valid(c.data[start:at]) {
				return nil, false, false
			}
			return value, has, true
		case b == '\\' || b < 0x20:
			key, err := c.parser.text()
			if err != nil {
				return nil, false, false
			}
			value, has = object[key]
			return value, has, true
		}
	}
	return nil, false, false
}

// list holds the items of a list of the text against the ones of a list of `length` items : `same` holds the item
// the reader stands at against the one at an index.
func (c *comparer) list(length int, same func(index int) bool) bool {
	c.at++
	c.space()
	if c.at < len(c.data) && c.data[c.at] == ']' {
		c.at++
		return length == 0
	}
	for index := 0; ; index++ {
		if index >= length {
			return false
		}
		c.space()
		if !same(index) {
			return false
		}
		c.space()
		if c.at >= len(c.data) {
			return c.doubt()
		}
		switch c.data[c.at] {
		case ',':
			c.at++
		case ']':
			c.at++
			return index+1 == length
		default:
			return c.doubt()
		}
	}
}

// text holds a text of the code against the text the reader stands at. Without an escape, as most are, the bytes
// are held against each other where they stand.
func (c *comparer) text(text string) bool {
	start := c.at + 1
	for at := start; at < len(c.data); at++ {
		switch b := c.data[at]; {
		case b == '"':
			c.at = at + 1
			if string(c.data[start:at]) == text {
				return true
			}
			// Bytes which are no UTF-8 are read, and written, as the character which stands for them.
			if !utf8.Valid(c.data[start:at]) || !utf8.ValidString(text) {
				return c.doubt()
			}
			return false
		case b == '\\' || b < 0x20:
			said, err := c.parser.text()
			if err != nil {
				return c.doubt()
			}
			if said == text {
				return true
			}
			if !utf8.ValidString(text) {
				return c.doubt()
			}
			return false
		}
	}
	return c.doubt()
}
