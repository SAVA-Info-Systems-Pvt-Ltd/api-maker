//! How a custom API which asks for no token knows who calls it : it compares something of the request with a secret of the
//! account, in a time which tells nothing, before it uses the database. Read in the order the code runs in, through its own
//! functions and the methods of utility classes it calls.

use std::ops::Range;

use super::super::methods::Method;
use super::*;

/// How many functions of the code a way goes through.
const MOST_FUNCTIONS: usize = 6;

/// Comparisons which take as long for a wrong value as for a right one.
const IN_CONSTANT_TIME: [&str; 4] = ["timingsafeequal", "constanttimecompare", "constanttimeequals", "safecompare"];
/// Calls of the packages of payment providers and marketplaces which check a signature, and throw for a wrong one.
const OF_PACKAGES: [&str; 11] = [
    "constructevent",
    "constructeventasync",
    "validatewebhooksignature",
    "verifywebhooksignature",
    "validatepaymentverification",
    "verifyheader",
    "validatesignature",
    "validaterequest",
    "unwrapwebhook",
    "constructwebhookevent",
    "verifyasync",
];
/// Calls which compare two values letter by letter.
const LETTER_BY_LETTER: [&str; 3] = ["equals", "isequal", "localecompare"];
/// Calls which make a signature of a payload.
const MAKES_A_SIGNATURE: [&str; 5] = ["createhmac", "hmac", "hmacsha256", "hmacsha512", "hmacsha1"];

/// The check of a caller, as the code makes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    /// The methods on the way to it, each with the line in it the way goes on at.
    pub way: Vec<(String, usize)>,
    /// The line of the comparison, or of the call which leads to it.
    pub line: usize,
    /// Whether the comparison takes as long for a wrong value as for a right one.
    pub constant_time: bool,
    /// Whether it checks a signature : a key which is compared as it is, else.
    pub is_signature: bool,
}

/// What a code does of the two things a public API is asked about, in the order it runs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CallerCheck {
    /// The first check of who calls it.
    pub checked: Option<Checked>,
    /// The line of the first use of the database before that check, or at all when there is no check.
    pub database_first: Option<usize>,
}

impl CallerCheck {
    /// Whether the check holds : made before the first use of the database, in a time which tells nothing.
    #[must_use]
    pub fn holds(&self) -> bool {
        self.database_first.is_none() && self.checked.as_ref().is_some_and(|checked| checked.constant_time)
    }
}

/// Something the code does.
enum Step {
    Checks(Checked),
    UsesDatabase(usize),
    /// It runs other code, which does these things.
    Runs(CallerCheck, usize),
}

impl Scanning<'_> {
    /// How the code checks who calls it, read from where it starts.
    pub(super) fn caller_check(&self) -> CallerCheck {
        let functions = self.source.methods();
        let secrets = self.names_like_secrets();
        let main =
            functions.iter().find(|function| function.name.eq_ignore_ascii_case("main") && self.part.class.is_none());
        let body = main.map_or_else(|| self.part.within.clone(), |main| main.body.clone());
        self.order_in(&body, &functions, &secrets, 0)
    }

    fn order_in(&self, body: &Range<usize>, functions: &[Method], secrets: &[String], depth: usize) -> CallerCheck {
        let mut steps: Vec<(usize, Step)> = Vec::new();
        for call in self.calls.iter().filter(|call| body.contains(&call.tokens.start)) {
            let (at, line) = (call.tokens.start, self.source.line_of(call.tokens.start));
            if call.path.iter().any(|part| part == "db") && call.path.iter().any(|part| part == "sys")
                || (call.method == "executequery" && call.on(&["sys", "system"]))
            {
                steps.push((at, Step::UsesDatabase(line)));
            } else if let Some(checked) = self.checks_by(call, secrets) {
                steps.push((at, Step::Checks(checked)));
            } else if depth < MOST_FUNCTIONS
                && call.path.len() <= 1
                && let Some(function) = functions.iter().find(|function| {
                    norm(&function.name) == call.method
                        && function
                            .holder
                            .as_ref()
                            .is_none_or(|holder| call.path.is_empty() || norm(holder) == call.path[0])
                        && !function.body.contains(&at)
                })
            {
                steps.push((at, Step::Runs(self.order_in(&function.body, functions, secrets, depth + 1), line)));
            }
        }
        for at in body.clone() {
            if let Some(checked) = self.compares_at(at, secrets) {
                steps.push((at, Step::Checks(checked)));
            }
        }
        for ran in self.ran.iter().filter(|ran| body.contains(&ran.tokens.start)) {
            let line = self.source.line_of(ran.tokens.start);
            steps.push((ran.tokens.start, Step::Runs(ran.followed.gives.caller_check.clone(), line)));
        }
        steps.sort_by_key(|(at, _)| *at);
        let mut order = CallerCheck::default();
        let mut used = None;
        for (_, step) in steps {
            let (checked, database) = match step {
                Step::Checks(checked) => (Some(checked), None),
                Step::UsesDatabase(line) => (None, Some(line)),
                // What is done inside is done at the line of the call.
                Step::Runs(inside, line) => {
                    let checked = inside.checked.map(|mut checked| {
                        checked.line = line;
                        checked
                    });
                    (checked, inside.database_first.map(|_| line))
                }
            };
            used = used.or(database);
            // `a.length !== b.length || !timingSafeEqual(a, b)` : the one which tells nothing is the check.
            if let Some(checked) = checked {
                let is_better =
                    order.checked.as_ref().is_none_or(|known| !known.constant_time && checked.constant_time);
                if is_better {
                    order.checked = Some(checked);
                    order.database_first = used;
                }
            }
            // Once the caller is known, the database is there for it.
            if order.checked.as_ref().is_some_and(|checked| checked.constant_time) {
                return order;
            }
        }
        if order.checked.is_none() {
            order.database_first = used;
        }
        order
    }

    /// The names which hold a secret of the account, or what is worked out from one (the signature the code expects).
    fn names_like_secrets(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for _ in 0..4 {
            let before = names.len();
            for assignment in &self.assignments {
                let given = self.source.names_given(assignment);
                if given.iter().any(|name| !names.contains(name)) && self.is_like_a_secret(&assignment.value, &names) {
                    names.extend(given.into_iter().filter(|name| !names.contains(name)).collect::<Vec<_>>());
                }
            }
            for call in self.calls.iter().filter(|call| call.path.is_empty()) {
                let Some(parameters) = self.source.functions.get(&call.method) else { continue };
                for (argument, parameter) in call.args.iter().zip(parameters) {
                    if !names.contains(parameter) && self.is_like_a_secret(argument, &names) {
                        names.push(parameter.clone());
                    }
                }
            }
            if names.len() == before {
                break;
            }
        }
        names
    }

    /// Whether a value is a secret of the account, or worked out from one. A name which says that it holds one counts :
    /// the parameter of a method, a constant of the code (which the rule of secrets in the code tells).
    fn is_like_a_secret(&self, range: &Range<usize>, names: &[String]) -> bool {
        let says_so = |name: &str| ends_as_a_secret(name) && !REQUEST_INPUTS.contains(&name);
        self.source.names_any(range, names)
            || self.source.chains_in(range).iter().any(|chain| {
                gives_a_secret(chain)
                    || matches!(&chain.tail, Tail::Call { method, .. } if MAKES_A_SIGNATURE.contains(&method.as_str()))
                    || chain.path.iter().any(|part| MAKES_A_SIGNATURE.contains(&part.as_str()))
                    || (chain.path.first().is_some_and(|first| first != self.root())
                        && !self.tainted.contains(&chain.path[0])
                        && chain.written.last().is_some_and(|last| says_so(last)))
            })
            || self.ran.iter().any(|ran| range.contains(&ran.tokens.start) && ran.followed.gives.secret)
    }

    /// The check a call makes.
    fn checks_by(&self, call: &Call, secrets: &[String]) -> Option<Checked> {
        let method = call.method.as_str();
        let checked = |constant_time: bool, is_signature: bool| {
            Some(Checked { way: Vec::new(), line: self.source.line_of(call.tokens.start), constant_time, is_signature })
        };
        let all = call.tokens.clone();
        if method == "verifysignature" && call.on(&["sys", "system"]) {
            let with_payload = call.args.first().is_some_and(|given| self.value_of_key(given, "payload").is_some());
            // In the languages with builders the payload is a call : `new VerifySignature(…).payload(…)`.
            let with_payload = with_payload
                || self.source.tokens[self.call_with_builders(call)].iter().any(|token| token.is_name("payload"));
            return (self.tainted(&all) && self.is_gone_by(&all)).then(|| checked(true, with_payload)).flatten();
        }
        // `new Webhook(secret).verify(body, headers)` : the call on what this one makes.
        if let Some((after, _)) = self.call_on_made(call)
            && after.method == "verify"
            && self.tainted(&after.all_args())
            && self.is_like_a_secret(&call.all_args(), secrets)
        {
            return checked(true, true);
        }
        if !self.tainted(&all) {
            return None;
        }
        // `stripe.webhooks.constructEvent(body, signature, secret)`.
        if OF_PACKAGES.contains(&method) || (method == "verify" && self.is_like_a_secret(&all, secrets)) {
            return checked(true, true);
        }
        if !self.is_like_a_secret(&all, secrets) {
            return None;
        }
        let of_a_hash = matches!(method, "compare" | "comparesync")
            && call.path.iter().any(|part| part.contains("bcrypt") || part.contains("argon"));
        let signed = self.is_signed(&all);
        if IN_CONSTANT_TIME.contains(&method) || of_a_hash {
            return self.is_gone_by(&all).then(|| checked(true, signed)).flatten();
        }
        (LETTER_BY_LETTER.contains(&method) && self.is_gone_by(&all)).then(|| checked(false, signed)).flatten()
    }

    /// The check an operator makes : `signature === expected`.
    fn compares_at(&self, at: usize, secrets: &[String]) -> Option<Checked> {
        let tokens = &self.source.tokens;
        let sign = &tokens[at];
        if !["==", "===", "!=", "!=="].iter().any(|equal| sign.is(equal)) {
            return None;
        }
        let depth = sign.depth;
        let ends = |token: &Token| {
            token.depth < depth
                || (token.depth == depth
                    && (token.kind == Kind::Newline
                        || ["&&", "||", ",", "?", ":", "=", ";", "{", "}", ":="].iter().any(|end| token.is(end))
                        || ["and", "or", "not", "return", "if", "elif", "unless"]
                            .iter()
                            .any(|word| token.is_name(word))))
        };
        let start = (self.part.within.start..at)
            .rev()
            .find(|before| ends(&tokens[*before]))
            .map_or(self.part.within.start, |end| end + 1);
        let end = (at + 1..tokens.len()).find(|after| ends(&tokens[*after])).unwrap_or(tokens.len());
        let (left, right) = (start..at, at + 1..end);
        // `given.length !== expected.length`
        let is_a_length = |side: &Range<usize>| {
            side.clone()
                .any(|at| ["length", "len", "strlen", "count", "size"].iter().any(|word| tokens[at].is_name(word)))
        };
        if left.is_empty() || right.is_empty() || is_a_length(&left) || is_a_length(&right) {
            return None;
        }
        let compared = |given: &Range<usize>, secret: &Range<usize>| {
            self.tainted(given) && self.is_like_a_secret(secret, secrets) && !self.is_like_a_secret(given, secrets)
        };
        if !(compared(&left, &right) || compared(&right, &left)) || !self.is_gone_by(&(at..at + 1)) {
            return None;
        }
        let is_signature = self.is_signed(&left) || self.is_signed(&right);
        Some(Checked { way: Vec::new(), line: self.source.line_of(at), constant_time: false, is_signature })
    }

    /// Whether a value is a signature worked out of a payload.
    fn is_signed(&self, range: &Range<usize>) -> bool {
        let signs = |range: &Range<usize>| {
            self.calls
                .iter()
                .any(|call| range.contains(&call.tokens.start) && MAKES_A_SIGNATURE.contains(&call.method.as_str()))
                || self
                    .source
                    .chains_in(range)
                    .iter()
                    .any(|chain| chain.path.iter().any(|part| MAKES_A_SIGNATURE.contains(&part.as_str())))
        };
        if signs(range) {
            return true;
        }
        // Two steps back : `const expected = mac.digest('hex')`, `const mac = createHmac(…)`.
        let mut names: Vec<String> = Vec::new();
        for _ in 0..2 {
            for assignment in &self.assignments {
                let given = self.source.names_given(assignment);
                if signs(&assignment.value) || self.source.names_any(&assignment.value, &names) {
                    names.extend(given);
                }
            }
        }
        self.source.names_any(range, &names)
    }

    /// Whether the code goes by what a comparison says : a condition asks for it, it is given back, or it is kept under a
    /// name a condition asks for.
    pub(super) fn is_gone_by(&self, compared: &Range<usize>) -> bool {
        const DECIDES: [&str; 5] = ["if", "while", "return", "assert", "throw"];
        let tokens = &self.source.tokens;
        let holds = |range: &Range<usize>| range.start <= compared.start && compared.start < range.end;
        let is_asked = |names: &[String]| {
            self.part.within.clone().any(|at| {
                DECIDES.iter().any(|word| tokens[at].is_name(word)) && {
                    let range = match tokens[at].text.as_str() {
                        "if" | "while" => self.source.condition_after(at),
                        _ => Some(at + 1..self.source.statement_end(at)),
                    };
                    range.is_some_and(|range| {
                        holds(&range) || (!names.is_empty() && self.source.names_any(&range, names))
                    })
                }
            })
        };
        let given: Vec<String> = self
            .assignments
            .iter()
            .filter(|assignment| holds(&assignment.value))
            .flat_map(|assignment| self.source.names_given(assignment))
            .collect();
        // (The value of a function without a `return` is given back.)
        self.part.is_value || is_asked(&given) || self.returned_values().iter().any(holds)
    }
}
