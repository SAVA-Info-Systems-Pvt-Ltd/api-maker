//! Places in the compiled JavaScript of a website as places of its files : the lines of the stack of an error are
//! the lines of the TSX the developer wrote.

/// A source map, read for its lines : for every line of the JavaScript, its segments (column of the JavaScript,
/// line and column of the file), in their order.
#[derive(Debug, Clone, Default)]
pub struct Map {
    lines: Vec<Vec<(u32, u32, u32)>>,
}

impl Map {
    /// Reads a source map (version 3, as JSON). A map which can not be read maps nothing.
    #[must_use]
    pub fn read(json: &str) -> Self {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(json) else { return Self::default() };
        let Some(mappings) = value.get("mappings").and_then(serde_json::Value::as_str) else { return Self::default() };
        let mut lines = Vec::new();
        let (mut source_line, mut source_column) = (0_i64, 0_i64);
        for line in mappings.split(';') {
            let mut segments = Vec::new();
            let mut column = 0_i64;
            for segment in line.split(',').filter(|segment| !segment.is_empty()) {
                let Some(fields) = decode(segment) else { break };
                column += fields.first().copied().unwrap_or(0);
                if fields.len() >= 4 {
                    source_line += fields[2];
                    source_column += fields[3];
                    if let (Ok(column), Ok(line), Ok(source)) =
                        (u32::try_from(column), u32::try_from(source_line), u32::try_from(source_column))
                    {
                        segments.push((column, line, source));
                    }
                }
            }
            lines.push(segments);
        }
        Self { lines }
    }

    /// The place in the file (line and column from 1) of a place of the JavaScript (line and column from 1) : the
    /// segment of the line at or before the column, else the first one of the line.
    #[must_use]
    pub fn original(&self, line: u32, column: u32) -> Option<(u32, u32)> {
        let segments = self.lines.get(usize::try_from(line.checked_sub(1)?).ok()?)?;
        let column = column.saturating_sub(1);
        let found = segments.iter().rev().find(|(at, _, _)| *at <= column).or_else(|| segments.first())?;
        Some((found.1 + 1, found.2 + 1))
    }
}

/// The numbers of a segment, from Base64 VLQ.
fn decode(segment: &str) -> Option<Vec<i64>> {
    let mut numbers = Vec::with_capacity(5);
    let (mut value, mut shift) = (0_i64, 0_u32);
    for byte in segment.bytes() {
        let digit = i64::from(match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        });
        if shift > 60 {
            return None;
        }
        value += (digit & 31) << shift;
        if digit & 32 == 0 {
            numbers.push(if value & 1 == 1 { -(value >> 1) } else { value >> 1 });
            value = 0;
            shift = 0;
        } else {
            shift += 5;
        }
    }
    Some(numbers)
}

/// A stack of QuickJS with every place of a module of the website written as the place of its file : `at Page
/// (pages/index.tsx:13:9)`. `maps` gives the map of a file by its name, and `offset` the lines its module was moved
/// down by when it was wrapped.
#[must_use]
pub fn map_stack<'a>(stack: &str, maps: impl Fn(&str) -> Option<&'a Map>, offset: u32) -> String {
    stack
        .lines()
        .map(|line| {
            let Some(open) = line.rfind('(') else { return line.to_owned() };
            let Some(close) = line[open..].find(')').map(|at| open + at) else { return line.to_owned() };
            let place = &line[open + 1..close];
            let mut parts = place.rsplitn(3, ':');
            let (column, row, file) = match (parts.next(), parts.next(), parts.next()) {
                (Some(column), Some(row), Some(file)) => (column.parse::<u32>().ok(), row.parse::<u32>().ok(), file),
                _ => {
                    let mut parts = place.rsplitn(2, ':');
                    match (parts.next(), parts.next()) {
                        (Some(row), Some(file)) => (Some(1), row.parse::<u32>().ok(), file),
                        _ => return line.to_owned(),
                    }
                }
            };
            let (Some(row), Some(column)) = (row, column) else { return line.to_owned() };
            let Some(map) = maps(file) else { return line.to_owned() };
            match map.original(row.saturating_sub(offset), column) {
                Some((row, column)) => format!("{}({file}:{row}:{column}){}", &line[..open], &line[close + 1..]),
                None => line.to_owned(),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segments_are_read_from_base64_vlq() {
        assert_eq!(decode("AAAA"), Some(vec![0, 0, 0, 0]));
        assert_eq!(decode("AACA"), Some(vec![0, 0, 1, 0]));
        assert_eq!(decode("gBAAD"), Some(vec![16, 0, 0, -1]));
        assert_eq!(decode("A!"), None);
    }

    #[test]
    fn a_place_of_the_javascript_is_a_place_of_the_file() {
        // `"use strict";`, then `const x = 1;` made from line 1 of the file (`x` at column 7 of both), then
        // `throw new Error()` from its line 3.
        let map = Map::read(r#"{"version":3,"sources":["a.ts"],"names":[],"mappings":";AAAA,MAAM;AAEN"}"#);
        assert_eq!(map.original(2, 1), Some((1, 1)));
        assert_eq!(map.original(2, 5), Some((1, 1)), "a column between two segments is the one before it");
        assert_eq!(map.original(2, 7), Some((1, 7)));
        assert_eq!(map.original(3, 5), Some((3, 1)));
        assert_eq!(map.original(1, 1), None, "the line the compiler added maps nowhere");
        assert_eq!(map.original(9, 1), None);
        assert_eq!(Map::read("not json").original(1, 1), None);
    }

    #[test]
    fn the_places_of_a_stack_are_the_places_of_the_files() {
        let map = Map::read(r#"{"version":3,"sources":["pages/a.tsx"],"names":[],"mappings":";AAAA,MAAM;AAEN"}"#);
        let stack = "Error: no\n    at Page (pages/a.tsx:4:5)\n    at render (am-ssr/runtime.js:10:3)\n    at <anonymous> (pages/a.tsx:3)\n    at native";
        let mapped = map_stack(stack, |file| (file == "pages/a.tsx").then_some(&map), 1);
        assert_eq!(
            mapped,
            "Error: no\n    at Page (pages/a.tsx:3:1)\n    at render (am-ssr/runtime.js:10:3)\n    at <anonymous> (pages/a.tsx:1:1)\n    at native"
        );
    }
}
