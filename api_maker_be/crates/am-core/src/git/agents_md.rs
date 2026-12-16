//! `AGENTS.md` at the root of the repository of an account : what an AI agent working in it (Codex, Claude Code,
//! Cursor, Copilot…) needs to know of API Maker. Agents read the file before they work in a folder.
//!
//! API Maker owns one block of the file, between [`BEGIN`] and [`END`] : the guide of this version of API Maker
//! ([`crate::standalone::AGENTS_MD`]). Every commit writes the block again, the text around it is the account's and
//! stays as it is :
//!
//! - a repository without the file gets the block alone;
//! - a file with a block gets the one of today in its place (several blocks become one, where the first one was; a
//!   block whose end is gone runs to the end of the file);
//! - a file the account wrote without a block gets the block after its text.
//!
//! The local client never writes the file into its folder : git refuses a pull which would write a file of the branch
//! over a file it does not track, even one with the same text. The file comes to a clone with the commits of the
//! branch.

/// The beginning of the first line of the block.
pub const BEGIN: &str = "<!-- api-maker:begin";

/// The last line of the block.
pub const END: &str = "<!-- api-maker:end -->";

/// The first line of the block : what it is, for the persons who read the file.
const BEGIN_LINE: &str =
    "<!-- api-maker:begin : written on every commit. Edit outside this block : it is written again. -->";

/// The block of API Maker, its two lines included, with the end of its last line.
#[must_use]
pub fn block() -> String {
    format!("{BEGIN_LINE}\n{}\n{END}\n", crate::standalone::AGENTS_MD.trim())
}

/// The text of `AGENTS.md` with the block of today (see the module), from the text the repository has (`None` : no
/// such file). `None` when the file is that already : nothing to write.
#[must_use]
pub fn merged(current: Option<&str>) -> Option<String> {
    let Some(current) = current else { return Some(block()) };
    // A file written with the ends of line of Windows keeps them.
    let windows = current.contains("\r\n");
    let block = if windows { block().replace('\n', "\r\n") } else { block() };
    let mut out = String::with_capacity(current.len() + block.len());
    let mut rest = current;
    let mut placed = false;
    while let Some(at) = rest.find(BEGIN) {
        out.push_str(&rest[..at]);
        if !placed {
            out.push_str(&block);
            placed = true;
        }
        let from_begin = &rest[at..];
        rest = from_begin.find(END).map_or("", |end| after_line_end(&from_begin[end + END.len()..]));
    }
    out.push_str(rest);
    if !placed {
        let text = current.trim_end_matches(['\r', '\n']);
        out = if text.trim().is_empty() {
            block
        } else {
            let line_end = if windows { "\r\n" } else { "\n" };
            format!("{text}{line_end}{line_end}{block}")
        };
    }
    (out != current).then_some(out)
}

/// The text after the end of the line it starts on (`\n` or `\r\n`), or itself when it starts no new line.
fn after_line_end(text: &str) -> &str {
    text.strip_prefix("\r\n").or_else(|| text.strip_prefix('\n')).unwrap_or(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A block of an older version of API Maker.
    const OLDER: &str = "<!-- api-maker:begin : written by API Maker -->\n# An older guide\n<!-- api-maker:end -->\n";

    #[test]
    fn a_repository_without_the_file_gets_the_block_alone() {
        let written = merged(None).expect("a file");
        assert_eq!(written, block());
        assert!(written.starts_with(BEGIN_LINE) && written.starts_with(BEGIN));
        assert!(written.ends_with(&format!("{END}\n")));
        assert!(written.contains(crate::standalone::AGENTS_MD.trim()));
        assert_eq!(written.matches(BEGIN).count(), 1);
        assert_eq!(written.matches(END).count(), 1);
    }

    #[test]
    fn the_block_of_today_is_written_once_then_left_as_it_is() {
        assert_eq!(merged(Some(&block())), None);
        let with_notes = format!("# Our notes\n\nUse tabs.\n\n{}\n## After\n", block());
        assert_eq!(merged(Some(&with_notes)), None);
    }

    #[test]
    fn an_older_block_is_replaced_and_the_text_around_it_stays() {
        let before = "# Our notes\n\nUse tabs.\n\n";
        let after = "\n## After the block\nKeep me as I am.  \n";
        let written = merged(Some(&format!("{before}{OLDER}{after}"))).expect("written again");
        assert_eq!(written, format!("{before}{}{after}", block()));
        assert!(!written.contains("An older guide"));
    }

    #[test]
    fn a_file_of_the_account_without_a_block_gets_it_after_its_text() {
        let written = merged(Some("# Team notes\nBe kind to the database.\n\n\n")).expect("written");
        assert_eq!(written, format!("# Team notes\nBe kind to the database.\n\n{}", block()));
        assert_eq!(merged(Some("# Team notes")).expect("written"), format!("# Team notes\n\n{}", block()));
        // An empty file, or one of blank lines only, is the block alone.
        assert_eq!(merged(Some("")).expect("written"), block());
        assert_eq!(merged(Some(" \n\n")).expect("written"), block());
    }

    #[test]
    fn a_block_whose_end_is_gone_runs_to_the_end_of_the_file() {
        let written = merged(Some("notes\n<!-- api-maker:begin\nhalf a guide\nno end")).expect("written");
        assert_eq!(written, format!("notes\n{}", block()));
    }

    #[test]
    fn several_blocks_become_one_where_the_first_one_was() {
        let written = merged(Some(&format!("a\n{OLDER}b\n{OLDER}c\n"))).expect("written");
        assert_eq!(written, format!("a\n{}b\nc\n", block()));
        assert_eq!(written.matches(BEGIN).count(), 1);
    }

    #[test]
    fn a_file_with_the_ends_of_line_of_windows_keeps_them() {
        let windows = |text: &str| text.replace('\n', "\r\n");
        let written = merged(Some("# Notes\r\nx\r\n")).expect("written");
        assert_eq!(written, format!("# Notes\r\nx\r\n\r\n{}", windows(&block())));
        assert_eq!(merged(Some(&written)), None, "the second commit writes nothing");
        let replaced = merged(Some(&windows(&format!("a\n{OLDER}b\n")))).expect("written");
        assert_eq!(replaced, windows(&format!("a\n{}b\n", block())));
    }

    #[test]
    fn a_second_commit_writes_nothing() {
        for current in [
            None,
            Some(String::new()),
            Some("# Team notes\n".to_owned()),
            Some(format!("x\n{OLDER}y\n")),
            Some(format!("{OLDER}{OLDER}")),
            Some("a\r\n<!-- api-maker:begin\r\nhalf".to_owned()),
        ] {
            let first = merged(current.as_deref()).expect("the first commit writes the block");
            assert_eq!(merged(Some(&first)), None, "{current:?}");
        }
    }
}
