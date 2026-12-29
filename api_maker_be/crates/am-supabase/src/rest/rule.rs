//! The stored text of a view, read : what PostgreSQL keeps in `pg_rewrite.ev_action` (its tree of nodes, as `outNode`
//! writes it), and out of it the columns of tables the view shows unchanged.

/// A column of a view which shows a column of a relation unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Shown {
    /// Its name in the view.
    pub name: String,
    /// The relation it comes from, a table or a view.
    pub table: i64,
    /// The number of the column there.
    pub column: i64,
}

/// A node : `{TAG :field value …}`, a list between parentheses, or a word.
#[derive(Debug)]
pub(super) enum Node<'a> {
    Object(&'a str, Vec<(&'a str, Node<'a>)>),
    List(Vec<Node<'a>>),
    Word(&'a str),
}

impl<'a> Node<'a> {
    pub(super) fn field(&self, name: &str) -> Option<&Self> {
        match self {
            Self::Object(_, fields) => fields.iter().find(|(found, _)| *found == name).map(|(_, value)| value),
            _ => None,
        }
    }
    pub(super) fn is(&self, wanted: &str) -> bool {
        matches!(self, Self::Object(tag, _) if *tag == wanted)
    }
    /// The kind of a node, nothing for a list or a word.
    pub(super) fn tag(&self) -> &'a str {
        match self {
            Self::Object(tag, _) => tag,
            _ => "",
        }
    }
    pub(super) fn items(&self) -> &[Self] {
        match self {
            Self::List(items) => items,
            _ => &[],
        }
    }
    pub(super) fn word(&self) -> Option<&'a str> {
        match self {
            Self::Word(word) => Some(word),
            _ => None,
        }
    }
    pub(super) fn number(&self, name: &str) -> Option<i64> {
        self.field(name)?.word()?.parse().ok()
    }
    /// The item at a number which begins at 1.
    pub(super) fn at(&self, number: i64) -> Option<&Self> {
        self.items().get(usize::try_from(number).ok()?.checked_sub(1)?)
    }
}

/// Deeper than any view goes : a text which nests more is not read.
const DEEPEST: usize = 2000;

struct Reader<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Reader<'a> {
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }
    fn blanks(&mut self) {
        while self.peek().is_some_and(|byte| byte.is_ascii_whitespace()) {
            self.at += 1;
        }
    }
    /// A word up to a blank or a bracket ; a backslash keeps the character after it, quotes are part of the word.
    fn word(&mut self) -> &'a str {
        let from = self.at;
        while let Some(byte) = self.peek() {
            match byte {
                b'\\' => self.at += 2,
                b' ' | b'\n' | b'\t' | b'(' | b')' | b'{' | b'}' => break,
                _ => self.at += 1,
            }
        }
        // After a backslash the character may be of several bytes.
        while !self.text.is_char_boundary(self.at.min(self.text.len())) {
            self.at += 1;
        }
        self.at = self.at.min(self.text.len());
        &self.text[from..self.at]
    }
    fn node(&mut self, depth: usize) -> Option<Node<'a>> {
        if depth > DEEPEST {
            return None;
        }
        self.blanks();
        match self.peek()? {
            b'{' => {
                self.at += 1;
                let tag = self.word();
                let mut fields: Vec<(&str, Node<'a>)> = Vec::new();
                loop {
                    self.blanks();
                    match self.peek()? {
                        b'}' => {
                            self.at += 1;
                            return Some(Node::Object(tag, fields));
                        }
                        b':' => {
                            let name = self.word().trim_start_matches(':');
                            self.blanks();
                            // A field with nothing after its name.
                            let value =
                                if matches!(self.peek()?, b'}') { Node::Word("") } else { self.node(depth + 1)? };
                            fields.push((name, value));
                        }
                        // The rest of a value of several words (the bytes of a constant).
                        b')' => return None,
                        _ => drop(self.node(depth + 1)?),
                    }
                }
            }
            b'(' => {
                self.at += 1;
                let mut items = Vec::new();
                loop {
                    self.blanks();
                    match self.peek()? {
                        b')' => {
                            self.at += 1;
                            return Some(Node::List(items));
                        }
                        b'}' => return None,
                        _ => items.push(self.node(depth + 1)?),
                    }
                }
            }
            b')' | b'}' => None,
            _ => Some(Node::Word(self.word())),
        }
    }
}

/// The tree of a rule. None when the text is no such tree.
pub(super) fn read(rule: &str) -> Option<Node<'_>> {
    (Reader { text: rule, at: 0 }).node(0)
}

/// The columns a view shows unchanged, from the text of its rule : each entry of the target list of its query, as
/// PostgreSQL wrote `resorigtbl` and `resorigcol` for it. None when the text is not such a tree.
pub(super) fn shown_by(rule: &str) -> Vec<Shown> {
    let Some(tree) = read(rule) else { return Vec::new() };
    let Some(query) = tree.items().iter().find(|node| node.is("QUERY")) else { return Vec::new() };
    let listed = query.field("targetList").map(Node::items).unwrap_or_default();
    listed
        .iter()
        .filter(|entry| entry.field("resjunk").and_then(Node::word) != Some("true"))
        .filter_map(|entry| {
            let (table, column) = (entry.number("resorigtbl")?, entry.number("resorigcol")?);
            (table != 0).then_some(())?;
            Some(Shown { name: unescaped(entry.field("resname")?.word()?), table, column })
        })
        .collect()
}

/// A name as `outNode` writes it : backslashes before characters which would end it.
fn unescaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        out.push(if character == '\\' { characters.next().unwrap_or_default() } else { character });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_columns_a_view_shows_are_read_from_its_rule() {
        // The shape PostgreSQL 17 writes (trimmed) : a subquery in the range table has entries of its own, which are
        // not the view's ; a constant has several words ; a name may hold a bracket.
        let rule = r#"({QUERY :commandType 1 :querySource 0 :canSetTag true :utilityStmt <> :resultRelation 0 :hasAggs false
             :rtable ({RANGETBLENTRY :alias <> :eref {ALIAS :aliasname t :colnames ("id" "a\(b")} :rtekind 1 :subquery
             {QUERY :commandType 1 :rtable ({RANGETBLENTRY :rtekind 0 :relid 999}) :jointree {FROMEXPR :fromlist
             ({RANGETBLREF :rtindex 1}) :quals <>} :targetList ({TARGETENTRY :expr {VAR :varno 1 :varattno 9} :resno 1
             :resname inner_id :ressortgroupref 0 :resorigtbl 999 :resorigcol 9 :resjunk false})}}
             {RANGETBLENTRY :rtekind 0 :relid 16420})
             :jointree {FROMEXPR :fromlist ({JOINEXPR :jointype 1 :isNatural false :larg {RANGETBLREF :rtindex 1}
             :rarg {RANGETBLREF :rtindex 2} :quals {CONST :consttype 23 :constvalue 4 [ 1 0 0 0 ]} :rtindex 3}) :quals <>}
             :targetList ({TARGETENTRY :expr {VAR :varno 1 :varattno 1} :resno 1 :resname a\(b :ressortgroupref 0
             :resorigtbl 16443 :resorigcol 1 :resjunk false} {TARGETENTRY :expr {FUNCEXPR :funcid 1} :resno 2
             :resname task_count :ressortgroupref 0 :resorigtbl 0 :resorigcol 0 :resjunk false} {TARGETENTRY :expr
             {VAR :varno 2 :varattno 3} :resno 3 :resname project_name :ressortgroupref 0 :resorigtbl 16420
             :resorigcol 3 :resjunk false}) :override 0})"#;
        let shown = |name: &str, table: i64, column: i64| Shown { name: name.to_owned(), table, column };
        assert_eq!(shown_by(rule), [shown("a(b", 16443, 1), shown("project_name", 16420, 3)]);
        for broken in ["", "nothing", "({QUERY", "({QUERY :targetList (})", "{QUERY :targetList ()}", "(\\"] {
            assert!(shown_by(broken).is_empty(), "{broken}");
        }
    }
}
