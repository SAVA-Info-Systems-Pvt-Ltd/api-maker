//! What is known of lean code : code of an account which needs nothing but what it is handed, and runs in the server
//! itself.
//!
//! Whether compiled code is lean is found by reading it (`am_parse::lean`, in the program `am_tools`), when it is
//! saved : the program seals what it found into the JavaScript it compiled ([`seal`]), as a comment after its last
//! line, and the server reads the seal the first time a request runs the code ([`unseal`]). No request reads code :
//! a request finds out whether code is lean in what the code says of itself.
//!
//! A seal says the version of the rules it was found with ([`RULES`]) and a hash of the code it was found of : the
//! seal of other rules, and a seal of code which changed after it was sealed, are no seal. Such code, and code
//! compiled before seals were (by an older server), is asked of the program once, the first time a
//! request runs it (`Ask::Lean`).

use serde::{Deserialize, Serialize};

/// The rules lean code is found with : a seal of other rules is not read. It changes with any rule of
/// `am_parse::lean` (what it allows, what it says of code), and with the meaning of anything [`Lean`] says.
pub const RULES: u32 = 1;

/// The longest code which is looked at : longer code runs in its sandbox.
pub const LONGEST: usize = 128 * 1024;

/// What lean code may name without declaring it : what JavaScript itself has, and every engine answers the same way.
pub const GLOBALS_OF_LEAN: [&str; 26] = [
    "undefined",
    "NaN",
    "Infinity",
    "Object",
    "Array",
    "String",
    "Number",
    "Boolean",
    "JSON",
    "Math",
    "isNaN",
    "isFinite",
    "parseInt",
    "parseFloat",
    "Symbol",
    "Map",
    "Set",
    "WeakMap",
    "WeakSet",
    "RegExp",
    "Promise",
    "BigInt",
    "encodeURIComponent",
    "decodeURIComponent",
    "encodeURI",
    "decodeURI",
];

/// The properties lean code never reads, whatever it reads them of : their answer is the engine's own, or they lead
/// to what makes things.
pub const NEVER_READ: [&str; 31] = [
    // The words and the order of a place : the engine of the server has none (no ICU).
    "localeCompare",
    "normalize",
    "toLocaleString",
    "toLocaleDateString",
    "toLocaleTimeString",
    "toLocaleUpperCase",
    "toLocaleLowerCase",
    // What makes things, and leads to code made of text.
    "constructor",
    "prototype",
    "__proto__",
    "__defineGetter__",
    "__defineSetter__",
    "__lookupGetter__",
    "__lookupSetter__",
    // How a thing is made of, as the engine lists it.
    "getOwnPropertyDescriptor",
    "getOwnPropertyDescriptors",
    "getOwnPropertyNames",
    "getOwnPropertySymbols",
    // What `g.sys` writes with, sends, or asks of another machine : code which names one of these runs in its sandbox.
    "saveSingleOrMultiple",
    "masterSave",
    "arrayOperations",
    "updateById",
    "updateMany",
    "replaceById",
    "removeById",
    "removeByQuery",
    "callExternalApi",
    "executeQuery",
    "emitEvent",
    "emitEventWS",
    "getAllByStream",
];

/// What lean code may ask of `g.sys` : the calls which only read, by the names a runner of a sandbox knows them
/// by (`g.sys.db.getAll` is `db.getAll`, `g.sys.db.gen.getAllGen` its twin for a table without a schema).
pub const READS: [&str; 15] = [
    "db.getAll",
    "db.query",
    "db.getById",
    "db.count",
    "db.distinct",
    "db.distinctQuery",
    "db.gen.getAllGen",
    "db.gen.queryGen",
    "db.gen.getByIdGen",
    "db.gen.countGen",
    "db.gen.distinctGen",
    "db.gen.distinctQueryGen",
    "system.getSecret",
    "system.getTableMeta",
    "cache.getKey",
];

/// What is known of lean code.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Lean {
    /// The names declared at the top of the code : what they hold never changes once the code was loaded.
    pub top: Vec<String>,
    /// The code asks `g.sys` for something (calls which only read).
    pub asks: bool,
    /// Every place the code asks `g.sys` hands what it is answered straight back as its own answer
    /// (`return await g.sys.db.getAll(…)`, or `const rows = await g.sys…; return rows;`, `let` and `var` alike) : the
    /// code never looks at it. Only the logger may be handed it on the way (`g.logger.log('rows ', rows);` between
    /// the two) : it writes it as JSON, which the server writes of the answer itself. And nothing of the code runs
    /// beside that : it waits for nothing but its calls, has no function which is `async` but the one it gives, and
    /// never names `Promise`.
    pub hands_back: bool,
    /// The code makes no promise, and nothing in it waits : it has no `await`, no function which is `async` but
    /// the one it gives, never names `Promise`, asks nothing of `g.sys`, and names the function it gives nowhere
    /// but where it gives it. Whatever such code does, it has done when the function returns.
    pub makes_no_promise: bool,
    /// Where the word `async` of the function the code gives stands in the code (a byte of it), for code which
    /// makes no promise : without that word the function does the same and gives its value itself, not a promise
    /// of it. `None` for a function which is not `async`, and for code which makes promises.
    pub async_at: Option<u32>,
    /// The parts of `g.req` the code is taken to write : the ones it sets, writes into (itself, or through a name
    /// it gave something of the part), or hands to what may change them. `None` : any of them. A guess, by which
    /// the engine freezes and keeps what the code only reads : a part which is missing here costs a run, never an
    /// answer.
    pub writes: Option<Vec<String>>,
}

impl Lean {
    /// The code with the function it gives no longer `async`, for code which makes no promise : the word is
    /// blanked, so every line and column of the code stays where it is. `None` when there is no such word to
    /// take away : the code is run as it is.
    #[must_use]
    pub fn without_async(&self, javascript: &str) -> Option<String> {
        let at = usize::try_from(self.async_at?).ok()?;
        let word = javascript.get(at..at.checked_add(5)?)?;
        (self.makes_no_promise && word == "async")
            .then(|| format!("{}     {}", &javascript[..at], &javascript[at + 5..]))
    }
}

/// Whether a piece of compiled code is lean : what is known of it, or why it is not, in words (it runs in its
/// sandbox).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Verdict {
    /// It is lean.
    Lean(Lean),
    /// It is not, for this reason.
    Not(String),
}

impl Verdict {
    /// The verdict of what reading the code gave (`am_parse::lean::lean`).
    #[must_use]
    pub fn of(read: Result<Lean, String>) -> Self {
        read.map_or_else(Self::Not, Self::Lean)
    }

    /// What is known of lean code ; `None` for code which is not.
    #[must_use]
    pub fn lean(&self) -> Option<&Lean> {
        match self {
            Self::Lean(lean) => Some(lean),
            Self::Not(_) => None,
        }
    }
}

/// What a seal starts with, on a line of its own after the code.
const SEAL: &str = "\n/*am:lean ";

/// The compiled code with its verdict sealed into it, after its last line : `/*am:lean <rules> <hash> <JSON>*/`. The
/// code itself is not changed : every byte, line and column of it stays where it was.
#[must_use]
pub fn seal(javascript: &str, verdict: &Verdict) -> String {
    // The JSON of a verdict holds `*/` in a text only (a name, a reason) : written `*\/` there, which JSON reads as
    // the same text, it does not end the comment.
    let json = serde_json::to_string(verdict).unwrap_or_default().replace("*/", "*\\/");
    format!("{javascript}{SEAL}{RULES} {:016x} {json}*/", hash_of(javascript))
}

/// What the seal of compiled code says ([`seal`]) : `None` for code which has none, a seal of other rules, and a seal
/// of code which changed after it was sealed.
#[must_use]
pub fn unseal(code: &str) -> Option<Verdict> {
    let sealed = code.strip_suffix("*/")?;
    // A seal is one line : the JSON in it has no line break.
    let at = sealed.rfind(SEAL)?;
    let (rules, rest) = sealed[at + SEAL.len()..].split_once(' ')?;
    let (hash, json) = rest.split_once(' ')?;
    if rules != RULES.to_string() || hash != format!("{:016x}", hash_of(&code[..at])) {
        return None;
    }
    serde_json::from_str(json).ok()
}

/// The hash a seal holds of the code it was found of (FNV-1a, 64 bits) : it tells code which changed after it was
/// sealed. (Not a secret : whoever writes code of an account may write its seal too. What runs lean code is the
/// engine of `am_jslib::lean`, which gives a run up at the first thing which is not sure.)
fn hash_of(code: &str) -> u64 {
    code.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODE: &str = "\"use strict\";\nasync function main(g) {\n    g.req.body.a = 1;\n}\nmodule.exports = main;\n";

    fn lean() -> Lean {
        Lean {
            top: vec!["main".to_owned()],
            makes_no_promise: true,
            async_at: Some(14),
            writes: Some(vec!["body".to_owned()]),
            ..Lean::default()
        }
    }

    #[test]
    fn a_seal_is_read_back_and_leaves_the_code_where_it_was() {
        for verdict in [Verdict::Lean(lean()), Verdict::Not("the code reads `Date`".to_owned())] {
            let sealed = seal(CODE, &verdict);
            assert!(sealed.starts_with(CODE), "the code is as it was, the seal after it");
            assert_eq!(unseal(&sealed), Some(verdict));
        }
        // The word of the function stands where it was found, in the sealed code as in the code.
        let sealed = seal(CODE, &Verdict::Lean(lean()));
        assert_eq!(lean().without_async(&sealed).map(|code| code[..CODE.len()].to_owned()), lean().without_async(CODE));
        assert_eq!(&sealed[14..19], "async");
    }

    #[test]
    fn a_seal_of_other_rules_or_of_code_which_changed_is_no_seal() {
        let sealed = seal(CODE, &Verdict::Lean(lean()));
        assert_eq!(unseal(CODE), None, "code without a seal");
        assert_eq!(unseal(&sealed.replacen("a = 1", "a = 2", 1)), None, "code which changed after it was sealed");
        let other_rules = sealed.replacen(&format!("/*am:lean {RULES} "), &format!("/*am:lean {} ", RULES + 1), 1);
        assert_eq!(unseal(&other_rules), None, "a seal of other rules");
        assert_eq!(unseal(&format!("{sealed}\n")), None, "a seal which is not the end of the code");
        assert_eq!(unseal(&sealed[..sealed.len() - 3]), None, "a seal cut short");
    }

    #[test]
    fn what_a_seal_holds_never_ends_its_comment() {
        let verdict = Verdict::Lean(Lean { top: vec!["a*/b".to_owned(), "*/".to_owned()], ..lean() });
        let sealed = seal(CODE, &verdict);
        assert_eq!(sealed.matches("*/").count(), 1, "{sealed}");
        assert_eq!(unseal(&sealed), Some(verdict));
        let not = Verdict::Not("g.sys['*/'] does more than read\nand more".to_owned());
        let sealed = seal(CODE, &not);
        assert_eq!(sealed.matches("*/").count(), 1, "{sealed}");
        assert!(!sealed[CODE.len() + 1..].contains('\n'), "a seal is one line : {sealed}");
        assert_eq!(unseal(&sealed), Some(not));
    }

    #[test]
    fn a_verdict_is_json_a_person_can_read() {
        assert_eq!(
            serde_json::to_string(&Verdict::Lean(lean())).expect("JSON"),
            r#"{"lean":{"top":["main"],"asks":false,"handsBack":false,"makesNoPromise":true,"asyncAt":14,"writes":["body"]}}"#
        );
        assert_eq!(serde_json::to_string(&Verdict::Not("no".to_owned())).expect("JSON"), r#"{"not":"no"}"#);
    }
}
