//! Where a code knows who calls it without a token of API Maker. A caller proves who they are by a secret : the key a row is
//! found by, the code of a mail which is compared with the one of a row, a password, a signature. That counts from there on.
//! Before it, and in the branch for a wrong one, they have proven nothing.

use std::ops::Range;

use super::caller_check::{Checked, IN_CONSTANT_TIME};
use super::guards::CONDITIONS;
use super::*;

/// How many functions of the code a proof is looked for in.
const MOST_FUNCTIONS: usize = 4;
/// What a text is asked, for a missing or an empty one.
const ASKS_WHETHER_EMPTY: [&str; 12] = [
    "count",
    "empty",
    "isblank",
    "isempty",
    "isnotblank",
    "isnotempty",
    "isnullorblank",
    "isnullorempty",
    "len",
    "length",
    "size",
    "trim",
];
/// The words of a condition which ask whether a value is a text.
const ASKS_FOR_A_TEXT: [&str; 14] = [
    "typeof",
    "instanceof",
    "isinstance",
    "isstring",
    "test",
    "match",
    "matches",
    "fullmatch",
    "pregmatch",
    "ismatch",
    "matchstring",
    "isuuid",
    "ishexadecimal",
    "isalphanumeric",
];
/// How the name of a column ends which holds a code or a key only its owner was given.
const CODES: [&str; 20] = [
    "otp",
    "passcode",
    "licensekey",
    "licencekey",
    "activationkey",
    "serialkey",
    "resetcode",
    "invitecode",
    "invitationcode",
    "verificationcode",
    "verifycode",
    "confirmationcode",
    "approvalcode",
    "activationcode",
    "logincode",
    "signincode",
    "accesscode",
    "securitycode",
    "authcode",
    "onetimecode",
];
/// How the name of a column says that it holds a value which was worked out from another one.
const HASHES: [&str; 6] = ["hash", "hashed", "digest", "sha256", "sha512", "hmac"];

/// What a read finds its rows by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum FoundBy {
    /// A secret the caller sent : who has it is the owner of the row. The column.
    ASecret(String),
    /// A column of secrets, with what the caller sent as it came : a missing one finds a row which has none, and one of the
    /// body can be `{"$ne": null}`. The column.
    WhatCameAsIs(String),
    /// Anything else.
    SomethingElse,
}

/// A row which is the caller's own : they sent a secret of it, or the code compared it with the person.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Own {
    /// The names of the row itself, and of the rows it was taken from.
    pub holders: Vec<String>,
    /// The names which hold the row, or something of it. None, when a method says only that there is one.
    pub names: Vec<String>,
    /// The ones of them which are the row, or came out of it as a whole : any key of them is one of its columns.
    pub wholes: Vec<String>,
    /// The parts of the request the code puts something of it into.
    pub scoped: Vec<Vec<String>>,
    /// The names which hold nothing but the row or a part of it, for one which was found by something else than its secret.
    pub compared: Vec<String>,
    /// The parts of the request which are its id : what was found by them is this row.
    pub ids: Vec<Vec<String>>,
    /// Where that is proven.
    pub behind: Vec<Range<usize>>,
    /// Whether the caller of the method proved it, and handed the row over.
    pub is_given: bool,
    /// Whether it is a row of the person of the token : read by a filter with the person, or compared with them.
    pub is_of_the_person: bool,
}

impl Scanning<'_> {
    /// What a read finds its rows by : `find: { apiToken: hash(token) }`.
    pub(super) fn found_by_a_secret(&self, call: &Call, range: &Range<usize>) -> FoundBy {
        let Some(find) = self.value_of_key(range, "find") else { return FoundBy::SomethingElse };
        // (One whose schema is not known has the names of its columns alone.)
        let no_schema = Table::default();
        let table = self.names_table(call, &self.context.tables, |table| &table.table).unwrap_or(&no_schema);
        let find = self.source.skip_casts(&find);
        let mut found = FoundBy::SomethingElse;
        for (column, is_a_text) in self.secrets_in(&find, Some(table), call.tokens.start) {
            if is_a_text {
                return FoundBy::ASecret(column);
            }
            found = FoundBy::WhatCameAsIs(column);
        }
        found
    }

    /// The columns of a filter which hold secrets and are compared with what the caller sent, each with whether that can be
    /// nothing but a text : of an object, of one the code made or was handed under a name, of one which is put into it.
    fn secrets_in(&self, find: &Range<usize>, table: Option<&Table>, at: usize) -> Vec<(String, bool)> {
        let of_entries = |entries: &[Entry]| {
            entries
                .iter()
                .filter_map(|entry| {
                    let column = entry.key.clone()?;
                    let is_one = self.is_a_credential(table, &column, Some(&entry.value)) && self.tainted(&entry.value);
                    is_one.then(|| (column, self.is_a_text_of_the_caller(&entry.value, at)))
                })
                .collect::<Vec<_>>()
        };
        if let Some(entries) = self.source.entries(find) {
            let mut found = of_entries(&entries);
            for spread in entries.iter().filter(|entry| entry.key.is_none()) {
                found.extend(self.secrets_in(&self.source.skip_casts(&spread.value), table, at));
            }
            return found;
        }
        let Some(name) = self.source.at(find.start).filter(|name| name.kind == Kind::Ident && find.len() == 1) else {
            return Vec::new();
        };
        let name = norm(&name.text);
        let root = self.root();
        let handed = self.source.given.iter().filter_map(|(at, path)| {
            let [of, column] = at.as_slice() else { return None };
            let is_input = path.len() > 2 && path[0] == root && path[1] == "req" && {
                OF_INPUT.contains(&path[2].as_str()) || REQUEST_INPUTS.contains(&path[2].as_str())
            };
            (*of == name && is_input && self.is_a_credential(table, column, None))
                .then(|| (column.clone(), OF_INPUT.contains(&path[2].as_str())))
        });
        let made = self
            .assignments
            .iter()
            .filter(|assignment| self.gives_all_to(assignment, &name))
            .filter_map(|assignment| self.source.entries(&assignment.value))
            .flat_map(|entries| of_entries(&entries));
        handed.chain(made).collect()
    }

    /// Whether a read finds one row by a secret of it : whoever asks knows it, or the code made it up and asks whether it is
    /// free (`find: { licenseKey: drawn }`).
    pub(super) fn is_found_by_its_secret(&self, call: &Call, range: &Range<usize>) -> bool {
        if matches!(self.found_by_a_secret(call, range), FoundBy::ASecret(_)) {
            return true;
        }
        let Some(find) = self.value_of_key(range, "find") else { return false };
        let find = self.source.skip_casts(&find);
        let is_one = |entry: &Entry| {
            let column = entry.key.as_deref();
            column.is_some_and(|column| self.is_a_credential(None, column, Some(&entry.value)))
                && !self.tainted(&entry.value)
                && self.is_something(&entry.value)
        };
        self.source.entries(&find).is_some_and(|entries| entries.iter().any(is_one))
    }

    /// Whether a value of a filter is one value : no object of operators (`{ $ne: null }`), and not nothing.
    pub(super) fn is_something(&self, value: &Range<usize>) -> bool {
        let value = self.source.skip_casts(value);
        let is_nothing = value.len() == 1 && NOTHING.contains(&self.source.tokens[value.start].text.as_str());
        !value.is_empty() && !is_nothing && self.source.entries(&value).is_none()
    }

    /// Says at the findings about whose a row is where the code would know it, if the secret could be nothing but a text.
    pub(super) fn say_what_is_nearly_proven(&mut self) {
        let here = self.nearly.as_ref().map(|(line, column)| (format!("Line {line}"), column.clone()));
        let below = || self.ran.iter().find_map(|ran| ran.followed.gives.nearly.clone());
        let Some((place, column)) = here.or_else(below) else { return };
        for issue in &mut self.issues {
            if ["CODE_ID_FROM_REQUEST", "CODE_OWNER_FROM_REQUEST"].contains(&issue.rule) {
                issue.evidence.push((
                    "Nearly proven".to_owned(),
                    format!(
                        "{place} finds a row by \"{column}\" with what the caller sent as it came. A call which leaves it out finds a row which has none, and a value of the body can be {{\"$ne\": null}}. Take it as a text and refuse an empty one first : who sends the right one is known then."
                    ),
                ));
            }
        }
    }

    /// Whether a column holds what only the owner of a row knows : by the schema of its table, or by its name (`apiToken`,
    /// `mailKeyHash`, `licenseKey`, `resetCode`). A hash of an e-mail address or of a file is none, and one which is called
    /// nothing but `hash` is one when it is compared with a value which is called a secret.
    pub(super) fn is_a_credential(&self, table: Option<&Table>, column: &str, value: Option<&Range<usize>>) -> bool {
        let column = norm(column);
        let says_so = |table: &Table| table.credentials.iter().any(|known| norm(known) == column);
        if table.map_or_else(|| self.context.tables.iter().any(says_so), says_so) {
            return true;
        }
        let is_a_code = |name: &str| ends_as_a_secret(name) || CODES.iter().any(|end| name.ends_with(end));
        match HASHES.iter().find_map(|end| column.strip_suffix(end)) {
            Some("") => value.is_some_and(|value| self.speaks_of_a_secret(value)),
            Some(of) => is_a_code(of) || (of.ends_with("key") && !of.ends_with("publickey")),
            None => is_a_code(&column) && !NOT_A_SECRET.iter().any(|word| column.ends_with(word)),
        }
    }

    /// Whether a value says that it is worked out from a secret : `sha256(token)`, `hash(g.req.headers['x-api-key'])`.
    fn speaks_of_a_secret(&self, value: &Range<usize>) -> bool {
        self.source.tokens[value.clone()].iter().any(|token| {
            let name = match token.kind {
                Kind::Ident => norm(plain(&token.text)),
                Kind::Str if token.is_literal() => norm(&token.value.replace('-', "")),
                _ => return false,
            };
            ends_as_a_secret(&name) || CODES.iter().any(|end| name.ends_with(end))
        })
    }

    /// Whether what stands at a value of the request can be nothing but a text the caller sent : it is worked out from one,
    /// or the code refuses a missing one before it comes to `at`, and one of the body which is no text.
    pub(super) fn is_a_text_of_the_caller(&self, value: &Range<usize>, at: usize) -> bool {
        if !self.is_request_value(value) {
            return true;
        }
        let tokens = &self.source.tokens;
        let has = |range: &Range<usize>, words: &[&str]| {
            range.clone().any(|at| tokens[at].kind == Kind::Ident && words.contains(&norm(&tokens[at].text).as_str()))
        };
        let value = self.source.skip_casts(value);
        let Some(chain) = self.source.chain_at(value.start) else { return false };
        if chain.path.len() == 1 && self.seen.checked_names.contains(&chain.path[0])
            || self.seen.checked_names.contains(&norm(&tokens[chain.tokens.start].text)) && chain.tokens.len() == 1
        {
            return true;
        }
        let can_be_an_object = chain.path.get(2).is_some_and(|part| part == "body");
        self.part.within.clone().filter(|asks| *asks < at).any(|asks| {
            if !CONDITIONS.iter().any(|word| tokens[asks].is_name(word)) {
                return false;
            }
            let Some(condition) = self.source.condition_after(asks) else { return false };
            // `if (!key)`, and `if (key.isEmpty())` : a call without arguments is one more part of the path.
            let is_it = |asked: &[String]| match asked.strip_prefix(chain.path.as_slice()) {
                Some([]) => true,
                Some([last]) => ASKS_WHETHER_EMPTY.contains(&last.as_str()),
                _ => false,
            };
            let is_about = self.source.chains_in(&condition).iter().any(|asked| is_it(&asked.path));
            let (branch, _) = self.branches_of(asks, &condition);
            is_about
                && (!can_be_an_object || has(&condition, &ASKS_FOR_A_TEXT))
                && (self.leaves(&branch) || branch.contains(&at))
        })
    }

    /// The columns a `SELECT` given to `executeQuery` compares with values which are given beside it : `token_hash` of
    /// `SELECT * FROM users WHERE token_hash = $1`. `None` for a call which reads nothing.
    pub(super) fn columns_a_select_compares(&self, call: &Call) -> Option<Vec<String>> {
        let text = self.texts_in(&call.all_args()).into_iter().find(|text| looks_like_sql(text))?;
        let lower = text.to_lowercase();
        if !lower.trim_start().starts_with("select") {
            return None;
        }
        let Some(from) = lower.find(" where ") else { return Some(Vec::new()) };
        let conditions = &lower[from + " where ".len()..];
        let columns = conditions.match_indices('=').filter_map(|(at, _)| {
            let (before, after) = (&conditions[..at], conditions[at + 1..].trim_start());
            let mut letters = after.chars();
            let is_given = match letters.next()? {
                '?' => true,
                '$' | ':' | '@' => letters.next().is_some_and(char::is_alphanumeric),
                '%' => letters.next() == Some('s'),
                _ => false,
            };
            let column = before.trim_end().rsplit(|letter: char| !(letter.is_alphanumeric() || letter == '_'));
            let column = column.into_iter().find(|part| !part.is_empty());
            let is_equal = !before.ends_with(['<', '>', '!']);
            column.filter(|_| is_given && is_equal).map(str::to_owned)
        });
        Some(columns.collect())
    }

    /// A column for who reads the report, as the schema (`known`) or the code writes it : columns are compared in small letters
    /// without `_` ([`norm`]).
    pub(super) fn as_written(&self, column: &str, known: &[String]) -> String {
        let wanted = norm(column);
        if let Some(known) = known.iter().find(|known| norm(known) == wanted) {
            return known.clone();
        }
        let said = |token: &Token| if token.is_literal() { token.value.clone() } else { token.text.clone() };
        let is_it = |said: &String| norm(said) == wanted && !said.is_empty();
        self.source.tokens.iter().map(said).find(is_it).unwrap_or_else(|| column.to_owned())
    }

    /// The rows a secret of which the code compares with what the caller sent : `if (user.resetCode !== code) return …`.
    pub(super) fn rows_compared(&self) -> Vec<Own> {
        let tokens = &self.source.tokens;
        let mut found: Vec<Own> = Vec::new();
        for at in self.what_may_run().into_iter().flatten() {
            let says_no = ["!=", "!=="].iter().any(|sign| tokens[at].is(sign));
            if !says_no && !["==", "==="].iter().any(|sign| tokens[at].is(sign)) {
                continue;
            }
            let before = self.source.significant_before(at).and_then(|last| {
                let start = self.source.statement_start(at);
                self.source.chains_in(&(start..at)).into_iter().rfind(|chain| chain.tokens.end == last + 1)
            });
            // `(string)user["resetCode"] != (string)g.Req.Body["code"]` of C#.
            let value = self.source.significant(at + 1)..self.source.statement_end(at);
            let after = self.source.chain_at(self.source.skip_casts(&value).start);
            let (Some(left), Some(right)) = (before, after) else { continue };
            for (secret, given) in [(&left, &right), (&right, &left)] {
                let is_secret = secret.tail == Tail::Path
                    && secret.written.len() == 2
                    && secret.written.last().is_some_and(|last| self.is_a_credential(None, last, Some(&given.tokens)));
                let holder = norm(&tokens[secret.tokens.start].text);
                let is_of_the_caller = self.tainted(&given.tokens) && norm(&tokens[given.tokens.start].text) != holder;
                if !is_secret || holder == self.root() || !is_of_the_caller {
                    continue;
                }
                let (behind, _) = self.where_it_says_yes(&(left.tokens.start..right.tokens.end), says_no);
                if !behind.is_empty() {
                    let compared = self.names_of_nothing_but(&holder);
                    let holders = vec![holder.clone()];
                    found.push(Own { holders, names: vec![holder], compared, behind, ..Own::default() });
                }
            }
        }
        for (call, holder) in self.rows_compared_by_a_call() {
            let mut names = vec![holder.clone()];
            // `const invite = invites.find((one) => timingSafeEqual(one.kept, given));`
            for assignment in self.assignments.iter().filter(|assignment| assignment.value.contains(&call.start)) {
                if self.source.names_any(&assignment.value, &self.rows) {
                    names.extend(self.source.names_given(assignment));
                }
            }
            let compared = self.names_of_nothing_but(&holder);
            let behind = self.behind_a_yes_of(&call);
            found.push(Own { holders: names.clone(), names, compared, behind, ..Own::default() });
        }
        found
    }

    /// The calls which compare a secret of a row with what the caller sent, each with the name of the row :
    /// `timingSafeEqual(Buffer.from(user.codeHash), hash(code))`, `user.get("resetCode").equals(code)`.
    fn rows_compared_by_a_call(&self) -> Vec<(Range<usize>, String)> {
        const EQUALS: [&str; 3] = ["equals", "equalsignorecase", "isequal"];
        if self.rows.is_empty() {
            return Vec::new();
        }
        let by_code = self.calls.iter().filter_map(|call| {
            let is_for_secrets = IN_CONSTANT_TIME.contains(&call.method.as_str());
            (is_for_secrets || EQUALS.contains(&call.method.as_str())).then(|| (call.tokens.clone(), is_for_secrets))
        });
        let by_a_method =
            self.ran.iter().filter(|ran| ran.followed.gives.checks_the_sender).map(|ran| (ran.tokens.clone(), false));
        by_code
            .chain(by_a_method)
            .filter_map(|(call, is_any_column)| {
                let holder = self.source.chains_in(&call).iter().find_map(|chain| {
                    let holder = norm(&self.source.tokens[chain.tokens.start].text);
                    let column = chain.written.get(1).filter(|_| self.rows.contains(&holder))?;
                    (is_any_column || self.is_a_credential(None, column, Some(&call))).then_some(holder)
                })?;
                let is_of_the_caller =
                    self.tainted(&call) && !self.holds_only(&call, std::slice::from_ref(&holder), &[]);
                is_of_the_caller.then_some((call, holder))
            })
            .collect()
    }

    /// The names which hold a row or a part of it, and nothing else of the request : `const id = String(user._id);`.
    pub(super) fn names_of_nothing_but(&self, holder: &str) -> Vec<String> {
        let mut names = vec![holder.to_owned()];
        // (`rows.push(row)` : a list with others in it as well is not theirs.)
        let has_more = |names: &[String], assignment: &Assignment| {
            assignment.is_put_into
                && self.assignments.iter().any(|other| {
                    other.is_put_into && other.name == assignment.name && !self.holds_only(&other.value, names, &[])
                })
        };
        for _ in 0..3 {
            for assignment in &self.assignments {
                let given = self.source.names_given(assignment);
                if given.iter().any(|name| !names.contains(name))
                    && self.holds_only(&assignment.value, &names, &[])
                    && !has_more(&names, assignment)
                {
                    names.extend(given.into_iter().filter(|name| !names.contains(name)).collect::<Vec<_>>());
                }
            }
        }
        names
    }

    /// Where the code knows who sends the request, whatever row it speaks of : a password an auth provider takes, or a sender
    /// it checked ([`Self::where_the_sender_is_checked`]).
    pub(super) fn where_the_sender_is_known(&self) -> Vec<Range<usize>> {
        let signs_in =
            |call: &&Call| call.method == "gettoken" && call.on(&["sys", "system"]) && self.tainted(&call.all_args());
        let mut tests: Vec<Range<usize>> = self.calls.iter().filter(signs_in).map(|call| call.tokens.clone()).collect();
        let by_a_method = |ran: &&Ran| ran.followed.gives.signs_in || ran.followed.gives.checks_own;
        tests.extend(self.ran.iter().filter(by_a_method).map(|ran| ran.tokens.clone()));
        self.once_they_say_yes(tests)
    }

    /// Where the sender signed what they send, or sent a secret of the account which is compared in a time that tells nothing :
    /// a partner, who speaks for all of their customers.
    pub(super) fn where_the_sender_is_checked(&self) -> Vec<Range<usize>> {
        let by_a_method = |ran: &&Ran| ran.followed.gives.checks_the_sender;
        let mut tests: Vec<Range<usize>> = self.ran.iter().filter(by_a_method).map(|ran| ran.tokens.clone()).collect();
        if self.unit.role == Role::CustomApi {
            let secrets = self.names_like_secrets();
            let holds = |checked: Option<&Checked>| checked.is_some_and(|checked| checked.constant_time);
            let compares = |call: &&Call| holds(self.checks_by(call, &secrets).as_ref());
            tests.extend(self.calls.iter().filter(compares).map(|call| call.tokens.clone()));
        }
        // The secret of one row says whose that row is, and nothing about the others.
        let of_a_row = self.rows_compared_by_a_call();
        tests.retain(|test| !of_a_row.iter().any(|(call, _)| call == test));
        self.once_they_say_yes(tests)
    }

    fn once_they_say_yes(&self, tests: Vec<Range<usize>>) -> Vec<Range<usize>> {
        self.with_the_calls_of_their_functions(tests).iter().flat_map(|test| self.behind_a_yes_of(test)).collect()
    }

    /// Calls, and the ones of the functions of the code they are made in : `const signedIn = await signIn(g);`.
    pub(super) fn with_the_calls_of_their_functions(&self, mut calls: Vec<Range<usize>>) -> Vec<Range<usize>> {
        let mut next = 0;
        for _ in 0..MOST_FUNCTIONS {
            let last = calls.len();
            for at in next..last {
                let Some((name, body)) = self.function_around(calls[at].start) else { continue };
                let of_it = self.calls.iter().filter(|call| self.is_a_call_of(call, &name, &body));
                let more: Vec<_> = of_it.map(|call| call.tokens.clone()).filter(|call| !calls.contains(call)).collect();
                calls.extend(more);
            }
            next = last;
        }
        calls
    }

    /// Where the code runs once a call which checks has said yes. One whose answer nobody asks for throws for a wrong value.
    pub(super) fn behind_a_yes_of(&self, test: &Range<usize>) -> Vec<Range<usize>> {
        let (mut found, is_asked) = self.where_it_says_yes(test, false);
        // What it is given to run is run by the one which checks : `signIn(g, name, password, () => improve(…))`.
        found.push(test.clone());
        if !is_asked {
            found.extend(self.rest_after_a_call(test));
        }
        found
    }

    /// Whether what stands at `at` runs only behind one of the places : there, or in a function of the code which is called
    /// there and nowhere else.
    pub(super) fn runs_behind(&self, at: usize, places: &[Range<usize>]) -> bool {
        self.runs_behind_in(at, places, 0)
    }

    fn runs_behind_in(&self, at: usize, places: &[Range<usize>], level: usize) -> bool {
        if places.iter().any(|place| place.contains(&at)) {
            return true;
        }
        if places.is_empty() || level == MOST_FUNCTIONS {
            return false;
        }
        let Some((name, body)) = self.function_around(at) else { return false };
        let mut calls = self.calls.iter().filter(|call| self.is_a_call_of(call, &name, &body)).peekable();
        calls.peek().is_some() && calls.all(|call| self.runs_behind_in(call.tokens.start, places, level + 1))
    }

    fn is_a_call_of(&self, call: &Call, name: &str, body: &Range<usize>) -> bool {
        call.path.is_empty() && call.method == name && !body.contains(&call.tokens.start)
    }

    /// The function of the code what stands at `at` is in, by its name : declared, or given to a name.
    pub(super) fn function_around(&self, at: usize) -> Option<(String, Range<usize>)> {
        if let Some(known) = self.known_looks.borrow().around.get(&at) {
            return known.clone();
        }
        let given =
            self.assignments.iter().filter(|assignment| assignment.value.contains(&at)).filter_map(|assignment| {
                let names = self.source.names_given(assignment);
                let [name] = names.as_slice() else { return None };
                self.source.functions.contains_key(name).then(|| (name.clone(), assignment.value.clone()))
            });
        let declared = self.source.function_bodies().iter().filter(|(_, body)| body.contains(&at)).cloned();
        let found = declared.chain(given).min_by_key(|(_, body)| body.len());
        self.known_looks.borrow_mut().around.insert(at, found.clone());
        found
    }

    /// Where the code runs once a test has said yes, and whether anything asks for its answer. `says_no` : it is true for a
    /// wrong value (`code !== user.code`).
    fn where_it_says_yes(&self, test: &Range<usize>, says_no: bool) -> (Vec<Range<usize>>, bool) {
        let says = |part: &Range<usize>| part.contains(&test.start).then_some(!says_no);
        (self.where_let_on(&says), self.is_asked_for(test))
    }

    /// Where the function what stands at `at` is in ends.
    pub(super) fn end_of_function(&self, at: usize) -> usize {
        self.function_around(at).map_or(self.part.within.end, |(_, body)| body.end)
    }
}
