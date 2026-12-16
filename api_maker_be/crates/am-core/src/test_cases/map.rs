//! From what V8 counted to the lines of a TypeScript file (`CoverageMapUtils`).
//!
//! V8 reports, per function, ranges of the script with how many times each ran : the range of the function and,
//! for code compiled after the profiler started, the blocks inside it. A line takes the count of the innermost
//! range which holds the whole line ; a range which only touches part of a line does not change it. The
//! JavaScript is then mapped to the TypeScript through the source map : a TypeScript line takes the highest count
//! of the JavaScript lines made from it, and a line nothing was made from is not in the report.
//!
//! Offsets and texts are counted in units of UTF-16, as V8 counts them.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use bson::{Bson, Document, doc};

/// The text of one line : where it starts and ends, and where its text without the blanks around it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Line {
    start: usize,
    end: usize,
    text_start: usize,
    text_end: usize,
}

/// The lines of a code, in units of UTF-16 (`lineBounds`).
fn line_bounds(code: &[u16]) -> Vec<Line> {
    let blank = |unit: u16| unit == u16::from(b' ') || unit == u16::from(b'\t') || unit == u16::from(b'\r');
    let mut lines = Vec::new();
    let mut start = 0;
    loop {
        let end = code[start..].iter().position(|unit| *unit == u16::from(b'\n')).map_or(code.len(), |at| start + at);
        let mut text_start = start;
        while text_start < end && blank(code[text_start]) {
            text_start += 1;
        }
        let mut text_end = end;
        while text_end > text_start && blank(code[text_end - 1]) {
            text_end -= 1;
        }
        lines.push(Line { start, end, text_start, text_end });
        if end == code.len() {
            break;
        }
        start = end + 1;
    }
    lines
}

/// A range V8 counted : `[start, end, count]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    /// The first offset.
    pub start: i64,
    /// The offset after the last one.
    pub end: i64,
    /// How many times it ran.
    pub count: i64,
}

/// The ranges of the functions of a script, as the runner gives them (`functions[].ranges`).
#[must_use]
pub fn ranges_of(functions: &[Bson]) -> Vec<Range> {
    let number = |value: Option<&Bson>| value.and_then(am_value::js::value::as_number).unwrap_or(0.0);
    let mut ranges = Vec::new();
    for function in functions.iter().filter_map(Bson::as_document) {
        for range in function.get_array("ranges").map(Vec::as_slice).unwrap_or_default() {
            let Some(parts) = range.as_array() else { continue };
            #[expect(clippy::cast_possible_truncation, reason = "offsets and counts")]
            ranges.push(Range {
                start: number(parts.first()) as i64,
                end: number(parts.get(1)) as i64,
                count: number(parts.get(2)) as i64,
            });
        }
    }
    ranges
}

/// The executions of every line of `js` (from 1), from the ranges of its functions (`jsLineCounts`).
/// `body_offset` is where `js` starts in the script V8 saw : the wrapper of `new Function`, 0 for a file.
#[must_use]
pub fn js_line_counts(js: &str, ranges: &[Range], body_offset: i64) -> BTreeMap<usize, i64> {
    let code: Vec<u16> = js.encode_utf16().collect();
    let lines = line_bounds(&code);
    let mut ranges: Vec<Range> = ranges
        .iter()
        .map(|range| Range { start: range.start - body_offset, end: range.end - body_offset, count: range.count })
        .collect();
    // The outer ranges first, the inner ones after them : the innermost has the last word on a line.
    ranges.sort_by(|a, b| a.start.cmp(&b.start).then(b.end.cmp(&a.end)));
    let mut counts = BTreeMap::new();
    for range in ranges {
        if range.end <= 0 {
            continue;
        }
        for (index, line) in lines.iter().enumerate() {
            if line.text_start == line.text_end {
                continue;
            }
            #[expect(clippy::cast_possible_wrap, reason = "offsets of a text")]
            let (start, text_start, text_end) = (line.start as i64, line.text_start as i64, line.text_end as i64);
            if start > range.end {
                break;
            }
            if range.start <= text_start && range.end >= text_end {
                counts.insert(index + 1, range.count);
            }
        }
    }
    counts
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// The lines of the source each line of the generated code was made from (lines from 1), read from the
/// `mappings` of a source map.
fn source_lines_of_generated(mappings: &str) -> HashMap<usize, BTreeSet<usize>> {
    let mut lines: HashMap<usize, BTreeSet<usize>> = HashMap::new();
    let mut original_line: i64 = 0;
    for (generated, row) in mappings.split(';').enumerate() {
        for segment in row.split(',').filter(|segment| !segment.is_empty()) {
            let mut values = Vec::with_capacity(5);
            let (mut value, mut shift) = (0_i64, 0_u32);
            for letter in segment.bytes() {
                let Some(digit) = BASE64.iter().position(|known| *known == letter) else { break };
                #[expect(clippy::cast_possible_wrap, reason = "a digit of base 64")]
                let digit = digit as i64;
                value += (digit & 31) << shift;
                if digit & 32 == 0 {
                    values.push(if value & 1 == 1 { -(value >> 1) } else { value >> 1 });
                    value = 0;
                    shift = 0;
                } else {
                    shift += 5;
                }
            }
            if values.len() >= 4 {
                original_line += values[2];
                #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a line of the source")]
                lines.entry(generated + 1).or_default().insert((original_line + 1) as usize);
            }
        }
    }
    lines
}

/// The TypeScript lines of the JavaScript lines, through the source map (`tsLineCounts`) : the highest count
/// of the JavaScript lines made from a line. Nothing without a map.
///
/// # Errors
///
/// A source map which is no JSON, or has no `mappings`.
pub fn ts_line_counts(source_map: &str, js_counts: &BTreeMap<usize, i64>) -> Result<BTreeMap<usize, i64>, String> {
    let mut counts = BTreeMap::new();
    if source_map.is_empty() || js_counts.is_empty() {
        return Ok(counts);
    }
    let map: serde_json::Value = serde_json::from_str(source_map).map_err(|error| error.to_string())?;
    let mappings = map.get("mappings").and_then(serde_json::Value::as_str).ok_or("the source map has no mappings")?;
    let lines = source_lines_of_generated(mappings);
    for (js_line, count) in js_counts {
        for ts_line in lines.get(js_line).into_iter().flatten() {
            let at = counts.entry(*ts_line).or_insert(*count);
            if *count > *at {
                *at = *count;
            }
        }
    }
    Ok(counts)
}

/// Two counts of one file as one : a line ran as many times as in both (`mergeLineCounts`).
pub fn merge(into: &mut BTreeMap<usize, i64>, counts: &BTreeMap<usize, i64>) {
    for (line, count) in counts {
        *into.entry(*line).or_insert(0) += count;
    }
}

/// `Math.round(covered / total * 1000) / 10`, 100 for nothing.
fn percent(covered: usize, total: usize) -> f64 {
    if total == 0 {
        return 100.0;
    }
    #[expect(clippy::cast_precision_loss, reason = "numbers of lines")]
    let ratio = covered as f64 / total as f64 * 1000.0;
    (ratio + 0.5).floor() / 10.0
}

/// The lines, the covered ones and their percentage (`totalsOf`).
#[must_use]
pub fn totals_of(lines: &BTreeMap<usize, i64>) -> Document {
    let total = lines.len();
    let covered = lines.values().filter(|count| **count > 0).count();
    totals(covered, total)
}

fn totals(covered: usize, total: usize) -> Document {
    doc! {
        "lines": i64::try_from(total).unwrap_or(i64::MAX),
        "covered": i64::try_from(covered).unwrap_or(i64::MAX),
        "percent": am_value::json5::number_value(percent(covered, total)),
    }
}

/// The totals of several files (`sumTotals`).
#[must_use]
pub fn sum_totals(files: &[Document]) -> Document {
    let number = |file: &Document, name: &str| {
        file.get_document("totals")
            .ok()
            .and_then(|totals| totals.get(name))
            .and_then(am_value::js::value::as_number)
            .unwrap_or(0.0)
    };
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "numbers of lines")]
    let (lines, covered) = files.iter().fold((0_usize, 0_usize), |(lines, covered), file| {
        (lines + number(file, "lines") as usize, covered + number(file, "covered") as usize)
    });
    totals(covered, lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_takes_the_count_of_the_innermost_range_which_holds_it() {
        let js = "function a(x) {\n  if (x) {\n    return 1;\n  }\n  return 2;\n}\n";
        // The whole function ran once, its `if` block never.
        let block_start = i64::try_from(js.find("{\n    return 1").expect("the block")).expect("an offset");
        let block_end = i64::try_from(js.find("  return 2").expect("after the block")).expect("an offset") - 1;
        let ranges = [
            Range { start: 0, end: i64::try_from(js.len()).expect("a length"), count: 1 },
            Range { start: block_start, end: block_end, count: 0 },
        ];
        let counts = js_line_counts(js, &ranges, 0);
        assert_eq!(counts.get(&1), Some(&1));
        assert_eq!(counts.get(&2), Some(&1), "a range which only touches part of a line does not change it");
        assert_eq!(counts.get(&3), Some(&0));
        assert_eq!(counts.get(&5), Some(&1));
        assert_eq!(counts.get(&7), None, "a line without text");
    }

    #[test]
    fn the_wrapper_of_new_function_is_taken_off() {
        let js = "return 1;";
        let counts = js_line_counts(js, &[Range { start: 40, end: 49, count: 3 }], 40);
        assert_eq!(counts.get(&1), Some(&3));
    }

    #[test]
    fn offsets_are_units_of_utf16() {
        let js = "const a = '😀';\nconst b = 2;";
        // V8 counts the emoji as two units : the second line starts at 16.
        let counts = js_line_counts(js, &[Range { start: 16, end: 28, count: 4 }], 0);
        assert_eq!(counts.get(&2), Some(&4));
        assert_eq!(counts.get(&1), None);
    }

    #[test]
    fn source_maps_lead_from_javascript_lines_to_typescript_lines() {
        // Line 1 of the JavaScript from line 1, line 2 from line 3, line 3 from lines 3 and 4.
        let map = r#"{"version":3,"sources":["a.ts"],"names":[],"mappings":"AAAA;AAEA;AAAA,AACA"}"#;
        let js: BTreeMap<usize, i64> = [(1, 5), (2, 2), (3, 7), (9, 1)].into_iter().collect();
        let ts = ts_line_counts(map, &js).expect("a map");
        assert_eq!(ts.get(&1), Some(&5));
        assert_eq!(ts.get(&3), Some(&7), "the highest count");
        assert_eq!(ts.get(&4), Some(&7));
        assert_eq!(ts.len(), 3);
        assert!(ts_line_counts("not json", &js).is_err());
        assert!(ts_line_counts("", &js).expect("nothing").is_empty());
    }

    #[test]
    fn totals_are_rounded_to_a_tenth() {
        let lines: BTreeMap<usize, i64> = [(1, 1), (2, 0), (3, 4)].into_iter().collect();
        let totals = totals_of(&lines);
        assert_eq!(totals.get_i64("lines").ok(), Some(3));
        assert_eq!(totals.get_i64("covered").ok(), Some(2));
        assert_eq!(totals.get_f64("percent").ok(), Some(66.7));
        assert_eq!(totals_of(&BTreeMap::new()).get_i32("percent").ok(), Some(100));
        let mut into = lines.clone();
        merge(&mut into, &lines);
        assert_eq!(into.get(&3), Some(&8));
        let summed = sum_totals(&[doc! { "totals": totals.clone() }, doc! { "totals": totals }]);
        assert_eq!(summed.get_i64("lines").ok(), Some(6));
    }
}
