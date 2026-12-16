//! Whatever a caller sends (filters, updates, projections, sorts, pipelines and indexes from outside, through the
//! routes of the models), the crate answers or refuses : it never panics. Inputs made at random with a fixed seed,
//! most of them nonsense : operators in wrong places, wrong types of arguments, deep nesting, odd names.
//!
//! The crate recurses once per level of a filter or an expression : the embedded store runs it on threads of its
//! own with a stack of [`STACK`] (an unoptimized build needs about 20 KB a level). The tests run on such threads.

#![allow(clippy::expect_used, clippy::unwrap_used, missing_docs)]

use am_docdb::expr::Variables;
use am_docdb::keys::IndexSpec;
use am_docdb::pipeline::{NoSource, Pipeline};
use am_docdb::projection::{Kind, Projection};
use am_docdb::update::{Context, Modifications, Update, Upsert};
use am_docdb::{Filter, Sort};
use bson::{Bson, Document, doc};

struct Chance(u64);

impl Chance {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, bound: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(bound.max(1)).unwrap()).unwrap()
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

/// Names of operators, of every kind, in every place.
const NAMES: &[&str] = &[
    "a",
    "b",
    "a.b",
    "a.0",
    "l",
    "l.x",
    "$and",
    "$or",
    "$nor",
    "$not",
    "$eq",
    "$ne",
    "$gt",
    "$gte",
    "$lt",
    "$lte",
    "$in",
    "$nin",
    "$exists",
    "$type",
    "$regex",
    "$options",
    "$size",
    "$all",
    "$elemMatch",
    "$mod",
    "$expr",
    "$set",
    "$unset",
    "$inc",
    "$push",
    "$each",
    "$slice",
    "$sort",
    "$position",
    "$addToSet",
    "$pull",
    "$pop",
    "$rename",
    "$min",
    "$max",
    "$mul",
    "$bit",
    "and",
    "$add",
    "$subtract",
    "$divide",
    "$cond",
    "$ifNull",
    "$concat",
    "$substr",
    "$toLong",
    "$toString",
    "$dateToString",
    "$map",
    "$filter",
    "$reduce",
    "$let",
    "$switch",
    "$literal",
    "$match",
    "$group",
    "$project",
    "$addFields",
    "$unwind",
    "$lookup",
    "$facet",
    "$count",
    "$limit",
    "$skip",
    "$sortByCount",
    "$replaceRoot",
    "$unionWith",
    "_id",
    "",
    "$",
    "$$ROOT",
    "x.$",
    "$[]",
    "a..b",
    "$where",
    "$text",
    "$graphLookup",
    "key",
    "unique",
    "partialFilterExpression",
    "expireAfterSeconds",
    "input",
    "as",
    "in",
    "vars",
    "if",
    "then",
    "else",
    "branches",
    "date",
    "format",
    "timezone",
    "path",
    "from",
];

fn value(chance: &mut Chance, depth: usize) -> Bson {
    if depth > 6 {
        return Bson::Int32(1);
    }
    match chance.below(16) {
        0 => Bson::Int32(*chance.pick(&[0, 1, -1, 2, i32::MAX, i32::MIN])),
        1 => Bson::Int64(*chance.pick(&[0, 1, -1, i64::MAX, i64::MIN])),
        2 => Bson::Double(*chance.pick(&[0.0, -0.0, 1.5, f64::NAN, f64::INFINITY, -1e308, 1e-320])),
        3 => Bson::String((*chance.pick(NAMES)).to_owned()),
        4 => Bson::String(
            (*chance.pick(&["^a", "(", "[", "\\", "a{2,1}", "(?i)x", "\0", "é", "$x", "%Y-%m", "%", "%Q"])).to_owned(),
        ),
        5 => Bson::Boolean(chance.below(2) == 0),
        6 => Bson::Null,
        7 => Bson::Undefined,
        8 => Bson::DateTime(bson::DateTime::from_millis(*chance.pick(&[0, i64::MAX, i64::MIN, -1]))),
        9 => Bson::Decimal128(chance.pick(&["NaN", "1E+6000", "-1E-6000", "1"]).parse().unwrap()),
        10 => {
            if chance.below(2) == 0 {
                Bson::MinKey
            } else {
                Bson::MaxKey
            }
        }
        11..=12 => Bson::Array((0..chance.below(4)).map(|_| value(chance, depth + 1)).collect()),
        _ => Bson::Document(document(chance, depth + 1)),
    }
}

fn document(chance: &mut Chance, depth: usize) -> Document {
    let mut out = Document::new();
    for _ in 0..chance.below(4) {
        out.insert(*chance.pick(NAMES), value(chance, depth + 1));
    }
    out
}

/// The stack of the threads of the embedded store (`am-internal-db`).
const STACK: usize = 32 * 1024 * 1024;

/// Runs a test on a thread with the stack of the threads of the store.
fn on_store_thread(work: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new().stack_size(STACK).spawn(work).expect("a thread").join().expect("no panic");
}

#[test]
fn nothing_a_caller_sends_makes_the_crate_panic() {
    on_store_thread(random_inputs);
}

fn random_inputs() {
    let mut chance = Chance(0xdead_beef_cafe);
    let documents: Vec<Document> = (0..40).map(|_| document(&mut chance, 1)).collect();
    let context = Context { now: bson::DateTime::from_millis(0), positional: None };
    let variables = Variables::at(bson::DateTime::from_millis(0));
    for _ in 0..20_000 {
        let input = document(&mut chance, 0);
        let target = &documents[chance.below(documents.len())];
        if let Ok(filter) = Filter::parse(&input) {
            let _ = filter.matches(target);
        }
        if let Ok(update) = Update::parse(&Modifications::Document(input.clone())) {
            let _ = update.apply(target, &context, false);
            let _ = Upsert::document(target, &update, &context, || Bson::Int32(0));
        }
        if let Ok(update) = Update::replacement(&input) {
            let _ = update.apply(target, &context, false);
        }
        if let Ok(projection) = Projection::parse(&input, Kind::Find) {
            let _ = projection.apply(target, &variables);
        }
        if let Ok(sort) = Sort::parse(&input) {
            let mut sorted = documents.clone();
            let _ = sort.sort(&mut sorted);
        }
        let stages: Vec<Document> = (0..chance.below(3)).map(|_| document(&mut chance, 0)).collect();
        if let Ok(pipeline) = Pipeline::parse(&stages) {
            let _ = pipeline.run(documents.clone(), &NoSource, &variables);
        }
        if let Ok(update) = Update::parse(&Modifications::Pipeline(stages)) {
            let _ = update.apply(target, &context, false);
        }
        if let Ok(spec) = IndexSpec::parse(&input) {
            let _ = spec.keys_of(target);
        }
        let expression = value(&mut chance, 0);
        if let Ok(parsed) = am_docdb::expr::parse(&expression) {
            let _ = parsed.evaluate(&Bson::Document(target.clone()), &variables);
        }
        let _ = am_docdb::regex::Regex::new(input.keys().next().map_or("", String::as_str), "imsx");
    }
}

/// Deep nesting is refused, not followed until the stack ends (BSON allows documents 200 levels deep ; MongoDB
/// refuses filters deeper than 100).
#[test]
fn deep_nesting_is_refused() {
    on_store_thread(deep_nesting);
}

fn deep_nesting() {
    let mut deep = doc! { "a": 1 };
    for _ in 0..250 {
        deep = doc! { "$and": [deep] };
    }
    assert!(Filter::parse(&deep).is_err());
    let mut deep_expression = Bson::Int32(1);
    for _ in 0..250 {
        deep_expression = Bson::Document(doc! { "$abs": deep_expression });
    }
    assert!(am_docdb::expr::parse(&deep_expression).is_err());
}
