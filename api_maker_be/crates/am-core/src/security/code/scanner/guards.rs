//! What the conditions of a code say of whoever calls it, and where the code runs once they have said it : behind the refusal
//! of everybody else, in the branch of a yes, in one value of a choice.
//!
//! A condition is read as it is written. `!row || (person.type !== 'ROOT' && !isOwner)` refuses whoever is neither root nor the
//! owner, so what comes after it is reached by these two. `code !== given && !force` refuses nobody who forces it. A name is
//! read as what it was given (`const isOwner = row.userId === me`), and a method of a utility class says what its own code
//! says of whoever comes out of it (`AccessUtils.assertOwner(g, row)`).
//!
//! Two things are looked for : a right of the person (`person.role === 'admin'`), which opens every row, and whose a row is
//! (`row.userId === me`), which opens that one.

use std::ops::Range;

use super::caller_check::IN_CONSTANT_TIME;
use super::kept::MAKES_THE_SAME;
use super::*;

/// How many names a condition is read through.
pub(super) const MOST_NAMES: usize = 4;
/// How many lines a statement is followed back.
const MOST_LINES: usize = 12;
/// The words which ask whether something holds, and run a branch.
pub(super) const CONDITIONS: [&str; 4] = ["if", "elif", "elseif", "unless"];
/// The words a branch which goes no further ends with.
const LEAVES: [&str; 12] =
    ["return", "throw", "raise", "continue", "break", "panic", "exit", "die", "abort", "bail", "error", "fail"];
/// The ones of them which nobody comes back from.
const THROWS: [&str; 7] = ["throw", "raise", "panic", "exit", "die", "abort", "bail"];
/// The words which end one round of a loop, and nothing else.
const ENDS_A_ROUND: [&str; 2] = ["continue", "break"];
/// The words which end the code where a value is not there : `rows[0] ?? throw …`, `rows.firstOrNull() ?: return null`.
const LEAVES_WITHOUT: [&str; 6] = ["throw", "return", "raise", "die", "exit", "abort"];
/// The methods which give a value, and end the code when there is none.
const GIVES_OR_LEAVES: [&str; 1] = ["orelsethrow"];
/// What a row, or a list of rows, is asked when the answer is yes for one which is there : `rows.length`, `len(rows)`.
const IS_THERE: [&str; 27] = [
    "any",
    "at",
    "bool",
    "boolean",
    "count",
    "find",
    "findfirst",
    "first",
    "firstordefault",
    "firstornull",
    "get",
    "id",
    "isnotempty",
    "isnotnull",
    "ispresent",
    "isset",
    "issome",
    "last",
    "len",
    "length",
    "next",
    "nonnull",
    "objects",
    "singleordefault",
    "size",
    "sizeof",
    "stream",
];
/// The same when it is yes for one which is not.
const IS_NOT_THERE: [&str; 7] = ["empty", "isempty", "isnone", "isnull", "isnullorempty", "none", "isabsent"];
/// What an answer is asked for : `if (!answer.ok)`.
const ANSWERS: [&str; 7] = ["ok", "valid", "isvalid", "success", "token", "err", "error"];
/// The names which hold what went wrong.
const ERRORS: [&str; 2] = ["err", "error"];
/// Words for whoever may see the rows of others, in a role, a group or a type of a person.
const PRIVILEGED: [&str; 14] = [
    "admin",
    "administrator",
    "root",
    "superuser",
    "superadmin",
    "sysadmin",
    "staff",
    "manager",
    "support",
    "supervisor",
    "operator",
    "moderator",
    "internal",
    "backoffice",
];
/// How the name of a property or of a method begins or what it is, which says what a person may do : `hasRole`, `can`.
const ASKS_FOR_A_RIGHT: [&str; 16] = [
    "can",
    "may",
    "allows",
    "isallowed",
    "isauthorized",
    "isauthorised",
    "authorize",
    "hasright",
    "hasrights",
    "hasrole",
    "hasroles",
    "hasgroup",
    "haspermission",
    "haspermissions",
    "hasaccess",
    "hasscope",
];
/// Properties of a person many persons share : a row with the same one is not the person's.
const SHARED_BY_MANY: [&str; 14] = [
    "active", "city", "country", "currency", "enabled", "language", "level", "locale", "plan", "role", "state",
    "status", "timezone", "type",
];
/// The methods which take a row, or some, out of a list.
const TAKES_OUT_OF: [&str; 14] = [
    "at",
    "filter",
    "find",
    "findfirst",
    "first",
    "firstornull",
    "get",
    "head",
    "last",
    "pop",
    "shift",
    "slice",
    "tail",
    "values",
];
/// The ones of them which take one.
const TAKES_ONE_OF: [&str; 12] = [
    "at",
    "elementat",
    "find",
    "findfirst",
    "first",
    "firstordefault",
    "firstornull",
    "get",
    "head",
    "last",
    "pop",
    "shift",
];
/// The methods which call a function for each row of a list, and go no further once it throws.
const CALLS_FOR_EACH: [&str; 2] = ["foreach", "map"];
/// What a list is asked for which says nothing of the rows in it.
const SAYS_WHETHER_THERE_IS_ONE: [&str; 7] = ["any", "count", "empty", "isempty", "isnotempty", "length", "size"];
/// The functions which say the same of what they are given : `len(rows)`, `Boolean(row)`, `isset($row)`.
const TELLS_WHETHER_THERE_IS_ONE: [&str; 11] =
    ["bool", "boolean", "count", "empty", "isnull", "isset", "len", "nonnull", "size", "sizeof", "isnil"];
/// The methods which say yes or no of the rows of a list, by what a function says of each.
const SAYS_YES_OR_NO: [&str; 9] =
    ["all", "allmatch", "any", "anymatch", "contains", "every", "includes", "nonematch", "some"];

/// What a part of a condition says : whether the caller is let on when it is true, or when it is not. `None` when it says
/// nothing of the caller.
pub(super) type Says<'s> = dyn Fn(&Range<usize>) -> Option<bool> + 's;

/// Something the code decides, and where it goes on for each answer.
#[derive(Debug, Clone)]
pub(super) struct Decision {
    /// The condition.
    pub condition: Range<usize>,
    /// What runs when it holds.
    pub when_true: Vec<Range<usize>>,
    /// What runs when it does not.
    pub when_false: Vec<Range<usize>>,
    /// Whether the condition is asked for its yes or no alone : of an `if`, of a choice. The value before `?? throw …` goes on.
    pub is_a_test: bool,
    /// Its branches, without what comes after it : the blocks of an `if`, the values of a choice.
    pub branches: Vec<Range<usize>>,
    /// Whether its branches are values : `test ? a : b`.
    pub is_a_choice: bool,
}

/// Something the code compares with the person.
struct WithThePerson {
    /// The name of the row it is taken from.
    holder: String,
    /// The path of what is compared, when it is a part of something the caller sent : no row, whose other columns are what they like.
    sent: Option<Vec<String>>,
    /// Where it is compared.
    test: usize,
    /// Whether the two are the same when it holds.
    is_equal: bool,
}

/// Two values which are compared.
struct Compared {
    left: Range<usize>,
    right: Range<usize>,
    /// Whether they are the same when the comparison holds.
    is_equal: bool,
}

/// One place of the code, as a list of them.
pub(super) fn just(place: Range<usize>) -> Vec<Range<usize>> {
    vec![place]
}

impl Scanning<'_> {
    // -------------------------------------------------------------------------------------------- where the code goes on

    /// Everything the code decides, with where it goes on.
    pub(super) fn decisions(&self) -> &[Decision] {
        self.decided.get_or_init(|| {
            let tokens = &self.source.tokens;
            let mut found = Vec::new();
            for at in self.part.within.clone() {
                if CONDITIONS.iter().any(|word| tokens[at].is_name(word)) {
                    found.extend(self.decision_of_a_branch(at));
                } else if tokens[at].is("?") {
                    found.extend(self.decision_of_a_choice(at));
                } else if tokens[at].is("??") || tokens[at].is("?:") || tokens[at].is_name("or") {
                    found.extend(self.decision_of_a_fallback(at));
                } else if tokens[at].kind == Kind::Ident {
                    let name = norm(&tokens[at].text);
                    if DEMANDS.contains(&name.as_str()) {
                        found.extend(self.decision_of_a_demand(at));
                    } else if GIVES_OR_LEAVES.contains(&name.as_str()) {
                        found.extend(self.decision_of_a_way_out(at));
                    }
                }
            }
            found
        })
    }

    fn decision_of_a_branch(&self, at: usize) -> Option<Decision> {
        let tokens = &self.source.tokens;
        let condition = self.source.condition_after(at)?;
        let (branch, other) = self.branches_of(at, &condition);
        let end = other.as_ref().map_or(branch.end, |other| other.end);
        // Behind `else if` there are ways which never asked.
        let is_first = (tokens[at].is_name("if") || tokens[at].is_name("unless"))
            && !self.source.significant_before(at).is_some_and(|before| tokens[before].is_name("else"));
        let rest_without = |leaves: Option<&Range<usize>>| match leaves {
            Some(leaves) if is_first && self.leaves(leaves) => self.rest_after(at, end, !self.ends_a_round(leaves)),
            _ => Vec::new(),
        };
        let mut when_true = rest_without(other.as_ref());
        let mut when_false = rest_without(Some(&branch));
        let branches = std::iter::once(branch.clone()).chain(other.clone()).collect();
        when_true.push(branch);
        when_false.extend(other);
        if tokens[at].is_name("unless") {
            std::mem::swap(&mut when_true, &mut when_false);
        }
        Some(Decision { condition, when_true, when_false, is_a_test: true, branches, is_a_choice: false })
    }

    /// `test ? a : b`.
    fn decision_of_a_choice(&self, at: usize) -> Option<Decision> {
        // (A bracket of the same level is one of a call in the condition : `isAdmin(g) ? a : b`.)
        const BEFORE: [&str; 9] = ["=", ",", ":", "?", "=>", ";", "}", "+=", "->"];
        let tokens = &self.source.tokens;
        let depth = tokens[at].depth;
        let end = (at..self.part.within.end).find(|after| tokens[*after].depth < depth).unwrap_or(self.part.within.end);
        let end = end.min(self.source.statement_end(at));
        let or = (at + 1..end).find(|after| tokens[*after].is(":") && tokens[*after].depth == depth)?;
        let start = (self.part.within.start..at)
            .rev()
            .find(|before| {
                let token = &tokens[*before];
                token.depth < depth
                    || (token.depth == depth
                        && (token.kind == Kind::Newline
                            || token.is_name("return")
                            || BEFORE.iter().any(|sign| token.is(sign))))
            })
            .map_or(self.part.within.start, |before| before + 1);
        // `b` ends with the value the choice is one of : at the next comma of its level.
        let last = (or + 1..end).find(|after| tokens[*after].is(",") && tokens[*after].depth == depth).unwrap_or(end);
        (start < at && at + 1 < or).then(|| self.choice_of(start..at, at + 1..or, or + 1..last))
    }

    /// One of two values, by a test.
    fn choice_of(&self, test: Range<usize>, yes: Range<usize>, no: Range<usize>) -> Decision {
        Decision {
            condition: test,
            when_true: just(yes.clone()),
            when_false: just(no.clone()),
            is_a_test: true,
            branches: vec![yes, no],
            is_a_choice: true,
        }
    }

    /// `rows[0] ?? throw new AmErrors(…)`, `rows.firstOrNull() ?: return null` : the code goes on with a value only.
    fn decision_of_a_fallback(&self, at: usize) -> Option<Decision> {
        let next = self.source.at(self.source.significant(at + 1))?;
        LEAVES_WITHOUT.iter().any(|word| next.is_name(word)).then(|| self.goes_on_with(self.value_before(at)))
    }

    /// `Option.of(rows[0]).orElseThrow(…)`.
    fn decision_of_a_way_out(&self, at: usize) -> Option<Decision> {
        let point = at.checked_sub(1).filter(|point| self.source.is_punct(*point, "."))?;
        self.source.is_punct(at + 1, "(").then(|| self.goes_on_with(self.value_before(point)))
    }

    /// The value which ends before `at`, from where it starts : `rows[0]` of `const user = rows[0] ?? throw …`.
    pub(super) fn value_before(&self, at: usize) -> Range<usize> {
        let tokens = &self.source.tokens;
        let from = self.source.significant(self.start_of_the_lines_before(at));
        let is_before = |before: &usize| {
            let token = &tokens[*before];
            token.depth == tokens[at].depth
                && (["=", ":=", ",", "=>"].iter().any(|sign| token.is(sign)) || token.is_name("return"))
        };
        (from..at).rev().find(is_before).map_or(from, |before| before + 1)..at
    }

    /// Where the statement of a token starts, when it goes on over several lines : `const user = rows[0]⏎    ?? throw …`.
    fn start_of_the_lines_before(&self, at: usize) -> usize {
        let mut start = self.source.statement_start(at);
        for _ in 0..MOST_LINES {
            let Some(line) = start.checked_sub(1).filter(|line| self.source.tokens[*line].kind == Kind::Newline) else {
                break;
            };
            // (Not out of the block.)
            let before = line.saturating_sub(1);
            if self.source.tokens[before].depth < self.source.tokens[at].depth || self.source.statement_end(before) < at
            {
                break;
            }
            start = self.source.statement_start(line.saturating_sub(1));
        }
        start
    }

    /// The code goes on with a value which is there : after the statement it stands in.
    fn goes_on_with(&self, value: Range<usize>) -> Decision {
        let start = self.start_of_the_lines_before(value.start);
        let when_true = self.rest_after(start, self.source.statement_end(value.end), true);
        Decision {
            condition: value,
            when_true,
            when_false: Vec::new(),
            is_a_test: false,
            branches: Vec::new(),
            is_a_choice: false,
        }
    }

    /// `assert user["code"] == code`, `require(user["code"] == code)`.
    fn decision_of_a_demand(&self, at: usize) -> Option<Decision> {
        let statement = self.source.statement_of(at);
        if self.source.significant(statement.start) != at {
            return None;
        }
        let condition = if self.source.is_punct(at + 1, "(") {
            self.source.arguments(at + 1).into_iter().next()?
        } else {
            return None;
        };
        let when_true = self.rest_after(statement.start, statement.end, true);
        Some(Decision {
            condition,
            when_true,
            when_false: Vec::new(),
            is_a_test: true,
            branches: Vec::new(),
            is_a_choice: false,
        })
    }

    /// Where the code runs once something it decides has let the caller on.
    pub(super) fn where_let_on(&self, says: &Says<'_>) -> Vec<Range<usize>> {
        let mut found = Vec::new();
        for decision in self.decisions() {
            for (is, runs) in [(true, &decision.when_true), (false, &decision.when_false)] {
                if !runs.is_empty() && self.lets_on(&decision.condition, is, says, 0) {
                    found.extend(runs.iter().cloned());
                }
            }
        }
        found
    }

    /// Whether a condition asks for what a test says : with the test in it, or by the name its answer is kept under.
    pub(super) fn is_asked_for(&self, test: &Range<usize>) -> bool {
        // `const isRight = user.code === code;`, `const token = await signIn(…);`
        let kept: Vec<String> = self
            .assignments
            .iter()
            .filter(|assignment| assignment.value.contains(&test.start))
            .flat_map(|assignment| self.source.names_given(assignment))
            .collect();
        self.decisions().iter().map(|decision| &decision.condition).any(|condition| {
            condition.contains(&test.start)
                || (condition.start >= test.end && self.asks_for_an_answer(condition, &kept))
        })
    }

    /// Whether a condition asks for an answer which is kept under one of these names : `if (!token)`, `if (answer.ok)`. One
    /// which compares something of it asks for something else (`event.type === 'paid'`).
    fn asks_for_an_answer(&self, condition: &Range<usize>, kept: &[String]) -> bool {
        condition.clone().filter(|at| !kept.is_empty() && self.source.names_any(&(*at..at + 1), kept)).any(|at| {
            let Some(chain) = self.source.chain_at(at).filter(|chain| chain.tail == Tail::Path) else { return false };
            let is_the_answer =
                chain.tokens.len() == 1 || chain.path.last().is_some_and(|last| ANSWERS.contains(&last.as_str()));
            let sign = self.source.at(chain.tokens.end);
            let is_compared = sign.is_some_and(|sign| COMPARES.contains(&sign.text.as_str()));
            let with_a_value = is_compared && {
                let value = self.source.at(self.source.significant(chain.tokens.end + 1));
                value.is_some_and(|value| !is_a_no(value) && !is_a_yes(value))
            };
            is_the_answer && !with_a_value
        })
    }

    // ------------------------------------------------------------------------------------------------ what is asked

    /// Whether a condition says that the caller is let on, when it holds (`is`) or when it does not : by what its parts say.
    pub(super) fn lets_on(&self, condition: &Range<usize>, is: bool, says: &Says<'_>, names: usize) -> bool {
        let Some(part) = self.without_its_brackets(condition) else { return false };
        // `a || b` is false when both are, `a && b` true when both are : one of them is enough then. Else each has to.
        for (signs, needs_each) in [(["||", "or"], true), (["&&", "and"], false)] {
            let parts = self.parts_between(&part, signs);
            if parts.len() > 1 {
                let mut each = parts.iter().map(|one| self.lets_on(one, is, says, names));
                return if is == needs_each { each.all(|one| one) } else { each.any(|one| one) };
            }
        }
        let tokens = &self.source.tokens;
        if tokens[part.start].is("!") || tokens[part.start].is_name("not") {
            return self.lets_on(&(part.start + 1..part.end), !is, says, names);
        }
        // `!!row` : as true as the row is there.
        if tokens[part.start].is("!!") {
            return self.lets_on(&(part.start + 1..part.end), is, says, names);
        }
        // `isRight === false`, `token == null`, `safeEqual(…) != 1`
        if let Some((asked, is_there)) = self.asked_by_a_constant(&part) {
            return self.lets_on(&asked, is == is_there, says, names);
        }
        if let Some(when) = says(&part) {
            return when == is;
        }
        // `if (!isOwner)`, `if (err)` : what the name was given says it.
        match self.what_the_name_was_given(&part) {
            Some((value, is_an_error)) if names < MOST_NAMES => {
                self.lets_on(&value, is != is_an_error, says, names + 1)
            }
            _ => false,
        }
    }

    /// A part of a condition without the brackets around all of it, and without `await`.
    pub(super) fn without_its_brackets(&self, part: &Range<usize>) -> Option<Range<usize>> {
        let tokens = &self.source.tokens;
        let mut part = part.clone();
        loop {
            while part.start < part.end && tokens[part.start].kind == Kind::Newline {
                part.start += 1;
            }
            while part.start < part.end && (tokens[part.end - 1].kind == Kind::Newline || tokens[part.end - 1].is(";"))
            {
                part.end -= 1;
            }
            if part.is_empty() {
                return None;
            }
            if tokens[part.start].is_name("await") {
                part.start += 1;
            } else if tokens[part.start].is("(") && self.source.closing(part.start) + 1 == part.end {
                part = part.start + 1..part.end - 1;
            } else {
                return Some(part);
            }
        }
    }

    /// The parts of a condition between the signs which join them.
    pub(super) fn parts_between(&self, part: &Range<usize>, signs: [&str; 2]) -> Vec<Range<usize>> {
        let tokens = &self.source.tokens;
        let Some(depth) = tokens.get(part.start).map(|first| first.depth) else { return vec![part.clone()] };
        let mut found = Vec::new();
        let mut from = part.start;
        for at in part.clone() {
            if tokens[at].depth == depth && signs.iter().any(|sign| tokens[at].is(sign) || tokens[at].is_name(sign)) {
                found.push(from..at);
                from = at + 1;
            }
        }
        found.push(from..part.end);
        found
    }

    /// What is compared with a constant which says yes or no, and whether the comparison holds when it is there (or true).
    fn asked_by_a_constant(&self, part: &Range<usize>) -> Option<(Range<usize>, bool)> {
        let tokens = &self.source.tokens;
        let depth = tokens[part.start].depth;
        let sign = part.clone().find(|at| {
            let token = &tokens[*at];
            token.depth == depth
                && (["==", "===", "!=", "!=="].iter().any(|sign| token.is(sign)) || token.is_name("is"))
        });
        let Some(sign) = sign else { return self.asked_for_a_number(part) };
        let mut is_not = tokens[sign].is("!=") || tokens[sign].is("!==");
        let mut value = self.source.significant(sign + 1);
        if tokens[sign].is_name("is") && tokens.get(value).is_some_and(|word| word.is_name("not")) {
            is_not = true;
            value += 1;
        }
        // `null !== token` as well.
        let is_alone = |at: usize, end: usize| self.source.significant(at + 1) >= end;
        let last = self.source.significant_before(part.end)?;
        let (constant, asked) = if value == last && is_alone(value, part.end) {
            (&tokens[value], part.start..sign)
        } else if is_alone(part.start, sign) && part.start < sign {
            (&tokens[part.start], value..part.end)
        } else {
            return None;
        };
        if is_a_no(constant) {
            Some((asked, is_not))
        } else if is_a_yes(constant) {
            Some((asked, !is_not))
        } else {
            None
        }
    }

    /// The same for a number : `rows.length > 0`, `len(rows) < 1`, `1 <= count($rows)`.
    fn asked_for_a_number(&self, part: &Range<usize>) -> Option<(Range<usize>, bool)> {
        let tokens = &self.source.tokens;
        let depth = tokens[part.start].depth;
        let sign = part
            .clone()
            .find(|at| tokens[*at].depth == depth && ["<", ">", "<=", ">="].iter().any(|sign| tokens[*at].is(sign)))?;
        let (value, last) = (self.source.significant(sign + 1), self.source.significant_before(part.end)?);
        // (Read from the right, the sign turns around : `0 < rows.length`.)
        let (number, asked, is_more) = if value == last && tokens[value].kind == Kind::Num {
            (&tokens[value], part.start..sign, tokens[sign].text.starts_with('>'))
        } else if tokens[part.start].kind == Kind::Num && self.source.significant(part.start + 1) == sign {
            (&tokens[part.start], value..part.end, tokens[sign].text.starts_with('<'))
        } else {
            return None;
        };
        match (number.text.as_str(), tokens[sign].text.ends_with('=')) {
            // More than none, one at least : there is one. Less than one, none at most : there is none.
            ("0", false) if is_more => Some((asked, true)),
            ("1", true) if is_more => Some((asked, true)),
            ("1", false) if !is_more => Some((asked, false)),
            ("0", true) if !is_more => Some((asked, false)),
            _ => None,
        }
    }

    /// The value a name in a condition was given, and whether the name says that something went wrong : `isOwner`, `answer.ok`,
    /// `err`. Only one which is given one value besides nothing.
    fn what_the_name_was_given(&self, part: &Range<usize>) -> Option<(Range<usize>, bool)> {
        let chain = self.source.chain_at(part.start).filter(|chain| chain.tail == Tail::Path)?;
        if self.source.significant(chain.tokens.end) < part.end {
            return None;
        }
        let name = norm(&self.source.tokens[chain.tokens.start].text);
        let last = if chain.tokens.len() == 1 { name.clone() } else { chain.path.last()?.clone() };
        if chain.tokens.len() > 1 && !ANSWERS.contains(&last.as_str()) {
            return None;
        }
        let is_nothing = |value: &Range<usize>| {
            let value = self.source.skip_casts(value);
            value.is_empty()
                || (value.len() == 1 && {
                    let token = &self.source.tokens[value.start];
                    token.is_literal() || is_a_no(token) || is_a_yes(token)
                })
        };
        let mut given = self
            .assignments
            .iter()
            .filter(|assignment| assignment.value.start < part.start || assignment.value.start >= part.end)
            .filter(|assignment| self.source.names_given(assignment).contains(&name) && !is_nothing(&assignment.value));
        let value = given.next()?.value.clone();
        given.next().is_none().then(|| (value, ERRORS.contains(&last.as_str())))
    }

    /// The two values a comparison at `at` compares, each to where it ends : `String(row.userId) !== personId`.
    fn compared_at(&self, at: usize) -> Option<Compared> {
        const ENDS: [&str; 15] = ["&&", "||", ",", "?", ":", "=", ";", "{", "}", ":=", "=>", "(", "[", "!", "->"];
        const WORDS: [&str; 9] = ["and", "or", "not", "return", "if", "elif", "unless", "assert", "else"];
        let tokens = &self.source.tokens;
        let is_equal = tokens[at].is("==") || tokens[at].is("===");
        if !is_equal && !(tokens[at].is("!=") || tokens[at].is("!==")) {
            return None;
        }
        let depth = tokens[at].depth;
        let ends = |at: usize| {
            let token = &tokens[at];
            token.depth < depth
                || (token.depth == depth
                    && ((token.kind == Kind::Newline && self.source.statement_start(at + 1) == at + 1)
                        || ENDS.iter().any(|sign| token.is(sign)) && !(token.is("(") || token.is("["))
                        || WORDS.iter().any(|word| token.is_name(word))))
        };
        let within = &self.part.within;
        let start = (within.start..at).rev().find(|before| ends(*before)).map_or(within.start, |before| before + 1);
        let end = (at + 1..within.end).find(|after| ends(*after)).unwrap_or(within.end);
        (start < at && at + 1 < end).then_some(Compared { left: start..at, right: at + 1..end, is_equal })
    }

    // ------------------------------------------------------------------------------------------- the rights of a person

    /// Where only persons with a right come : behind `if (person.role !== 'admin') throw …`, `AccessUtils.assertRoot(g)`.
    pub(super) fn where_a_right_is_known(&self) -> Vec<Range<usize>> {
        let mut found = self.where_let_on(&|part| self.says_a_right(part));
        for ran in self.ran.iter().filter(|ran| ran.followed.gives.refuses_others) {
            found.extend(self.rest_after_a_call(&ran.tokens));
        }
        found
    }

    /// What a part of a condition says of the rights of the person : `person.userType !== 'ROOT'`, `me.isAdmin`,
    /// `['admin', 'staff'].includes(me.role)`, `Access.can(me, 'orders.read')`.
    pub(super) fn says_a_right(&self, part: &Range<usize>) -> Option<bool> {
        let part = self.without_its_brackets(part)?;
        let is_all_of =
            |tokens: &Range<usize>| tokens.start == part.start && self.source.significant(tokens.end) >= part.end;
        if self.ran.iter().any(|ran| is_all_of(&ran.tokens) && ran.followed.gives.tells_a_right) {
            return Some(true);
        }
        if !self.is_about(&part, &self.person, &self.scoped) {
            return None;
        }
        if let Some(compared) = part.clone().find_map(|at| self.compared_at(at)) {
            let is_mine = |side: &Range<usize>| self.is_about(side, &self.person, &self.scoped);
            let other = match (is_mine(&compared.left), is_mine(&compared.right)) {
                (true, false) => &compared.right,
                (false, true) => &compared.left,
                _ => return None,
            };
            return self.names_the_privileged(other).then_some(compared.is_equal);
        }
        let chain = self.source.chain_at(part.start);
        if let Some(chain) = chain.as_ref().filter(|chain| is_all_of(&chain.tokens)) {
            match &chain.tail {
                // `me.isAdmin`, and a name it was given.
                Tail::Path => {
                    let name = chain.written.last().map(|last| norm(last))?;
                    let says = |start: &str| name.strip_prefix(start).is_some_and(|rest| PRIVILEGED.contains(&rest));
                    return ["is", "has", ""].iter().any(|start| says(start)).then_some(true);
                }
                // `Access.can(me, 'orders.read')`, `me.hasRole('admin')`.
                Tail::Call { method, .. } if ASKS_FOR_A_RIGHT.contains(&method.as_str()) => return Some(true),
                _ => {}
            }
        }
        // `['admin', 'staff'].includes(me.role)`, `me.groups.includes('admin')`, `in_array($me['role'], ['admin'])`,
        // `me.role in ('admin', 'staff')`.
        let looks_for = part.clone().any(|at| {
            let token = &self.source.tokens[at];
            token.kind == Kind::Ident && {
                let name = norm(&token.text);
                name != "equals" && COMPARING.contains(&name.as_str())
            }
        });
        let equals = part.clone().any(|at| self.source.tokens[at].is_name("equals"));
        ((looks_for || equals) && self.names_the_privileged(&part)).then_some(true)
    }

    /// Whether every text and every constant a range names is somebody who may see the rows of others : `'ROOT'`,
    /// `EUserType.ADMIN`, `['admin', 'staff']`. One which names a customer beside them opens the rows to customers.
    fn names_the_privileged(&self, range: &Range<usize>) -> bool {
        let of_a_word = |name: &str| {
            let name = norm(&name.replace(['-', ' ', '.', ':'], ""));
            PRIVILEGED
                .iter()
                .any(|word| name.starts_with(word) || name.ends_with(word) || name.ends_with(&format!("{word}s")))
        };
        let mut named = 0;
        for at in range.clone() {
            let token = &self.source.tokens[at];
            let text = match token.kind {
                Kind::Str if token.is_literal() => token.value.as_str(),
                // `EUserType.ADMIN`, `ROLE_ADMIN` : a constant, in capitals or by its class.
                Kind::Ident if token.text.chars().filter(|letter| letter.is_alphabetic()).all(char::is_uppercase) => {
                    token.text.as_str()
                }
                _ => continue,
            };
            // `me['role']` : the key of the person, not somebody.
            let is_a_key = at.checked_sub(1).is_some_and(|before| self.source.is_punct(before, "["))
                && at.checked_sub(2).is_some_and(|before| {
                    self.source.tokens[before].kind == Kind::Ident || self.source.is_punct(before, "]")
                });
            // `me.get("role")`
            let is_a_key = is_a_key
                || at.checked_sub(2).is_some_and(|name| {
                    self.source.is_punct(at - 1, "(")
                        && super::super::reader::ACCESSORS.contains(&norm(&self.source.tokens[name].text).as_str())
                });
            if is_a_key || text.is_empty() {
                continue;
            }
            named += 1;
            if !of_a_word(text) {
                return false;
            }
        }
        named > 0
    }

    /// The names which hold the person, or somebody a right lets them name : `let userId = me; if (isRoot(g)) userId =
    /// g.req.body.userId;`.
    pub(super) fn names_of_whom_a_right_lets_name(&self) -> Vec<String> {
        if self.guarded.is_empty() {
            return Vec::new();
        }
        let mut found: Vec<String> = Vec::new();
        for assignment in &self.assignments {
            for name in self.source.names_given(assignment) {
                if found.contains(&name) {
                    continue;
                }
                let given: Vec<&Range<usize>> = self
                    .assignments
                    .iter()
                    .filter(|other| self.gives_all_to(other, &name))
                    .map(|other| &other.value)
                    .collect();
                // (`let { userId, note } = g.req.body; if (!userId) userId = me;`)
                let is_taken = self
                    .assignments
                    .iter()
                    .any(|other| self.source.names_given(other).contains(&name) && !self.gives_all_to(other, &name));
                if !is_taken && self.are_the_person_or_let(&given) {
                    found.push(name);
                }
            }
        }
        found
    }

    /// Whether a value is the person, or somebody a right lets them name : `isRoot(g) ? g.req.body.userId : personId(g)`.
    pub(super) fn is_whom_a_right_lets_name(&self, value: &Range<usize>) -> bool {
        if self.guarded.is_empty() {
            return false;
        }
        if let Some((yes, no)) = self.source.choice(value) {
            return self.are_the_person_or_let(&[&yes, &no]);
        }
        let is_a_name = value.len() == 1 && self.source.tokens[value.start].kind == Kind::Ident;
        is_a_name && self.let_name.contains(&norm(&self.source.tokens[value.start].text))
    }

    /// Whether each of the values a name can have is the person's, or stands where only a right leads. One of each at least.
    fn are_the_person_or_let(&self, values: &[&Range<usize>]) -> bool {
        let is_let = |value: &Range<usize>| self.tainted(value) && self.runs_behind(value.start, &self.guarded);
        let is_mine = |value: &Range<usize>| {
            !self.tainted(value) && self.is_about(value, &self.person, &self.scoped)
                || self.source.choice(value).is_some_and(|(yes, no)| self.are_the_person_or_let(&[&yes, &no]))
        };
        values.iter().any(|value| is_mine(value)) && values.iter().all(|value| is_mine(value) || is_let(value))
    }

    // ------------------------------------------------------------------------------------------------ whose a row is

    /// The reads which keep to rows of the person : `find: { userId: me }`.
    pub(super) fn reads_for_the_person(&self) -> Vec<Range<usize>> {
        self.calls_of_db()
            .filter(|(_, method)| READS.contains(method))
            .filter(|(call, method)| {
                let range = self.call_with_builders(call);
                if BY_ID.contains(method) {
                    return self.value_of_key(&range, "id").is_some_and(|id| self.is_an_id_of_the_person(&id));
                }
                self.value_of_key(&range, "find")
                    .is_some_and(|find| self.keeps_to_the_person(&find, 0) && !self.is_left_out_by_the_caller(&find))
                    && self.filter_changed_in_its_object(call) != Some(true)
            })
            .map(|(call, _)| call.tokens.clone())
            .collect()
    }

    /// The reads of what belongs to a row the code made a moment ago : `find: { userId: saved._id }`.
    pub(super) fn reads_for_a_new_row(&self) -> Vec<Range<usize>> {
        self.calls_of_db()
            .filter(|(_, method)| READS.contains(method))
            .filter(|(call, _)| {
                let range = self.call_with_builders(call);
                let by = self.value_of_key(&range, "find").or_else(|| self.value_of_key(&range, "id"));
                by.is_some_and(|by| self.is_of_a_new_row(&by) && !self.tainted(&by))
            })
            .map(|(call, _)| call.tokens.clone())
            .collect()
    }

    /// The rows these reads give.
    pub(super) fn rows_read_for_the_person(&self) -> Vec<Own> {
        let of_a_read = |read: Range<usize>| {
            let names = self.names_of_the_rows_of(std::slice::from_ref(&read));
            let behind = just(self.source.statement_start(read.start)..self.end_of_function(read.start));
            Own {
                holders: names.clone(),
                compared: self.names_of_these_rows_alone(&read, &names),
                names,
                behind,
                is_of_the_person: true,
                ..Own::default()
            }
        };
        let reads = self.reads_for_the_person();
        let found_by = reads.iter().filter_map(|read| self.ids_beside_the_person(read)).collect::<Vec<_>>();
        reads.into_iter().map(of_a_read).filter(|row| !row.names.is_empty()).chain(found_by).collect()
    }

    /// The ones of the names a read gives its rows to which hold nothing else : not `design` of `const design = g.req.body.design ?
    /// g.req.body.design : shop.design;`.
    pub(super) fn names_of_these_rows_alone(&self, read: &Range<usize>, names: &[String]) -> Vec<String> {
        let holds_them_alone = |assignment: &Assignment| {
            let value = &assignment.value;
            if value.start <= read.start && read.end <= value.end + 1 {
                return !self.tainted(&(value.start..read.start))
                    && (!self.tainted(&(read.end.min(value.end)..value.end)) || self.takes_out_of(read.end, value));
            }
            let is_of_them = || self.source.names_any(&(value.start..value.start + 1), names);
            value.is_empty()
                || self.holds_only(value, names, &[])
                || (is_of_them() && self.takes_out_of(value.start + 1, value))
        };
        let is_one = |name: &&String| {
            let mut given = self.assignments.iter().filter(|one| self.source.names_given(one).contains(name));
            given.all(holds_them_alone)
        };
        names.iter().filter(is_one).cloned().collect()
    }

    /// What else a filter with the person asks for, once the code refused when no row was there : `orderId` of
    /// `find: { orderId, userId: me }` is the id of a row of the person then.
    fn ids_beside_the_person(&self, read: &Range<usize>) -> Option<Own> {
        let (call, _) = self.calls_of_db().find(|(call, _)| call.tokens == *read)?;
        let find = self.value_of_key(&self.call_with_builders(call), "find")?;
        let entries = self.source.entries(&self.source.skip_casts(&find))?;
        let rows = self.names_of_the_rows_of(std::slice::from_ref(read));
        let behind = self.where_let_on(&|part| self.says_it_is_there(part, &rows));
        let mut found = Own { behind, is_of_the_person: true, ..Own::default() };
        let is_one = |entry: &&Entry| {
            entry.key.as_deref().is_some_and(|key| !key.starts_with('$')) && self.tainted(&entry.value)
        };
        for entry in entries.iter().filter(is_one) {
            let value = self.source.skip_casts(&entry.value);
            let Some(chain) = self.source.chain_at(value.start).filter(|chain| chain.tail == Tail::Path) else {
                continue;
            };
            if self.source.significant(chain.tokens.end) < value.end {
                continue;
            }
            if chain.path.len() > if chain.path[0] == self.root() { 2 } else { 1 } {
                found.ids.push(chain.path.clone());
            }
            if chain.tokens.len() == 1 {
                found.holders.push(norm(&self.source.tokens[value.start].text));
            }
        }
        found.names.clone_from(&found.holders);
        found.compared.clone_from(&found.holders);
        (!found.behind.is_empty() && !(found.names.is_empty() && found.ids.is_empty())).then_some(found)
    }

    /// What a part of a condition says of rows : that there is one, when it holds. `rows[0]`, `row`, `rows.length`, and what is
    /// asked of the row itself : `row?.isOpen`, `row.status === 'ACTIVE'`.
    pub(super) fn says_it_is_there(&self, part: &Range<usize>, rows: &[String]) -> Option<bool> {
        const SIGNS: [&str; 13] = ["?.", ".", "!", "!!", "[", "]", "?", "(", ")", "->", "?->", "::", "&"];
        if let Some(is_there) = self.says_something_of_a_row(part, rows) {
            return Some(is_there);
        }
        let (mut is_there, mut is_about_them) = (true, false);
        for token in self.source.tokens[part.clone()].iter().filter(|token| token.kind != Kind::Newline) {
            // (`rows?.[0]`, `rows!.first()`, `len(rows)`, `Objects.isNull(row)`)
            if token.kind == Kind::Num || SIGNS.iter().any(|sign| token.is(sign)) {
                continue;
            }
            if token.kind != Kind::Ident {
                return None;
            }
            let name = norm(&token.text);
            if !is_about_them && rows.contains(&name) {
                is_about_them = true;
            } else if IS_NOT_THERE.contains(&name.as_str()) {
                is_there = !is_there;
            } else if !IS_THERE.contains(&name.as_str()) {
                return None;
            }
        }
        is_about_them.then_some(is_there)
    }

    /// Whether a part of a condition asks a row for something only one which is there has : a column which is true, or which is
    /// the same as a text or a number of the code. Without a row it is not, or the code ends there.
    fn says_something_of_a_row(&self, part: &Range<usize>, rows: &[String]) -> Option<bool> {
        // (`user?.isOpen ?? false` : without one it is not either.)
        let or_not = |at: usize, end: usize| {
            ["??", "?:", "||"].iter().any(|sign| self.source.is_punct(at, sign))
                && self.source.significant(at + 1) + 1 == end
                && is_a_no(&self.source.tokens[end - 1])
        };
        let is_a_column = |value: &Range<usize>| {
            let value = self.source.skip_casts(value);
            self.source.names_any(&(value.start..value.start + 1), rows)
                && self.source.chain_at(value.start).is_some_and(|chain| {
                    chain.tail == Tail::Path
                        && chain.path.len() > 1
                        && chain.path.last().is_some_and(|last| {
                            !IS_THERE.contains(&last.as_str()) && !IS_NOT_THERE.contains(&last.as_str())
                        })
                        && {
                            let after = self.source.significant(chain.tokens.end);
                            after >= value.end || or_not(after, value.end)
                        }
                })
        };
        if is_a_column(part) {
            return Some(true);
        }
        let compared = part.clone().find_map(|at| self.compared_at(at))?;
        let is_of_the_code = |value: &Range<usize>| {
            let value = self.source.skip_casts(value);
            value.len() == 1 && {
                let token = &self.source.tokens[value.start];
                (token.is_literal() && !token.value.is_empty()) || (token.kind == Kind::Num && token.text != "0")
            }
        };
        let is_one = (is_a_column(&compared.left) && is_of_the_code(&compared.right))
            || (is_a_column(&compared.right) && is_of_the_code(&compared.left));
        is_one.then_some(compared.is_equal)
    }

    /// Whether the code only asks whether a read finds something, or how much : `(await Shops.find(g, { name })).length > 0`,
    /// `const [taken] = …; if (taken) throw new Error('Taken');`. Nothing of the rows goes anywhere.
    pub(super) fn is_only_asked_about(&self, read: &Range<usize>) -> bool {
        if self.is_asked_for_a_yes(read) {
            return true;
        }
        // (Not the function the read is made in : `const main = async (g) => { … };`.)
        let is_a_function = |name: &String| {
            self.assignments.iter().any(|assignment| {
                self.source.names_given(assignment).contains(name)
                    && self.source.body_of_a_function(&assignment.value).is_some()
            })
        };
        let mut names = self.names_of_the_rows_of(std::slice::from_ref(read));
        names.retain(|name| !is_a_function(name));
        if names.is_empty() {
            return self.is_in_a_test(read.start);
        }
        let asked: Vec<Option<bool>> = names.iter().map(|name| self.is_only_asked(name, &names)).collect();
        asked.iter().all(Option::is_some) && asked.contains(&Some(true))
    }

    /// Whether what stands at `at` is asked for its yes or no alone : in the condition of an `if`, or of a choice.
    fn is_in_a_test(&self, at: usize) -> bool {
        self.decisions().iter().any(|decision| decision.is_a_test && decision.condition.contains(&at))
    }

    /// Whether every place which speaks of a name asks whether it is there, how many it holds, or yes and no : some when nothing
    /// else is done with it, true when it is asked at all. `names` : the names which hold the same rows, each asked for itself.
    fn is_only_asked(&self, name: &str, names: &[String]) -> Option<bool> {
        let tokens = &self.source.tokens;
        let named = [name.to_owned()];
        // (`Orders` is a class, not the list `orders`.)
        let is_it = |at: &usize| {
            (tokens[*at].kind != Kind::Ident || !tokens[*at].text.starts_with(char::is_uppercase))
                && self.source.names_any(&(*at..at + 1), &named)
        };
        let mut is_asked = false;
        for at in self.part.within.clone().filter(is_it) {
            let end = self.source.chain_at(at).map_or(at + 1, |chain| chain.tokens.end);
            // `rows.some((one) => one._id === id)`
            let says = |call: &&Call| SAYS_YES_OR_NO.contains(&call.method.as_str());
            let is_asked_there =
                || self.is_in_a_test(at) || self.calls.iter().filter(says).any(|call| call.tokens.contains(&at));
            if self.is_asked_for_a_yes(&(at..end))
                || (is_asked_there() && !self.is_given_to_a_call(at))
                || self.is_counted_in_a_text(at, &named)
            {
                is_asked = true;
                continue;
            }
            // `const [taken] = rows;` : asked for itself. A column of it is not : `const name = taken.name;`.
            let is_named = self.assignments.iter().any(|assignment| {
                let given = self.source.names_given(assignment);
                assignment.target.contains(&at)
                    || (assignment.value.contains(&at)
                        && !given.is_empty()
                        && given.iter().all(|name| names.contains(name)))
            });
            if !is_named {
                return None;
            }
        }
        Some(is_asked)
    }

    /// Whether what stands at `at` is handed to a call which may do anything with it : `if (row && await Mail.send(g, row))`. Not to
    /// one which compares it, or makes the same of it as another type.
    fn is_given_to_a_call(&self, at: usize) -> bool {
        const LOOKS_AT_IT: [&str; 14] = [
            "compareto",
            "endswith",
            "equals",
            "equalsignorecase",
            "isarray",
            "isequal",
            "localecompare",
            "match",
            "matches",
            "startswith",
            "test",
            "tolowercase",
            "trim",
            "date",
        ];
        // (`if (row)` reads as a call too.)
        const WORDS: [&str; 7] = ["await", "elseif", "for", "if", "return", "switch", "while"];
        let around = self.calls.iter().filter(|call| !WORDS.contains(&call.method.as_str()));
        let around = around.filter(|call| call.args.iter().any(|argument| argument.contains(&at)));
        let Some(call) = around.min_by_key(|call| call.tokens.len()) else { return false };
        let method = call.method.as_str();
        let words = [&LOOKS_AT_IT[..], &SAYS_YES_OR_NO, &TELLS_WHETHER_THERE_IS_ONE, &IN_CONSTANT_TIME];
        !(words.iter().any(|known| known.contains(&method)) || MAKES_THE_SAME.contains(&method))
    }

    /// Whether the code in a text only says how many rows a name holds : `${rows.length} shops have it`.
    fn is_counted_in_a_text(&self, at: usize, named: &[String]) -> bool {
        let holes = &self.source.tokens[at].holes;
        !holes.is_empty()
            && holes.iter().all(|hole| {
                (0..hole.len()).filter(|at| self.source.is_one_of(hole, *at, named)).all(|at| {
                    let is_linked = hole.get(at + 1).is_some_and(super::super::reader::is_link);
                    let word = hole.get(at + 2).map(|word| norm(&word.text)).unwrap_or_default();
                    is_linked && SAYS_WHETHER_THERE_IS_ONE.contains(&word.as_str())
                })
            })
    }

    /// Whether a value is asked for a yes or no, or for how many there are, right where it stands : `!row`, `rows.length`,
    /// `len(rows)`, `(await Shops.find(g, { name })).length`, `row.status === 'OPEN'`.
    pub(super) fn is_asked_for_a_yes(&self, value: &Range<usize>) -> bool {
        let tokens = &self.source.tokens;
        // (Inside of it : `rows.length`.)
        let says_so = |at: usize| {
            tokens.get(at).is_some_and(|word| {
                word.kind == Kind::Ident && SAYS_WHETHER_THERE_IS_ONE.contains(&norm(&word.text).as_str())
            })
        };
        if self.source.chain_at(value.start).is_some_and(|chain| {
            chain.path.get(1).is_some_and(|part| SAYS_WHETHER_THERE_IS_ONE.contains(&part.as_str()))
                && self.source.names_any(&(value.start..value.start + 1), &chain.path[..1])
                && chain.tokens.end >= value.end
        }) {
            return true;
        }
        // (`<any>await …` is a cast, `total > 5` a comparison.)
        let compares = |sign: usize, other: usize| {
            tokens.get(sign).is_some_and(|sign| {
                COMPARES.contains(&sign.text.as_str())
                    && (!(sign.is("<") || sign.is(">"))
                        || tokens.get(other).is_some_and(|number| number.kind == Kind::Num))
            })
        };
        let (mut start, mut end) = (value.start, value.end);
        loop {
            let after = self.source.significant(end);
            let next = tokens.get(after);
            if next.is_some_and(super::super::reader::is_link) && says_so(after + 1) {
                return true;
            }
            if compares(after, after + 1) {
                return true;
            }
            let Some(before) = self.source.significant_before(start) else { return false };
            let before_it = &tokens[before];
            if ["!", "!!"].iter().any(|sign| before_it.is(sign)) || before_it.is_name("not") {
                return true;
            }
            if compares(before, before.wrapping_sub(1)) {
                return true;
            }
            if before_it.is_name("await") {
                start = before;
            } else if before_it.is("(") && self.source.closing(before) == after {
                let function = before.checked_sub(1).map(|at| &tokens[at]).filter(|word| word.kind == Kind::Ident);
                if function.is_some_and(|word| TELLS_WHETHER_THERE_IS_ONE.contains(&norm(&word.text).as_str())) {
                    return true;
                }
                // (What another function makes of it is something else.)
                if function.is_some_and(|word| !word.is_name("return") && !word.is_name("await")) {
                    return false;
                }
                (start, end) = (before, after + 1);
            } else {
                return false;
            }
        }
    }

    /// Whether a filter keeps to rows of the person : one of its columns has to be theirs, whatever else it says.
    pub(super) fn keeps_to_the_person(&self, find: &Range<usize>, names: usize) -> bool {
        // (`find = { ...find, open: true }`)
        if names > MOST_NAMES {
            return false;
        }
        let find = self.source.skip_casts(find);
        if let Some(entries) = self.source.entries(&find) {
            return self.keeps_to_the_person_by(&entries, names);
        }
        let Some(name) = self.source.at(find.start).filter(|name| name.kind == Kind::Ident && find.len() == 1) else {
            return false;
        };
        let name = norm(&name.text);
        let is_handed = self.source.given.iter().any(|(at, path)| {
            matches!(at.as_slice(), [of, column] if *of == name && !column.starts_with('$'))
                && path.get(2).is_some_and(|part| part == "auth")
                && path.get(3).is_some_and(|part| part != NEW)
        });
        // `const find = { userId: me }; if (open) find.open = true;` : each object the name is given has to, and nobody else may be
        // put in the place of the person.
        let mut given = self
            .assignments
            .iter()
            .filter(|assignment| self.gives_all_to(assignment, &name))
            .filter(|assignment| !self.source.skip_casts(&assignment.value).is_empty())
            .peekable();
        is_handed
            || given.peek().is_some()
                && given.all(|assignment| {
                    let columns = self.columns_of_the_person(&assignment.value, names + 1);
                    columns.iter().any(|column| !self.is_given_somebody_else(&name, column))
                })
    }

    /// The columns of a filter the person is asked for in.
    pub(super) fn columns_of_the_person(&self, find: &Range<usize>, names: usize) -> Vec<String> {
        let find = self.source.skip_casts(find);
        let Some(entries) = self.source.entries(&find) else {
            return Vec::new();
        };
        entries
            .into_iter()
            .filter(|entry| match entry.key.as_deref() {
                Some(key) if !key.starts_with('$') => self.is_the_person_and_no_other(&entry.value),
                Some("$and") | None => {
                    let is_one = std::slice::from_ref(entry);
                    self.keeps_to_the_person_by(is_one, names)
                }
                _ => false,
            })
            .map(|entry| entry.key.unwrap_or_else(|| "*".to_owned()))
            .collect()
    }

    /// Whether a column of an object is given something else than the person after it was made : `find.userId = body.userId`.
    fn is_given_somebody_else(&self, name: &str, column: &str) -> bool {
        self.assignments.iter().any(|assignment| {
            let Some(chain) = assignment.chain.as_ref().filter(|chain| chain.tokens.len() > 1) else { return false };
            let is_of_it = norm(&self.source.tokens[chain.tokens.start].text) == name;
            let is_it = chain.written.get(1).is_none_or(|part| part == "*" || norm(part) == column);
            is_of_it && is_it && !self.is_the_person_and_no_other(&assignment.value)
        })
    }

    /// Whether one of the entries of a filter keeps to rows of the person.
    fn keeps_to_the_person_by(&self, entries: &[Entry], names: usize) -> bool {
        entries.iter().any(|entry| match entry.key.as_deref() {
            Some("$and") => {
                let value = self.source.skip_casts(&entry.value);
                let is_a_list = self.source.is_punct(value.start, "[");
                is_a_list
                    && self.source.arguments(value.start).iter().any(|one| self.keeps_to_the_person(one, names + 1))
            }
            Some(key) if key.starts_with('$') => false,
            Some(_) => self.is_the_person_and_no_other(&entry.value),
            None => self.keeps_to_the_person(&entry.value, names + 1),
        })
    }

    /// Whether a value of a filter is an id of the person : `me`, `{ $in: [me] }`. Not what is none of theirs (`{ $ne: me }`).
    fn is_the_person_and_no_other(&self, value: &Range<usize>) -> bool {
        let value = self.source.skip_casts(value);
        match self.source.entries(&value) {
            Some(entries) => entries.iter().any(|entry| {
                matches!(entry.key.as_deref(), Some("$eq" | "$in")) && self.is_an_id_of_the_person(&entry.value)
            }),
            None => self.is_an_id_of_the_person(&value),
        }
    }

    /// Whether the row a call reads is asked for its owner, and refused to everybody else, once it is there.
    pub(super) fn is_checked_for_its_owner(&self, read: &Range<usize>) -> bool {
        // `assertOwner(g, await Licenses.get(g, id))`
        let goes_into_a_check = self.ran.iter().any(|ran| {
            ran.tokens != *read && ran.tokens.start <= read.start && read.end <= ran.tokens.end && {
                let gives = &ran.followed.gives;
                gives
                    .own_parameters
                    .iter()
                    .any(|at| self.argument_of(ran, *at).is_some_and(|argument| argument.contains(&read.start)))
            }
        });
        goes_into_a_check || {
            let names = self.names_of_the_rows_of(std::slice::from_ref(read));
            let is_asked = |row: &&Own| {
                row.is_of_the_person
                    && names.iter().any(|name| {
                        row.holders.contains(name)
                            // `rows[0].userId !== me` : of a list the code only goes on with this one.
                            || (row.holders.iter().any(|holder| is_an_element_of(holder, name))
                                && self.goes_on_with_nothing_but(name, &row.holders))
                    })
            };
            let asked: Vec<&Own> = self.own.iter().filter(is_asked).collect();
            !asked.is_empty() && self.gives_back_only_behind(&names, &asked)
        }
    }

    /// Whether the code gives rows back only where it has asked whose they are : not before (`if (order.isOpen) return order;`), nor
    /// when it goes on without (`if (g.req.body.check) { Access.assertOwner(g, order); }`).
    fn gives_back_only_behind(&self, names: &[String], asked: &[&Own]) -> bool {
        self.returned_values().iter().all(|value| {
            // `return { ...await Access.shop(g, order.shopId), order };` : nothing is given back when it throws.
            let checks_itself = || {
                self.ran.iter().filter(|ran| value.contains(&ran.tokens.start)).any(|ran| {
                    ran.followed.gives.own_parameters.iter().any(|at| {
                        self.argument_of(ran, *at).is_some_and(|argument| self.source.names_any(&argument, names))
                    })
                })
            };
            let names_one = |at: &usize| self.source.names_any(&(*at..at + 1), names);
            let mut leaving = value.clone().filter(names_one).filter(|at| {
                let end = self.source.chain_at(*at).map_or(at + 1, |chain| chain.tokens.end);
                !self.is_in_a_test(*at) && !self.is_asked_for_a_yes(&(*at..end))
            });
            leaving.all(|at| {
                asked.iter().any(|row| self.runs_behind(at, &row.behind)) || self.runs_behind(at, &self.guarded)
            }) || checks_itself()
        })
    }

    /// Whether the code only speaks of some rows of a list, or asks whether there is any.
    fn goes_on_with_nothing_but(&self, list: &str, elements: &[String]) -> bool {
        let tokens = &self.source.tokens;
        let named = [list.to_owned()];
        // (`Orders` is a class, not the list `orders`.)
        let is_the_list = |at: &usize| {
            !tokens[*at].text.starts_with(char::is_uppercase) && self.source.names_any(&(*at..at + 1), &named)
        };
        self.part.within.clone().filter(is_the_list).all(|at| {
            let given = self.assignments.iter().find(|assignment| assignment.target.contains(&at));
            // `const rows = …`, `rows[0]`
            given.is_some()
                || self.source.element_at(at).is_some_and(|one| elements.contains(&one))
                || self.decisions().iter().any(|decision| decision.condition.contains(&at))
                // `const [order] = rows;`
                || self.assignments.iter().any(|assignment| {
                    assignment.value.contains(&at)
                        && self.is_a_pattern_of_a_list(assignment)
                        && self.source.names_given(assignment).iter().all(|name| elements.contains(name))
                })
                // `rows.length`, `len(rows)`
                || self.source.chain_at(at).is_some_and(|chain| {
                    chain.path.get(1).is_some_and(|part| SAYS_WHETHER_THERE_IS_ONE.contains(&part.as_str()))
                })
                || at.checked_sub(2).is_some_and(|before| {
                    tokens[at - 1].is("(") && ["len", "count", "empty", "sizeof"].contains(&norm(&tokens[before].text).as_str())
                })
        })
    }

    /// Whether an assignment takes a list apart : `const [order] = rows`, `[$order] = $rows`, `order, = rows`.
    fn is_a_pattern_of_a_list(&self, assignment: &Assignment) -> bool {
        assignment.name.is_none()
            && assignment
                .operator
                .and_then(|at| self.source.end_of_a_pattern(at).or_else(|| self.source.significant_before(at)))
                .is_some_and(|close| self.source.is_punct(close, "]") && self.source.destructured(close + 1).len() == 1)
    }

    /// The rows the code compares with the person, and refuses to everybody else (but whoever has a right) :
    /// `if (String(license.userId) !== personId && !isRoot) throw …`, `AccessUtils.assertOwner(g, license)`.
    pub(super) fn rows_of_the_person(&self) -> Vec<Own> {
        let mut found = Vec::new();
        for WithThePerson { holder, sent, test, is_equal } in self.comparisons_with_the_person() {
            let says = |part: &Range<usize>| {
                if part.contains(&test) { self.says_of_each(part, test, is_equal) } else { self.says_a_right(part) }
            };
            let behind = self.where_let_on(&says);
            let is_a_row = sent.is_none();
            if !behind.is_empty() {
                found.push(match sent {
                    None => self.row_under_its_names(&holder, behind),
                    Some(path) => Own { ids: vec![path], behind, is_of_the_person: true, ..Own::default() },
                });
            }
            // `licenses.filter((one) => one.userId === me)` : what it gives is the person's, whatever comes next.
            if is_a_row
                && is_equal
                && let Some((names, from)) = self.kept_by_a_filter(test)
            {
                let behind = just(from..self.end_of_function(from));
                let holders = names.clone();
                found.push(Own {
                    holders,
                    compared: names.clone(),
                    names,
                    behind,
                    is_of_the_person: true,
                    ..Own::default()
                });
            }
        }
        // A method which refuses the rows of others, or tells whose one is.
        for ran in &self.ran {
            let gives = &ran.followed.gives;
            for (at, throws) in
                gives.own_parameters.iter().map(|at| (at, true)).chain(gives.tells_own.iter().map(|at| (at, false)))
            {
                let Some(argument) = self.argument_of(ran, *at) else { continue };
                // (`body` of `body.shopId` is no row, and the rest of it is what the caller likes.)
                let id = self.the_part_of_the_request_in(&argument);
                let holder = if id.is_none() { self.holder_in(&argument) } else { None };
                if holder.is_none() && id.is_none() {
                    continue;
                }
                let behind = if throws {
                    self.rest_after_a_call(&ran.tokens)
                } else {
                    let says = |part: &Range<usize>| {
                        if part.contains(&ran.tokens.start) { Some(true) } else { self.says_a_right(part) }
                    };
                    self.where_let_on(&says)
                };
                if behind.is_empty() {
                    continue;
                }
                found.push(match holder {
                    Some(holder) => self.row_under_its_names(&holder, behind),
                    // `await Access.shop(g, g.req.body.shopId);` : the id is the one of a row of theirs from there on.
                    None => Own { ids: id.into_iter().collect(), behind, is_of_the_person: true, ..Own::default() },
                });
            }
        }
        found
    }

    /// The path of the request a value is, or is made of and of nothing else that was sent : `String(g.req.body.shopId)`.
    fn the_part_of_the_request_in(&self, value: &Range<usize>) -> Option<Vec<String>> {
        let chains = self.source.chains_in(value);
        let mut sent = chains.iter().filter(|chain| chain.tail == Tail::Path && self.tainted(&chain.tokens)).peekable();
        let only = sent.next()?;
        let is_of_the_request = only.path.len() > 3
            && only.path[0] == self.root()
            && only.path[1] == "req"
            && REQUEST_INPUTS.contains(&only.path[2].as_str());
        (sent.peek().is_none() && is_of_the_request).then(|| only.path.clone())
    }

    /// The comparisons of something of a row with an id of the person : the name of the row, where it is compared, and whether
    /// the two are the same when it holds. `myIds.includes(row._id)` too.
    fn comparisons_with_the_person(&self) -> Vec<WithThePerson> {
        let mut found = Vec::new();
        let with = |value: &Range<usize>, test: usize, is_equal: bool| {
            let holder = self.holder_in(value)?;
            // `item.id` of `for (const item of g.req.body.items)`
            let value = self.source.skip_casts(value);
            let chains = self.source.chains_in(&value);
            let of_it = chains.iter().find(|chain| norm(&self.source.tokens[chain.tokens.start].text) == holder);
            let part = of_it.filter(|chain| chain.tokens.len() > 1 && self.sends_a_text(&chain.tokens, &[]));
            let sent = part.map(|chain| chain.path.clone());
            Some(WithThePerson { holder, sent, test, is_equal })
        };
        for at in self.what_may_run().into_iter().flatten() {
            let Some(compared) = self.compared_at(at) else { continue };
            for (mine, other) in [(&compared.left, &compared.right), (&compared.right, &compared.left)] {
                // (`const userId = body.userId || me;` : whom the caller names may be the person.)
                if self.is_an_id_of_the_person(mine)
                    && (!self.is_about_the_person(other) || (self.tainted(other) && !self.tainted(mine)))
                {
                    found.extend(with(other, at, compared.is_equal));
                }
            }
        }
        for call in &self.calls {
            // `row.userId.equals(me)` of Java and of the ids of MongoDB.
            if call.method == "equals" && call.args.len() == 1 {
                let of = call.tokens.start..call.args[0].start;
                for (mine, other) in [(&call.args[0], &of), (&of, &call.args[0])] {
                    if self.is_an_id_of_the_person(mine) && !self.is_about_the_person(other) {
                        found.extend(with(other, call.tokens.start, true));
                    }
                }
            }
            if ["includes", "contains", "has"].contains(&call.method.as_str())
                && let [argument] = call.args.as_slice()
                && self.is_about_the_person(&(call.tokens.start..argument.start))
                && !self.is_about_the_person(argument)
            {
                found.extend(with(argument, call.tokens.start, true));
            }
        }
        found
    }

    /// What a part says which has a comparison in a function it is given : `rows.every((one) => one.userId === me)` says it of
    /// each row, `rows.some((one) => one.userId !== me)` its opposite. One of them says nothing about the others.
    fn says_of_each(&self, part: &Range<usize>, test: usize, is_equal: bool) -> Option<bool> {
        let of_a_list = self.calls.iter().filter(|call| {
            part.start <= call.tokens.start
                && call.tokens.end <= part.end
                && call.args.iter().any(|arg| arg.contains(&test))
        });
        for call in of_a_list {
            match call.method.as_str() {
                "every" | "all" | "allmatch" => return is_equal.then_some(true),
                "some" | "any" | "anymatch" => return (!is_equal).then_some(false),
                _ => {}
            }
        }
        Some(is_equal)
    }

    /// The names which are given the rows a filter keeps, by the comparison at `test`, and where that is.
    fn kept_by_a_filter(&self, test: usize) -> Option<(Vec<String>, usize)> {
        let call = self.calls.iter().find(|call| {
            ["filter", "find"].contains(&call.method.as_str())
                && !call.path.iter().any(|part| part == "db")
                && call.args.iter().any(|arg| arg.contains(&test))
        })?;
        // Every condition of the filter has to say it : `one.userId === me || one.isPublic` keeps others.
        let argument = call.args.iter().find(|arg| arg.contains(&test))?;
        if argument.clone().any(|at| self.source.is_punct(at, "||") || self.source.tokens[at].is_name("or")) {
            return None;
        }
        let assignment = self.assignments.iter().find(|assignment| assignment.value.contains(&call.tokens.start))?;
        let names = self.source.names_given(assignment);
        (!names.is_empty()).then_some((names, assignment.value.start))
    }

    /// Whether a value is an id of the person, of a row of their own, or worked out from one : not something many share.
    fn is_an_id_of_the_person(&self, value: &Range<usize>) -> bool {
        self.is_about_the_person(value)
            && !self.source.chains_in(value).iter().any(|chain| {
                chain.written.len() > 1
                    && chain.written.last().is_some_and(|last| {
                        let last = norm(last);
                        SHARED_BY_MANY.iter().any(|word| last.ends_with(word)) && !last.ends_with("id")
                    })
            })
    }

    /// The name of the row a value is taken from : `license` of `String(license.userId?._id || license.userId)`.
    fn holder_in(&self, value: &Range<usize>) -> Option<String> {
        let tokens = &self.source.tokens;
        // (`(string)order["userId"]` : not the type.)
        let value = self.source.skip_casts(value);
        self.source.chains_in(&value).into_iter().find_map(|chain| {
            let first = &tokens[chain.tokens.start];
            let name = norm(&first.text);
            let is_local = first.kind == Kind::Ident
                && name != self.root()
                && !first.text.starts_with(char::is_uppercase)
                && !matches!(&chain.tail, Tail::Call { .. } if chain.path.is_empty());
            // `shop` of `about.shop.userId`, with `about = { shop, orderId: g.req.body.orderId }`.
            let in_an_object = (is_local && self.is_made_here(&name)).then_some(&chain).and_then(|chain| {
                let under = self.under(chain)?;
                let [only] = under.held.as_slice() else { return None };
                let of_it = only.of.as_ref().map(|(name, _)| name.clone());
                of_it.or_else(|| self.holder_in(&only.value))
            });
            in_an_object.or_else(|| is_local.then(|| self.source.element_at(chain.tokens.start).unwrap_or(name)))
        })
    }

    /// A row under the names it has : the one it is compared under, and the ones that was taken from.
    fn row_under_its_names(&self, holder: &str, behind: Vec<Range<usize>>) -> Own {
        let names = self.names_it_was_taken_from(holder);
        // What the row was found by : with it goes the id, `await Orders.update(g, body.orderId, …)`.
        let (mut names, mut ids) = (names, Vec::new());
        for id in self.ids_a_row_was_found_by(&names) {
            let Some(chain) = self.source.chain_at(id.start) else { continue };
            // (`item.id` is the id, and nothing else of `item`. What stands for some value of the request stands for others too.)
            let is_of_the_request = chain.path[0] == self.root();
            let is_the_only_one =
                !is_of_the_request || chain.path.get(2).is_some_and(|part| REQUEST_INPUTS.contains(&part.as_str()));
            if is_the_only_one && chain.path.len() > if is_of_the_request { 2 } else { 1 } {
                ids.push(chain.path.clone());
            }
            // A name of its own is the id as well, whatever it stands for : the parameter of a method.
            let name = norm(&self.source.tokens[id.start].text);
            if chain.tokens.len() == 1 && name != self.root() && !names.contains(&name) {
                names.push(name);
            }
        }
        let mut compared: Vec<String> = Vec::new();
        for name in &names {
            compared.extend(
                self.names_of_nothing_but(name).into_iter().filter(|name| !compared.contains(name)).collect::<Vec<_>>(),
            );
        }
        Own { holders: names.clone(), names, compared, ids, behind, is_of_the_person: true, ..Own::default() }
    }

    /// A name, and the names of the rows it was taken from : `owner` of `row[column]`, `license` of `for (… of licenses)`. One row
    /// of a list says nothing of the others : the list is only among them when each of its rows was asked for, or when it was
    /// read by an id and has no more than this one.
    fn names_it_was_taken_from(&self, name: &str) -> Vec<String> {
        let tokens = &self.source.tokens;
        let mut names = vec![name.to_owned()];
        let list_of_one = |element: &str| {
            let list = element.split(['[', '.']).next().unwrap_or(element).to_owned();
            (list != element && self.has_one_row_at_most(&list)).then_some(list)
        };
        names.extend(list_of_one(name));
        for _ in 0..3 {
            for assignment in &self.assignments {
                if !self.source.names_given(assignment).iter().any(|given| names.contains(given)) {
                    continue;
                }
                let value = self.source.skip_casts(&assignment.value);
                let values = match self.source.choice(&value) {
                    Some((yes, no)) => vec![yes, no],
                    None => vec![value],
                };
                for value in values {
                    let start = self.source.skip_casts(&value).start;
                    let Some(chain) = self.source.chain_at(start) else { continue };
                    let first = &tokens[start];
                    let from = norm(&first.text);
                    let is_local = from != self.root()
                        && first.kind == Kind::Ident
                        && !first.text.starts_with(char::is_uppercase)
                        && !is_a_no(first)
                        && !self.source.is_itself(&from);
                    if !is_local {
                        continue;
                    }
                    let element = self.source.element_at(start);
                    let is_one = element.is_some() || self.is_a_pattern_of_a_list(assignment);
                    // (The value of a callback is what its method is called on : `rows` of `rows.every((row) => …)`.)
                    let is_whole = !is_one && (chain.tail == Tail::Path || chain.tokens.end > value.end);
                    let is_a_part = matches!(
                        &chain.tail,
                        Tail::Call { method, .. } if !chain.path.is_empty() && TAKES_OUT_OF.contains(&method.as_str())
                    );
                    let mut taken: Vec<String> = Vec::new();
                    if is_whole || ((is_one || is_a_part) && self.has_one_row_at_most(&from)) {
                        taken.push(from.clone());
                    }
                    taken.extend(element);
                    if is_one && taken.is_empty() {
                        taken.push(format!("{from}[0]"));
                    }
                    names.extend(taken.into_iter().filter(|name| !names.contains(name)).collect::<Vec<_>>());
                }
            }
        }
        names
    }

    /// Whether the reads which give a list find one row at most : by its id.
    fn has_one_row_at_most(&self, list: &str) -> bool {
        let gives_it =
            |read: &Range<usize>| self.names_of_the_rows_of(std::slice::from_ref(read)).iter().any(|name| name == list);
        let mut reads =
            self.reads_with_whether_they_find_one().into_iter().filter(|(read, _)| gives_it(read)).peekable();
        reads.peek().is_some() && reads.all(|(_, is_one)| is_one)
    }

    /// The reads of the code and of the methods it calls, each with whether it finds one row at most : `getById`,
    /// `Orders.get(g, id)`, `Orders.find(g, { _id: id })`.
    fn reads_with_whether_they_find_one(&self) -> Vec<(Range<usize>, bool)> {
        let of_db = self
            .calls_of_db()
            .filter(|(_, method)| READS.contains(method))
            .map(|(call, method)| (call.tokens.clone(), self.finds_by_an_id(call, method)));
        let of_methods = self.ran.iter().filter(|ran| ran.followed.gives.is_a_row).map(|ran| {
            let args = self.calls.iter().find(|call| call.tokens == ran.tokens).map_or(&[][..], |call| &call.args);
            let mut filters =
                args.iter().filter_map(|argument| self.source.entries(&self.source.skip_casts(argument))).peekable();
            let is_one = match filters.peek() {
                Some(_) => filters.any(|entries| self.is_an_id(&entries)),
                None => ran.followed.gives.is_one_row,
            };
            (ran.tokens.clone(), is_one)
        });
        of_db.chain(of_methods).collect()
    }

    /// Whether what this code gives back is one row at most : read by its id, or taken out of a list.
    pub(super) fn gives_one_row(&self, returned: &[Range<usize>]) -> bool {
        let reads = self.reads_with_whether_they_find_one();
        let is_one = |value: &Range<usize>| {
            let value = self.source.skip_casts(value);
            let in_it: Vec<&(Range<usize>, bool)> =
                reads.iter().filter(|(read, _)| value.contains(&read.start)).collect();
            if !in_it.is_empty() {
                return in_it.iter().all(|(read, is_one)| *is_one || self.takes_one_of(read, &value));
            }
            let Some(name) = self.source.at(value.start).filter(|name| name.kind == Kind::Ident) else { return false };
            self.source.element_at(value.start).is_some()
                || self.names_it_was_taken_from(&norm(&name.text)).iter().any(|name| name.ends_with(']'))
                || self.has_one_row_at_most(&norm(&name.text))
        };
        !returned.is_empty() && returned.iter().all(is_one)
    }

    /// Whether a value is what a list has which ends before `end`, or some of it, whoever says which : `(await Shops.find(g, …))
    /// .find((one) => one.key === g.req.body.key)`, `rows[g.req.body.at]`.
    fn takes_out_of(&self, end: usize, value: &Range<usize>) -> bool {
        let tokens = &self.source.tokens;
        let mut at = self.source.significant(end);
        loop {
            while value.contains(&at) && [")", "!", "?", "!!"].iter().any(|punct| self.source.is_punct(at, punct)) {
                at = self.source.significant(at + 1);
            }
            if at >= value.end {
                return true;
            }
            let open = if self.source.is_punct(at, "[") {
                at
            } else {
                let is_linked = super::super::reader::is_link(&tokens[at]);
                let method = tokens.get(at + 1).filter(|word| is_linked && word.kind == Kind::Ident);
                if !method.is_some_and(|word| TAKES_OUT_OF.contains(&norm(&word.text).as_str())) {
                    return false;
                }
                at + 2
            };
            if !(self.source.is_punct(open, "(") || self.source.is_punct(open, "[")) {
                return false;
            }
            at = self.source.significant(self.source.closing(open) + 1);
        }
    }

    /// Whether a value takes one of the rows a read gives : `(await g.sys.db.query(…))[0]`, `Orders.find(g, …).first()`.
    fn takes_one_of(&self, read: &Range<usize>, value: &Range<usize>) -> bool {
        let mut after = self.source.significant(read.end);
        while value.contains(&after) && [")", "!", "?", "!!"].iter().any(|punct| self.source.is_punct(after, punct)) {
            after += 1;
        }
        let word = if self.source.is_punct(after, "[") {
            return value.contains(&after);
        } else {
            self.source.at(after + 1).filter(|_| value.contains(&after))
        };
        word.is_some_and(|word| word.kind == Kind::Ident && TAKES_ONE_OF.contains(&norm(&word.text).as_str()))
    }

    /// Whether a read of the database asks for one id : `getById`, `find: { _id: id }`.
    pub(super) fn finds_by_an_id(&self, call: &Call, method: &str) -> bool {
        let range = self.call_with_builders(call);
        BY_ID.contains(&method)
            || self.value_of_key(&range, "find").is_some_and(|find| {
                self.source.entries(&self.source.skip_casts(&find)).is_some_and(|entries| self.is_an_id(&entries))
            })
    }

    /// Whether a filter asks for one id, whatever else it says. Not for a list of them.
    fn is_an_id(&self, entries: &[Entry]) -> bool {
        entries.iter().any(|entry| {
            let value = self.source.skip_casts(&entry.value);
            entry.key.as_deref().is_some_and(|key| self.is_the_key_of_a_table(key))
                && self.source.entries(&value).is_none()
        })
    }

    /// Whether a column is the one rows are found by : `_id`, `id`, or the primary key of a table of the account.
    pub(super) fn is_the_key_of_a_table(&self, column: &str) -> bool {
        let column = norm(column);
        let is_it = |table: &Table| table.primary_key.as_deref().is_some_and(|key| norm(key) == column);
        column == "id" || self.context.tables.iter().any(is_it)
    }

    /// The ids the rows under some names were read by, each where it stands in the call : `body.orderId` of
    /// `Orders.getById(g, String(body.orderId))`, `ids` of `find: { _id: { $in: ids } }`. Only what can be told : a method
    /// which is given two things of the request may have found the row by either.
    fn ids_a_row_was_found_by(&self, names: &[String]) -> Vec<Range<usize>> {
        let gives_one = |call: &Range<usize>| {
            let given = self.names_of_the_rows_of(std::slice::from_ref(call));
            given.iter().any(|name| names.contains(name))
        };
        // Found by a list of ids, they are the ids of these rows only when each of them was asked for.
        let gives_all = |call: &Range<usize>| {
            self.assignments.iter().any(|assignment| {
                assignment.value.start <= call.start
                    && call.end <= assignment.value.end + 1
                    && !self.is_a_pattern_of_a_list(assignment)
                    && !self.takes_one_of(call, &assignment.value)
                    && self.source.names_given(assignment).iter().any(|name| names.contains(name))
            })
        };
        let mut found = Vec::new();
        for (call, method) in self.calls_of_db().filter(|(_, method)| READS.contains(method)) {
            if !gives_one(&call.tokens) {
                continue;
            }
            let range = self.call_with_builders(call);
            let by_id = if BY_ID.contains(&method) {
                self.value_of_key(&range, "id")
            } else {
                self.value_of_key(&range, "find").and_then(|find| {
                    let entries = self.source.entries(&self.source.skip_casts(&find))?;
                    let is_the_key =
                        |entry: &&Entry| entry.key.as_deref().is_some_and(|key| self.is_the_key_of_a_table(key));
                    let value = entries.iter().find(is_the_key).map(|entry| entry.value.clone())?;
                    let is_one = self.source.entries(&self.source.skip_casts(&value)).is_none();
                    (is_one || gives_all(&call.tokens)).then_some(value)
                })
            };
            found.extend(by_id);
        }
        for ran in self.ran.iter().filter(|ran| ran.followed.gives.is_a_row && gives_one(&ran.tokens)) {
            let Some(call) = self.calls.iter().find(|call| call.tokens == ran.tokens) else { continue };
            let mut given = call.args.iter().filter(|argument| self.is_handed_to_the_code(argument));
            if let (Some(only), None) = (given.next(), given.next()) {
                found.push(only.clone());
            }
        }
        // In each, the one name or path of the request which stands there, or the one parameter of the method.
        found
            .into_iter()
            .filter_map(|value| {
                let mut chains = self
                    .source
                    .chains_in(&value)
                    .into_iter()
                    .filter(|chain| chain.tail == Tail::Path && self.is_handed_to_the_code(&chain.tokens));
                let only = chains.next()?.tokens.clone();
                chains.next().is_none().then_some(only)
            })
            .collect()
    }

    /// Whether a value comes from outside of the code : from the request, or from who calls the method which is read. A method says
    /// of what it is given whether that is the person's, whoever chose it (`assertShop(g, order.shopId)`).
    fn is_handed_to_the_code(&self, value: &Range<usize>) -> bool {
        let is_a_parameter = |chain: &Chain| {
            let first = norm(&self.source.tokens[chain.tokens.start].text);
            first != self.root() && self.part.parameters.iter().flatten().any(|name| *name == first)
        };
        self.tainted(value) || self.source.chains_in(value).iter().any(|chain| is_a_parameter(chain))
    }

    /// The tokens a parameter of a method gets at a call.
    fn argument_of(&self, ran: &Ran, parameter: usize) -> Option<Range<usize>> {
        let call = self.calls.iter().find(|call| call.tokens == ran.tokens)?;
        call.args.get(parameter).cloned()
    }

    // --------------------------------------------------------------------------- what a method assures its caller of

    /// Where the code which is read comes to its end without a refusal : its `return`s, and its end (an empty range) when it gets
    /// there. None for one which can not be told.
    fn exits(&self) -> Vec<Range<usize>> {
        let within = &self.part.within;
        if self.part.is_value || within.is_empty() {
            return Vec::new();
        }
        let tokens = &self.source.tokens;
        let mut found: Vec<Range<usize>> = within
            .clone()
            .filter(|at| tokens[*at].is_name("return") && !self.never_runs(*at) && !self.is_in_a_function_inside(*at))
            .map(|at| at..self.source.statement_end(at))
            .collect();
        if !self.never_ends && !self.leaves(within) {
            found.push(within.end..within.end);
        }
        found
    }

    /// Whether the code only comes to an exit behind one of the places, or by a call which refuses in their stead
    /// (`return AccessUtils.assertRoot(g);`).
    fn is_let_out(&self, exit: &Range<usize>, places: &[Range<usize>], refuses: &dyn Fn(&Ran) -> bool) -> bool {
        let is_at_the_end = exit.start == self.part.within.end;
        self.runs_behind(exit.start, places)
            || (is_at_the_end && places.iter().any(|place| place.end == exit.start && place.start <= exit.start))
            || self.ran.iter().any(|ran| exit.contains(&ran.tokens.start) && refuses(ran))
    }

    /// Whether what stands at `at` is in a function the code which is read makes : `rows.map((row) => { return row.id; })`.
    fn is_in_a_function_inside(&self, at: usize) -> bool {
        self.is_in_a_function_of(at, &self.part.within)
    }

    /// Whether what stands at `at` is in a function which is made inside a body.
    pub(super) fn is_in_a_function_of(&self, at: usize, body: &Range<usize>) -> bool {
        let tokens = &self.source.tokens;
        let mut depth = tokens[at].depth;
        (body.start..at).rev().any(|before| {
            if tokens[before].depth >= depth {
                return false;
            }
            depth = tokens[before].depth;
            tokens[before].is("{")
                && self.source.significant_before(before).is_some_and(|word| {
                    tokens[word].is("=>")
                        || tokens[word].is("->")
                        || tokens[word].is("|")
                        || (tokens[word].is(")") && self.is_the_end_of_parameters(word))
                })
        })
    }

    /// Whether the `)` at `close` ends the parameters of a function without a name : `function (row) {`, `func(row any) {`.
    fn is_the_end_of_parameters(&self, close: usize) -> bool {
        let tokens = &self.source.tokens;
        let open = (self.part.within.start..close)
            .rev()
            .find(|at| tokens[*at].depth == tokens[close].depth && tokens[*at].is("("));
        open.and_then(|open| self.source.significant_before(open))
            .is_some_and(|word| ["function", "func", "fn", "fun"].iter().any(|name| tokens[word].is_name(name)))
    }

    /// Whether only persons with a right get through this method : `assertRoot(g)`.
    pub(super) fn refuses_others(&self) -> bool {
        let exits = self.exits();
        let refuses = |ran: &Ran| ran.followed.gives.refuses_others;
        !exits.is_empty() && exits.iter().all(|exit| self.is_let_out(exit, &self.guarded, &refuses))
    }

    /// The parameters which are rows of the person's own once this method is through, or ids of one : `assertOwner(g, row)`. A
    /// person with a right gets through with any.
    pub(super) fn own_parameters(&self) -> Vec<usize> {
        let exits = self.exits();
        if exits.is_empty() || !self.own.iter().any(|row| row.is_of_the_person) {
            return Vec::new();
        }
        let is_own = |name: &String| {
            let mut places: Vec<Range<usize>> = self.guarded.clone();
            let rows = self.own.iter().filter(|row| row.is_of_the_person && row.holders.contains(name));
            places.extend(rows.flat_map(|row| row.behind.iter().cloned()));
            let refuses = |ran: &Ran| {
                let gives = &ran.followed.gives;
                gives.refuses_others
                    || gives.own_parameters.iter().any(|at| {
                        self.argument_of(ran, *at).and_then(|argument| self.holder_in(&argument)).is_some_and(
                            |holder| holder == *name || self.names_it_was_taken_from(&holder).contains(name),
                        )
                    })
            };
            exits.iter().all(|exit| self.is_let_out(exit, &places, &refuses))
        };
        let named = self.part.parameters.iter().enumerate();
        named.filter(|(_, name)| name.as_ref().is_some_and(is_own)).map(|(at, _)| at).collect()
    }

    /// Whether what this method gives back is true only for a person with a right : `isRoot(g)`.
    pub(super) fn tells_a_right(&self, returned: &[Range<usize>]) -> bool {
        !returned.is_empty()
            && returned.iter().all(|value| self.lets_on(value, true, &|part| self.says_a_right(part), 0))
    }

    /// The parameters which are rows of the person's own when what this method gives back is true : `isOwner(g, row)`.
    pub(super) fn tells_own(&self, returned: &[Range<usize>]) -> Vec<usize> {
        if returned.is_empty() {
            return Vec::new();
        }
        let mut found = Vec::new();
        for WithThePerson { holder, sent, test, is_equal } in self.comparisons_with_the_person() {
            let says = |part: &Range<usize>| {
                if part.contains(&test) { self.says_of_each(part, test, is_equal) } else { self.says_a_right(part) }
            };
            if sent.is_some() {
                continue;
            }
            if !returned.iter().all(|value| self.lets_on(value, true, &says, 0)) {
                continue;
            }
            let names = self.names_it_was_taken_from(&holder);
            for (at, name) in self.part.parameters.iter().enumerate() {
                if name.as_ref().is_some_and(|name| names.contains(name)) && !found.contains(&at) {
                    found.push(at);
                }
            }
        }
        found
    }

    // -------------------------------------------------------------------------------------------- blocks and branches

    /// The branch of the condition of an `if` at `at`, and the one of its `else`.
    pub(super) fn branches_of(&self, at: usize, condition: &Range<usize>) -> (Range<usize>, Option<Range<usize>>) {
        let tokens = &self.source.tokens;
        let start = self.source.significant(condition.end);
        let start = if tokens.get(start).is_some_and(|close| close.is(")")) { start + 1 } else { start };
        let branch = self.block_at(start);
        let mut after = self.source.significant(branch.end);
        while tokens.get(after).is_some_and(|token| (token.is("}") && after == branch.end) || token.is(";")) {
            after = self.source.significant(after + 1);
        }
        let other =
            tokens.get(after).filter(|word| word.is_name("else") && word.depth == tokens[at].depth).and_then(|_| {
                let next = self.source.at(self.source.significant(after + 1))?;
                (!next.is_name("if")).then(|| self.block_at(after + 1))
            });
        (branch, other)
    }

    /// The block from `from` on : in braces, or one statement.
    fn block_at(&self, from: usize) -> Range<usize> {
        let tokens = &self.source.tokens;
        let start = self.source.significant(from);
        let Some(first) = tokens.get(start) else { return start..start };
        if first.is("{") {
            return start + 1..self.source.closing(start);
        }
        start..self.source.statement_end(start)
    }

    /// Whether a branch goes no further : one of its own statements returns, throws, or ends the loop, or calls what does nothing
    /// but throw (`this.refuse(g, 401, '…');`).
    pub(super) fn leaves(&self, branch: &Range<usize>) -> bool {
        self.leaves_by(branch, &LEAVES) || self.calls_what_only_throws(branch)
    }

    /// Whether one of the statements of a branch is the call of a method which never comes back.
    fn calls_what_only_throws(&self, branch: &Range<usize>) -> bool {
        let first = self.source.significant(branch.start);
        let Some(depth) = self.source.at(first).map(|first| first.depth).filter(|_| branch.contains(&first)) else {
            return false;
        };
        let is_its_own_statement = |start: usize| {
            branch.contains(&start) && self.source.tokens[start].depth == depth && {
                let mut from = self.source.significant(self.source.statement_start(start));
                if self.source.tokens[from].is_name("await") {
                    from += 1;
                }
                start == first || from == start || (start == first + 1 && self.source.tokens[first].is_name("await"))
            }
        };
        let of_classes = self.ran.iter().filter(|ran| ran.followed.gives.only_throws).map(|ran| ran.tokens.start);
        // The functions of the code itself : `function refuse(g, message) { g.res.statusCode = 401; throw new Error(message); }`
        let of_itself = self.calls.iter().filter(|call| call.path.is_empty() && branch.contains(&call.tokens.start));
        let of_itself = of_itself.filter(|call| {
            let is_it =
                |function: &&Method| norm(&function.name) == call.method && !function.body.contains(&call.tokens.start);
            self.source.methods().iter().find(is_it).is_some_and(|function| self.only_throws_in(&function.body))
        });
        of_classes.chain(of_itself.map(|call| call.tokens.start)).any(is_its_own_statement)
    }

    /// Whether a branch does nothing but refuse : it throws.
    pub(super) fn only_refuses(&self, branch: &Range<usize>) -> bool {
        self.leaves_by(branch, &THROWS) || self.calls_what_only_throws(branch)
    }

    /// Whether a body never comes back : it has no `return`, and throws in one of its own statements.
    fn only_throws_in(&self, body: &Range<usize>) -> bool {
        !body.is_empty()
            && self.leaves_by(body, &THROWS)
            && !body.clone().any(|at| self.source.tokens[at].is_name("return") && !self.is_in_a_function_of(at, body))
    }

    /// Whether the method which is read never comes back : `refuse(g, 401, '…')`, which throws whatever it is given.
    pub(super) fn only_throws(&self) -> bool {
        let within = &self.part.within;
        // (`if (!shop._id) throw …;` for an object without an id)
        let never_gets_out = || self.never_ends && !within.is_empty() && self.exits().is_empty();
        !self.part.is_value
            && (never_gets_out()
                || self.only_throws_in(within)
                || (self.calls_what_only_throws(within)
                    && !within
                        .clone()
                        .any(|at| self.source.tokens[at].is_name("return") && !self.is_in_a_function_inside(at))))
    }

    /// Whether a branch ends one round of a loop, and the loop goes on with the next one or ends.
    fn ends_a_round(&self, branch: &Range<usize>) -> bool {
        self.leaves_by(branch, &ENDS_A_ROUND)
    }

    fn leaves_by(&self, branch: &Range<usize>, words: &[&str]) -> bool {
        let tokens = &self.source.tokens;
        let first = self.source.significant(branch.start);
        let Some(depth) = tokens.get(first).map(|first| first.depth).filter(|_| branch.contains(&first)) else {
            return false;
        };
        (first..branch.end).any(|at| {
            tokens[at].depth == depth
                && words.iter().any(|word| tokens[at].is_name(word))
                // (`if (…) return;` : the statement starts with the `if`.)
                && (at == first || self.source.significant(self.source.statement_start(at)) == at)
        })
    }

    /// What runs once a call which throws for everybody else has come back : the rest of its statement and of its block. Nothing,
    /// when the code also goes on without the call : `if (g.req.body.check) Access.assertAdmin(g);`, `isStrict &&
    /// Access.assertAdmin(g);`, `const check = () => Access.assertAdmin(g);`.
    pub(super) fn rest_after_a_call(&self, call: &Range<usize>) -> Vec<Range<usize>> {
        const GOES_ON_WITHOUT: [&str; 7] = ["&&", "||", "??", "?", "?:", "=>", "->"];
        let at = call.start;
        let tokens = &self.source.tokens;
        let statement = self.source.statement_of(at);
        let first = &tokens[self.source.significant(statement.start)];
        let is_a_branch = first.is_name("else") || CONDITIONS.iter().any(|word| first.is_name(word));
        let is_left_out = (statement.start.max(self.part.within.start)..at).any(|before| {
            let token = &tokens[before];
            token.depth == tokens[at].depth
                && (GOES_ON_WITHOUT.iter().any(|sign| token.is(sign)) || token.is_name("and") || token.is_name("or"))
        });
        if is_a_branch || is_left_out {
            return Vec::new();
        }
        let mut found = self.rest_after(statement.start, statement.end, true);
        // `return { ...await Access.shop(g, order.shopId), order };`
        found.push(call.end.min(statement.end)..statement.end);
        found
    }

    /// What runs after a statement at `at` which ends at `end`, and leaves in every other case : the rest of its block. After a
    /// `try` around it, too, whose `catch` goes no further, and after a loop which asked it of each row (`of_each` : what
    /// leaves is the code, not the round).
    pub(super) fn rest_after(&self, at: usize, end: usize, of_each: bool) -> Vec<Range<usize>> {
        let tokens = &self.source.tokens;
        let within = self.part.within.end.min(tokens.len());
        let depth = tokens[at].depth;
        let open = (self.part.within.start..at).rev().find(|before| tokens[*before].depth < depth);
        let close = (at..within).find(|after| tokens[*after].depth < depth).unwrap_or(within);
        let opener = open.and_then(|open| self.source.significant_before(open));
        let mut found = just(end.min(close)..close);
        let Some(opener) = opener else { return found };
        // `for (const row of rows) { if (row.userId !== me) throw …; }`
        if of_each && let Some(head) = self.loop_of(opener) {
            found.extend(self.rest_after(head, self.source.significant(close + 1).min(within), of_each));
            return found;
        }
        // `rows.forEach((row) => { if (row.userId !== me) throw …; });` : what is thrown there ends the code around it as well.
        if of_each && let Some(call) = self.calls_for_each(opener).filter(|_| self.throws(&(at..end))) {
            let start = self.start_of_the_whole_statement(call);
            found.extend(self.rest_after(start, self.source.statement_end(start), of_each));
            return found;
        }
        if !tokens[opener].is_name("try") {
            return found;
        }
        let mut catches = self.source.significant(close);
        if tokens.get(catches).is_some_and(|close| close.is("}")) {
            catches = self.source.significant(catches + 1);
        }
        let is_caught = tokens.get(catches).is_some_and(|word| word.is_name("catch") || word.is_name("except"));
        if !is_caught {
            return found;
        }
        let depth = tokens[opener].depth;
        let block = (catches + 1..within).find(|open| tokens[*open].is("{") && tokens[*open].depth == depth);
        if let Some(block) = block.map(|open| self.block_at(open)).filter(|block| self.leaves(block)) {
            found.extend(self.rest_after(opener, block.end, of_each));
        }
        found
    }

    /// The call of a method which calls the function whose arrow is at `arrow` for each row : `rows.forEach((row) => {`. One which
    /// waits for all of them, when the function is waited for.
    fn calls_for_each(&self, arrow: usize) -> Option<usize> {
        if !self.source.is_punct(arrow, "=>") && !self.source.is_punct(arrow, "->") {
            return None;
        }
        let call = self.calls.iter().find(|call| {
            CALLS_FOR_EACH.contains(&call.method.as_str()) && call.args.iter().any(|argument| argument.contains(&arrow))
        })?;
        let is_later = self.source.tokens[call.args.first()?.clone()].iter().any(|token| token.is_name("async"));
        // (`await Promise.all(rows.map(async (row) => {`)
        let statement = self.start_of_the_whole_statement(call.tokens.start)..call.tokens.start;
        let waits = self.source.tokens[statement].iter().any(|token| token.is_name("await"));
        (!is_later || (waits && call.method == "map")).then_some(call.tokens.start)
    }

    /// Where the statement starts which has what stands at `at` in its brackets : `await` of `await Promise.all(rows.map(…))`.
    fn start_of_the_whole_statement(&self, at: usize) -> usize {
        let mut start = self.source.statement_start(at);
        while let Some(open) =
            start.checked_sub(1).filter(|open| self.source.is_punct(*open, "(") || self.source.is_punct(*open, "["))
        {
            start = self.source.statement_start(open);
        }
        start
    }

    /// Whether a statement throws, and does not only return.
    fn throws(&self, statement: &Range<usize>) -> bool {
        let tokens = &self.source.tokens[statement.clone()];
        let throws = ["throw", "raise", "panic"];
        tokens.iter().any(|token| throws.iter().any(|word| token.is_name(word)))
            && !tokens.iter().any(|token| token.is_name("return"))
    }

    /// The `for` a block belongs to, by the last token before the block : `for (const row of rows) {`, `for row in rows:`.
    fn loop_of(&self, opener: usize) -> Option<usize> {
        let tokens = &self.source.tokens;
        let is_a_loop = |at: usize| tokens[at].is_name("for") || tokens[at].is_name("foreach");
        if is_a_loop(opener) {
            return Some(opener);
        }
        let head = if tokens[opener].is(")") {
            let open = (self.part.within.start..opener)
                .rev()
                .find(|at| tokens[*at].depth == tokens[opener].depth && tokens[*at].is("("))?;
            self.source.significant_before(open)?
        } else {
            self.source.significant(self.source.statement_start(opener))
        };
        is_a_loop(head).then_some(head)
    }
}

/// Whether a name stands for one row of a list : `rows[0]` of `rows`.
fn is_an_element_of(element: &str, list: &str) -> bool {
    element.strip_prefix(list).is_some_and(|rest| rest.starts_with(['[', '.']))
}

fn is_a_no(value: &Token) -> bool {
    NOTHING.contains(&value.text.as_str()) || ["false", "False", "FALSE", "0"].contains(&value.text.as_str())
}

fn is_a_yes(value: &Token) -> bool {
    ["true", "True", "TRUE", "1"].contains(&value.text.as_str())
}
