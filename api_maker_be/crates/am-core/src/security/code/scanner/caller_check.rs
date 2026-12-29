//! How a custom API which asks for no token knows who calls it : it compares something of the request with a secret of the
//! account, in a time which tells nothing, before it uses the database. Read in the order the code runs in, through its own
//! functions and the methods of utility classes it calls.

use std::ops::Range;

use super::*;

/// How many functions of the code a way goes through.
const MOST_FUNCTIONS: usize = 6;

/// Comparisons which take as long for a wrong value as for a right one.
pub(super) const IN_CONSTANT_TIME: [&str; 4] =
    ["timingsafeequal", "constanttimecompare", "constanttimeequals", "safecompare"];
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
    /// The line of the read which gives the secret, when it stands in a table : each shop has one of its own.
    pub from_a_table: Option<usize>,
}

/// A row which is found by a key the caller sends : each of the callers has a key of their own, kept in a table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredKey {
    /// The line of the read, or of the call which leads to it.
    pub line: usize,
    /// The table, when its name is known.
    pub table: Option<String>,
    /// The column of the key.
    pub column: String,
    /// Whether the code refuses when no row has the key.
    pub refuses: bool,
    /// The line of the first write before it : whoever finds the URL makes the code write.
    pub written_first: Option<usize>,
}

/// A table the code uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Touched {
    /// Its name, when it is one of the tables of the account.
    pub table: Option<String>,
    /// The line of the call, or of the one which leads to it.
    pub line: usize,
    /// Whether rows are written or removed.
    pub writes: bool,
    /// Whether something the caller sends says what is written, or where.
    pub by_input: bool,
    /// The columns which are written with a text of the caller (`*` : any), where not only persons with a right come.
    pub columns: Vec<String>,
}

/// What a code does of the two things a public API is asked about, in the order it runs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CallerCheck {
    /// The first check of who calls it.
    pub checked: Option<Checked>,
    /// The line of the first use of the database before that check, or at all when there is no check. A read which only gives
    /// the secret of the check is none.
    pub database_first: Option<usize>,
    /// The row it finds by a key of the caller.
    pub stored_key: Option<StoredKey>,
    /// Every table it uses, before the check and after it.
    pub touched: Vec<Touched>,
}

impl CallerCheck {
    /// Whether the check holds : made before the first use of the database, in a time which tells nothing.
    #[must_use]
    pub fn holds(&self) -> bool {
        self.database_first.is_none() && self.checked.as_ref().is_some_and(|checked| checked.constant_time)
    }

    /// The line of its first use of the database, in its own code or through a utility class.
    #[must_use]
    pub fn uses_the_database_at(&self) -> Option<usize> {
        self.database_first.or_else(|| self.touched.iter().map(|touched| touched.line).min())
    }
}

/// Something the code does.
enum Step {
    Checks(Checked),
    /// A call of the database, and the row it finds by a key of the caller.
    UsesDatabase {
        line: usize,
        writes: bool,
        stored: Option<StoredKey>,
    },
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
        self.order_in(&body, functions, &secrets, 0)
    }

    fn order_in(&self, body: &Range<usize>, functions: &[Method], secrets: &[String], depth: usize) -> CallerCheck {
        let mut steps: Vec<(Range<usize>, Step)> = Vec::new();
        for call in self.calls.iter().filter(|call| body.contains(&call.tokens.start)) {
            let (at, line) = (call.tokens.start, self.source.line_of(call.tokens.start));
            let of_db = call.path.iter().any(|part| part == "db") && call.path.iter().any(|part| part == "sys");
            if of_db || (call.method == "executequery" && call.on(&["sys", "system"])) {
                let writes = if of_db { !READS.contains(&call.method.as_str()) } else { !self.is_a_select(call) };
                let stored = if writes { None } else { self.stored_key_of(call, line) };
                steps.push((call.tokens.clone(), Step::UsesDatabase { line, writes, stored }));
            } else if let Some(checked) = self.checks_by(call, secrets) {
                steps.push((call.tokens.clone(), Step::Checks(checked)));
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
                let inside = self.order_in(&function.body, functions, secrets, depth + 1);
                steps.push((call.tokens.clone(), Step::Runs(inside, line)));
            }
        }
        for at in body.clone() {
            if let Some(checked) = self.compares_at(at, secrets) {
                steps.push((self.source.statement_of(at), Step::Checks(checked)));
            }
        }
        for ran in self.ran.iter().filter(|ran| body.contains(&ran.tokens.start)) {
            let line = self.source.line_of(ran.tokens.start);
            steps.push((ran.tokens.clone(), Step::Runs(ran.followed.gives.caller_check.clone(), line)));
        }
        steps.sort_by_key(|(at, _)| at.start);
        let mut order = CallerCheck { touched: self.touched_in(body, functions, depth), ..CallerCheck::default() };
        // Where it uses the database, whether it writes, and whether it changes something with what the caller sends.
        let mut used: Vec<(Range<usize>, usize, bool, bool)> = Vec::new();
        // Where the code goes on with the row of the key. `None` : everywhere after it, or there is no such row.
        let mut goes_on: Option<Vec<Range<usize>>> = None;
        for (at, step) in steps {
            let mut refuses_inside = false;
            let (checked, database, stored) = match step {
                Step::Checks(checked) => (Some(checked), None, None),
                Step::UsesDatabase { line, writes, stored } => (None, Some((line, writes, writes)), stored),
                // What is done inside is done at the line of the call.
                Step::Runs(inside, line) => {
                    let checked = inside.checked.map(|mut checked| {
                        checked.line = line;
                        checked
                    });
                    let writes = inside.touched.iter().any(|touched| touched.writes);
                    // (Settings which are written with their defaults the first time somebody asks for them are read all the same.)
                    let changes = inside.touched.iter().any(|touched| touched.writes && touched.by_input);
                    refuses_inside = inside.stored_key.as_ref().is_some_and(|key| key.refuses);
                    let stored = inside.stored_key.map(|key| StoredKey {
                        line,
                        refuses: key.refuses || !self.where_there_is_a_row(&at).is_empty(),
                        written_first: key.written_first.map(|_| line),
                        ..key
                    });
                    (checked, inside.database_first.map(|_| (line, writes, changes)), stored)
                }
            };
            if order.stored_key.is_none()
                && let Some(mut key) = stored
            {
                let written = used.iter().find(|(_, _, writes, _)| *writes).map(|(_, line, ..)| *line);
                key.written_first = written.or(key.written_first);
                goes_on = (key.refuses && !refuses_inside).then(|| self.where_there_is_a_row(&at));
                order.stored_key = Some(key);
            } else if database.is_some()
                && goes_on.as_ref().is_some_and(|behind| !behind.iter().any(|range| range.contains(&at.start)))
            {
                // `if (user) log(user); return g.sys.db.…` : without a row it goes on as well.
                order.stored_key.iter_mut().for_each(|key| key.refuses = false);
            }
            used.extend(database.map(|(line, writes, changes)| (at.clone(), line, writes, changes)));
            // Once the caller is known, the database is there for it.
            if order.checked.as_ref().is_some_and(|checked| checked.constant_time) {
                continue;
            }
            // `a.length !== b.length || !timingSafeEqual(a, b)` : the one which tells nothing is the check.
            if let Some(mut checked) = checked {
                let is_better =
                    order.checked.as_ref().is_none_or(|known| !known.constant_time && checked.constant_time);
                if is_better {
                    // The secret can stand in a table : each shop has one of its own.
                    let (of_the_secret, others): (Vec<_>, Vec<_>) = used
                        .iter()
                        .partition(|(read, .., changes)| !changes && *read != at && self.gives_something_of(read, &at));
                    order.database_first = others.first().map(|(_, line, ..)| *line);
                    checked.from_a_table = checked.from_a_table.or(of_the_secret.first().map(|(_, line, ..)| *line));
                    order.checked = Some(checked);
                }
            }
        }
        if order.checked.is_none() {
            order.database_first = used.first().map(|(_, line, ..)| *line);
        }
        order
    }

    /// The tables a body uses, in the methods it calls too.
    fn touched_in(&self, body: &Range<usize>, functions: &[Method], depth: usize) -> Vec<Touched> {
        let mut found: Vec<Touched> = Vec::new();
        // What a function or a method writes, as it counts where it is called : behind `assertAdmin(g)` it is no text of a person.
        let told_at = |at: usize, touched: &Touched| {
            let columns = if self.opens_every_row_at(at) { Vec::new() } else { touched.columns.clone() };
            Touched { line: self.source.line_of(at), columns, ..touched.clone() }
        };
        for (call, method) in self.calls_of_db().filter(|(call, _)| body.contains(&call.tokens.start)) {
            let range = self.call_with_builders(call);
            found.push(Touched {
                table: self.table_of_a_read(call),
                line: self.source.line_of(call.tokens.start),
                writes: !READS.contains(&method),
                by_input: self.tainted(&range),
                columns: if READS.contains(&method) || self.opens_every_row_at(call.tokens.start) {
                    Vec::new()
                } else {
                    self.columns_the_caller_writes(&range)
                },
            });
        }
        for call in self.calls.iter().filter(|call| body.contains(&call.tokens.start) && call.method == "executequery")
        {
            found.push(Touched {
                table: None,
                line: self.source.line_of(call.tokens.start),
                writes: !self.is_a_select(call),
                by_input: self.tainted(&call.all_args()),
                columns: Vec::new(),
            });
        }
        // The functions of the code itself.
        let of_itself = self.calls.iter().filter(|call| body.contains(&call.tokens.start) && call.path.is_empty());
        for call in of_itself.filter(|_| depth < MOST_FUNCTIONS) {
            let function = functions
                .iter()
                .find(|function| norm(&function.name) == call.method && !function.body.contains(&call.tokens.start));
            let inside = function.map(|function| self.touched_in(&function.body, functions, depth + 1));
            found.extend(inside.iter().flatten().map(|touched| told_at(call.tokens.start, touched)));
        }
        for ran in self.ran.iter().filter(|ran| body.contains(&ran.tokens.start)) {
            let inside = ran.followed.gives.caller_check.touched.iter();
            found.extend(inside.map(|touched| told_at(ran.tokens.start, touched)));
        }
        let mut each: Vec<Touched> = Vec::new();
        for touched in found {
            if !each.contains(&touched) {
                each.push(touched);
            }
        }
        each
    }

    /// The columns a write gives a text the caller sent : `url` of `saveData: { url: g.req.body.url, userId: me }`.
    fn columns_the_caller_writes(&self, range: &Range<usize>) -> Vec<String> {
        let data = ["savedata", "updatedata", "data"].iter().find_map(|name| self.value_of_key(range, name));
        let Some(data) = data.map(|data| self.source.skip_casts(&data)) else {
            // (Nothing says which one is the row.)
            return if self.tainted(range) { vec!["*".to_owned()] } else { Vec::new() };
        };
        let mut columns: Vec<String> = Vec::new();
        self.columns_with_a_sent_text(&data, 0, &mut columns);
        columns
    }

    fn columns_with_a_sent_text(&self, data: &Range<usize>, names: usize, columns: &mut Vec<String>) {
        let mut push = |column: &str| {
            if !columns.iter().any(|known| known == column) {
                columns.push(column.to_owned());
            }
        };
        if let Some(entries) = self.source.entries(data) {
            for entry in &entries {
                match &entry.key {
                    Some(key) if self.sends_a_text(&entry.value, &[]) => push(key),
                    Some(_) => {}
                    None if names < 3 => {
                        let value = self.source.skip_casts(&entry.value);
                        let mut inside = Vec::new();
                        self.columns_with_a_sent_text(&value, names + 1, &mut inside);
                        inside.iter().for_each(|column| push(column));
                    }
                    None => push("*"),
                }
            }
            return;
        }
        // What the caller of a method says of the keys of what it hands over.
        if let Some(keys) = self.keys_with_a_sent_text(data) {
            keys.iter().for_each(|key| push(key));
            return;
        }
        // An object the code makes under a name, and what it puts into it.
        let name = self.source.at(data.start).filter(|name| name.kind == Kind::Ident && data.len() == 1);
        if let Some(name) = name.map(|name| norm(&name.text)).filter(|_| names < 3) {
            let mut is_made = false;
            for assignment in &self.assignments {
                if self.source.names_given(assignment) == [name.clone()]
                    && self.source.entries(&assignment.value).is_some()
                {
                    is_made = true;
                    let mut inside = Vec::new();
                    self.columns_with_a_sent_text(&self.source.skip_casts(&assignment.value), names + 1, &mut inside);
                    inside.iter().for_each(|column| push(column));
                }
                let put = assignment.chain.as_ref().filter(|chain| chain.written.len() == 2);
                if let Some(chain) = put.filter(|chain| norm(&self.source.tokens[chain.tokens.start].text) == name)
                    && self.sends_a_text(&assignment.value, &[])
                {
                    push(&norm(&chain.written[1]));
                }
            }
            if is_made {
                return;
            }
        }
        if self.sends_a_text(data, &[]) {
            push("*");
        }
    }

    /// The row a read finds by a key of the caller.
    fn stored_key_of(&self, call: &Call, line: usize) -> Option<StoredKey> {
        let range = self.call_with_builders(call);
        let table = self.names_table(call, &self.context.tables, |table| &table.table);
        let column = if call.method == "executequery" {
            let columns = self.columns_a_select_compares(call)?;
            let is_one = |column: &&String| self.tainted(&call.all_args()) && self.is_a_credential(None, column, None);
            columns.iter().find(is_one)?.clone()
        } else {
            match self.found_by_a_secret(call, &range) {
                FoundBy::ASecret(column) => column,
                _ => return None,
            }
        };
        let column = self.as_written(&column, table.map_or(&[], |table| table.credentials.as_slice()));
        let refuses = !self.where_there_is_a_row(&call.tokens).is_empty();
        Some(StoredKey { line, table: table.map(|table| table.table.clone()), column, refuses, written_first: None })
    }

    /// Where the code goes on once a call gave a row, and does not when it gave none : after `if (!user) throw …`. Not where it
    /// refuses the row it found (`if (user?.isClosed) throw …`), nor a value which is one of the row alone (`user ? user.name : ''`).
    fn where_there_is_a_row(&self, read: &Range<usize>) -> Vec<Range<usize>> {
        let names = self.names_of_the_rows_of(std::slice::from_ref(read));
        let is_the_read = |part: &Range<usize>| {
            // `if (!(await Users.byToken(g, token))) throw …`
            let is_all_of_it = part.start <= read.start && read.end <= part.end;
            is_all_of_it.then_some(true)
        };
        let mut places = self.where_let_on(&|part| self.says_it_is_there(part, &names).or_else(|| is_the_read(part)));
        let does_something = |place: &Range<usize>| {
            self.calls.iter().filter(|call| place.contains(&call.tokens.start)).any(|call| {
                call.path.is_empty() && !["isset", "empty", "count", "len"].contains(&call.method.as_str())
                    || !call.path.is_empty()
                        && !self.source.names_any(&(call.tokens.start..call.tokens.start + 1), &names)
            })
        };
        for decision in self.decisions() {
            let goes_nowhere = |branch: &&Range<usize>| {
                if decision.is_a_choice { !does_something(branch) } else { self.only_refuses(branch) }
            };
            for branch in decision.branches.iter().filter(goes_nowhere) {
                places.retain(|place| place != branch);
            }
        }
        places
    }

    /// Whether something of what a call gives goes into a later one : the secret of a shop into the check of its signature.
    fn gives_something_of(&self, read: &Range<usize>, into: &Range<usize>) -> bool {
        let mut names: Vec<String> = Vec::new();
        for _ in 0..3 {
            for assignment in &self.assignments {
                let value = &assignment.value;
                let holds = value.start <= read.start && read.end <= value.end + 1;
                if holds || self.source.names_any(value, &names) {
                    let given = self.source.names_given(assignment);
                    names.extend(given.into_iter().filter(|name| !names.contains(name)).collect::<Vec<_>>());
                }
            }
        }
        self.source.names_any(into, &names) || (into.start <= read.start && read.end <= into.end)
    }

    /// Whether a statement of `executeQuery` only reads : `SELECT …`, `WITH … SELECT …`.
    fn is_a_select(&self, call: &Call) -> bool {
        const CHANGES: [&str; 9] =
            ["insert", "update", "delete", "merge", "truncate", "drop", "alter", "create", "call"];
        let texts = self.texts_in(&call.all_args());
        let words = |text: &str| -> Vec<String> {
            text.split(|letter: char| !letter.is_alphanumeric() && letter != '_').map(str::to_lowercase).collect()
        };
        let statement = texts.iter().map(|text| words(text)).find(|words| {
            words.iter().find(|word| !word.is_empty()).is_some_and(|first| first == "select" || first == "with")
        });
        statement.is_some_and(|words| !words.iter().any(|word| CHANGES.contains(&word.as_str())))
    }

    /// The names which hold a secret of the account, or what is worked out from one (the signature the code expects).
    pub(super) fn names_like_secrets(&self) -> Vec<String> {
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
    pub(super) fn checks_by(&self, call: &Call, secrets: &[String]) -> Option<Checked> {
        let method = call.method.as_str();
        let checked = |constant_time: bool, is_signature: bool| {
            Some(Checked {
                way: Vec::new(),
                line: self.source.line_of(call.tokens.start),
                constant_time,
                is_signature,
                from_a_table: None,
            })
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
        // One which tells nothing by its time is made for secrets : of the account, or of a row (`one.kept`).
        if !self.is_like_a_secret(&all, secrets) && !IN_CONSTANT_TIME.contains(&method) {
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
        let line = self.source.line_of(at);
        Some(Checked { way: Vec::new(), line, constant_time: false, is_signature, from_a_table: None })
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
