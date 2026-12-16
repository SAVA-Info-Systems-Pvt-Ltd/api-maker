//! Records the vectors of `tests/data/vectors.bson` : questions made by a generator with a fixed seed (filters,
//! projections, sorts, updates, upserts, expressions, pipelines, keys of indexes, the order of values), each asked of
//! a real MongoDB, with what it answered.
//!
//! Runs only when `AM_DOCDB_RECORD` names a MongoDB (8.0, any server ; a scratch database `am_docdb_vectors` is
//! made and dropped) :
//!
//! ```text
//! AM_DOCDB_RECORD='mongodb://127.0.0.1:27117/?directConnection=true' \
//!   cargo test -p am-docdb --test record -- --nocapture
//! ```
//!
//! `tests/vectors.rs` then holds the crate to every answer.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::print_stdout,
    clippy::too_many_lines,
    clippy::approx_constant,
    clippy::needless_pass_by_value,
    missing_docs
)]

use std::io::Write as _;

use bson::oid::ObjectId;
use bson::spec::BinarySubtype;
use bson::{Binary, Bson, Decimal128, Document, Regex, Timestamp, bson, doc};

/// A generator of numbers with a fixed seed (xorshift64*).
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

    fn one_in(&mut self, odds: usize) -> bool {
        self.below(odds) == 0
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

fn regex(pattern: &str, options: &str) -> Bson {
    Bson::RegularExpression(Regex { pattern: pattern.try_into().unwrap(), options: options.try_into().unwrap() })
}

fn decimal(text: &str) -> Bson {
    Bson::Decimal128(text.parse::<Decimal128>().unwrap())
}

fn date(millis: i64) -> Bson {
    Bson::DateTime(bson::DateTime::from_millis(millis))
}

fn object_id(byte: u8) -> Bson {
    Bson::ObjectId(ObjectId::from_bytes([byte; 12]))
}

const STRINGS: &[&str] =
    &["", "a", "b", "ab", "abc", "A", "B", "Abc", "é", "z", "a\nb", "b\na", "10", "x y", "aaa", "ba", "Ab"];

thread_local! {
    /// Whether MinKey and MaxKey may be made : not in the documents of the corpus (MongoDB 8.0 writes them as
    /// `{ "": MaxKey }` when they are the key of a `$group`, a quirk no store should copy), yes in filters.
    static KEYS_ALLOWED: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

fn scalar(chance: &mut Chance) -> Bson {
    match chance.below(20) {
        0..=3 => Bson::Int32(*chance.pick(&[-2, -1, 0, 1, 2, 3, 5, 10, 100, i32::MAX, i32::MIN])),
        4 => Bson::Int64(*chance.pick(&[1, 2, -1, 9_007_199_254_740_993, i64::MAX, i64::MIN, 5_000_000_000])),
        5..=6 => Bson::Double(*chance.pick(&[
            0.0,
            -0.0,
            0.5,
            1.0,
            1.5,
            2.0,
            -2.5,
            3.14,
            1e21,
            1e-7,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            0.1,
            9_007_199_254_740_992.0,
            2.5,
        ])),
        7 => decimal(chance.pick(&["1", "1.0", "-2.5", "0.1", "NaN", "Infinity", "1E+3", "2"])),
        8..=11 => Bson::String((*chance.pick(STRINGS)).to_owned()),
        12 => Bson::Boolean(chance.one_in(2)),
        13 => Bson::Null,
        14 => date(*chance.pick(&[0, 1000, 1_600_000_000_000, -1000, 1_614_834_367_089])),
        15 => object_id(*chance.pick(&[1_u8, 2, 255])),
        16 => {
            if chance.one_in(2) {
                regex("^a", "i")
            } else {
                regex("b", "")
            }
        }
        17 => Bson::Binary(Binary {
            subtype: if chance.one_in(2) { BinarySubtype::Generic } else { BinarySubtype::UserDefined(128) },
            bytes: vec![1, 2][..chance.below(3).min(2)].to_vec(),
        }),
        18 => Bson::Timestamp(Timestamp { time: u32::try_from(chance.below(3)).unwrap(), increment: 1 }),
        _ => match chance.below(6) {
            0 if KEYS_ALLOWED.with(std::cell::Cell::get) => Bson::MinKey,
            1 if KEYS_ALLOWED.with(std::cell::Cell::get) => Bson::MaxKey,
            2 => Bson::Undefined,
            _ => Bson::Int32(7),
        },
    }
}

fn value(chance: &mut Chance, depth: usize) -> Bson {
    if depth > 2 {
        return scalar(chance);
    }
    match chance.below(10) {
        0..=5 => scalar(chance),
        6..=7 => {
            let count = chance.below(4);
            Bson::Array((0..count).map(|_| value(chance, depth + 1)).collect())
        }
        _ => {
            let mut document = Document::new();
            for name in ["x", "y", "z"] {
                if chance.one_in(2) {
                    document.insert(name, value(chance, depth + 1));
                }
            }
            Bson::Document(document)
        }
    }
}

fn corpus_document(chance: &mut Chance, id: i32) -> Document {
    let mut document = doc! { "_id": id };
    if !chance.one_in(4) {
        document.insert("a", value(chance, 0));
    }
    if !chance.one_in(3) {
        document.insert("b", scalar(chance));
    }
    if chance.one_in(2) {
        let mut inner = Document::new();
        if !chance.one_in(3) {
            inner.insert("d", value(chance, 1));
        }
        if chance.one_in(2) {
            inner.insert("e", scalar(chance));
        }
        document.insert("c", Bson::Document(inner));
    } else if chance.one_in(5) {
        document.insert("c", value(chance, 1));
    }
    if chance.one_in(2) {
        let count = chance.below(4);
        let mut items = Vec::new();
        for _ in 0..count {
            if chance.one_in(3) {
                items.push(scalar(chance));
            } else {
                let mut inner = Document::new();
                if !chance.one_in(4) {
                    inner.insert("x", value(chance, 2));
                }
                if chance.one_in(2) {
                    inner.insert("y", scalar(chance));
                }
                items.push(Bson::Document(inner));
            }
        }
        document.insert("l", items);
    }
    if !chance.one_in(4) {
        document.insert("s", Bson::String((*chance.pick(STRINGS)).to_owned()));
    }
    if !chance.one_in(4) {
        let number = match chance.below(4) {
            0 => Bson::Int32(i32::try_from(chance.below(20)).unwrap() - 5),
            1 => Bson::Int64(i64::try_from(chance.below(20)).unwrap() - 5),
            2 => Bson::Double(f64::from(i32::try_from(chance.below(40)).unwrap()) / 4.0 - 3.0),
            _ => scalar(chance),
        };
        document.insert("n", number);
    }
    document
}

const PATHS: &[&str] =
    &["a", "b", "c", "c.d", "c.e", "l", "l.x", "l.y", "l.0", "l.1", "l.0.x", "s", "n", "a.x", "zz", "a.0", "c.d.x"];

fn operand(chance: &mut Chance) -> Bson {
    if chance.one_in(6) { value(chance, 1) } else { scalar(chance) }
}

fn predicate(chance: &mut Chance, depth: usize) -> Bson {
    let operators = chance.below(19);
    match operators {
        0..=2 => operand(chance),
        3 => bson!({ "$eq": operand(chance) }),
        4 => bson!({ "$ne": operand(chance) }),
        5 => bson!({ "$gt": scalar(chance) }),
        6 => bson!({ "$gte": scalar(chance) }),
        7 => bson!({ "$lt": scalar(chance) }),
        8 => bson!({ "$lte": scalar(chance), "$gt": scalar(chance) }),
        9 => {
            let count = chance.below(4);
            bson!({ "$in": (0..count).map(|_| operand(chance)).collect::<Vec<_>>() })
        }
        10 => {
            let count = 1 + chance.below(3);
            bson!({ "$nin": (0..count).map(|_| operand(chance)).collect::<Vec<_>>() })
        }
        11 => bson!({ "$exists": chance.one_in(2) }),
        12 => {
            let kinds = [
                bson!("number"),
                bson!("string"),
                bson!("array"),
                bson!("object"),
                bson!("null"),
                bson!(16),
                bson!(["double", "bool"]),
                bson!("missingType"),
            ];
            let kind = chance.pick(&kinds).clone();
            bson!({ "$type": kind })
        }
        13 => {
            let pattern = *chance.pick(&["^a", "a$", "b", "^$", "\\d", "[a-c]", "^A", "a.b", "^b", "x y", "é"]);
            let options = *chance.pick(&["", "", "i", "m", "s", "im"]);
            if chance.one_in(2) { bson!({ "$regex": pattern, "$options": options }) } else { regex(pattern, options) }
        }
        14 => bson!({ "$size": i32::try_from(chance.below(4)).unwrap() }),
        15 => {
            let count = chance.below(3);
            bson!({ "$all": (0..count).map(|_| scalar(chance)).collect::<Vec<_>>() })
        }
        16 => {
            if depth > 1 || chance.one_in(2) {
                bson!({ "$elemMatch": { "$gte": scalar(chance), "$lt": scalar(chance) } })
            } else {
                let inner = filter(chance, depth + 1, &["x", "y", "x.x"]);
                bson!({ "$elemMatch": inner })
            }
        }
        17 => {
            let inner = predicate(chance, depth + 1);
            match inner {
                Bson::Document(inner) if inner.keys().next().is_some_and(|key| key.starts_with('$')) => {
                    bson!({ "$not": inner })
                }
                _ => bson!({ "$not": { "$eq": scalar(chance) } }),
            }
        }
        _ => bson!({ "$mod": [*chance.pick(&[2, 3, -3]), *chance.pick(&[0, 1, -1])] }),
    }
}

fn filter(chance: &mut Chance, depth: usize, paths: &[&str]) -> Document {
    let mut document = Document::new();
    let count = 1 + chance.below(if depth == 0 { 3 } else { 2 });
    for _ in 0..count {
        match chance.below(12) {
            0 if depth < 2 => {
                let operator = *chance.pick(&["$and", "$or", "$nor"]);
                let entries = 1 + chance.below(3);
                let list: Vec<Bson> = (0..entries).map(|_| Bson::Document(filter(chance, depth + 1, paths))).collect();
                document.insert(operator, list);
            }
            1 if depth == 0 => {
                let expressions = [
                    bson!({ "$gt": ["$n", 1] }),
                    bson!({ "$eq": ["$a", "$b"] }),
                    bson!({ "$lt": ["$s", "b"] }),
                    bson!({ "$in": ["$b", [1, "a", null]] }),
                    bson!({ "$eq": [{ "$type": "$a" }, "array"] }),
                ];
                let expression = chance.pick(&expressions).clone();
                document.insert("$expr", expression);
            }
            _ => {
                let path = *chance.pick(paths);
                document.insert(path, predicate(chance, depth));
            }
        }
    }
    document
}

fn projection(chance: &mut Chance) -> Document {
    let mut document = Document::new();
    let include = chance.one_in(2);
    let count = 1 + chance.below(3);
    for _ in 0..count {
        let path = *chance.pick(&["a", "b", "c", "c.d", "c.e", "l", "l.x", "l.y", "s", "n", "zz", "a.x"]);
        if document.keys().any(|known| {
            known == path || known.starts_with(&format!("{path}.")) || path.starts_with(&format!("{known}."))
        }) {
            continue;
        }
        match chance.below(8) {
            0 if include => {
                document.insert(
                    path,
                    chance
                        .pick(&[bson!("$s"), bson!({ "$literal": 1 }), bson!({ "$add": ["$n", 1] }), bson!("$c.d")])
                        .clone(),
                );
            }
            1 if path == "l" => {
                document.insert("l", bson!({ "$slice": *chance.pick(&[1, -1, 2]) }));
            }
            2 if path == "l" && include => {
                document.insert("l", bson!({ "$elemMatch": { "x": { "$exists": true } } }));
            }
            _ => {
                document.insert(path, i32::from(include));
            }
        }
    }
    if chance.one_in(4) {
        document.insert("_id", 0);
    }
    document
}

fn update_value(chance: &mut Chance) -> Bson {
    if chance.one_in(4) { value(chance, 1) } else { scalar(chance) }
}

const UPDATE_PATHS: &[&str] =
    &["a", "b", "c.d", "c", "l", "l.0", "l.x", "n", "s", "new", "new.deep", "l.5", "c.e.f", "a.b", "10", "9", "zz"];

fn update(chance: &mut Chance, inserting: bool) -> Document {
    let mut document = Document::new();
    let count = 1 + chance.below(3);
    for _ in 0..count {
        let operator = *chance.pick(&[
            "$set",
            "$set",
            "$unset",
            "$inc",
            "$mul",
            "$min",
            "$max",
            "$rename",
            "$push",
            "$addToSet",
            "$pull",
            "$pullAll",
            "$pop",
            "$bit",
            "$setOnInsert",
        ]);
        if operator == "$setOnInsert" && !inserting && chance.one_in(2) {
            continue;
        }
        let mut fields = match document.get(operator) {
            Some(Bson::Document(fields)) => fields.clone(),
            _ => Document::new(),
        };
        let path = *chance.pick(UPDATE_PATHS);
        let argument = match operator {
            "$set" | "$setOnInsert" | "$min" | "$max" => update_value(chance),
            "$unset" => bson!(""),
            "$inc" | "$mul" => chance
                .pick(&[bson!(1), bson!(-2), bson!(1.5), bson!(3_i64), bson!(0), bson!("x"), decimal("1")])
                .clone(),
            "$rename" => Bson::String((*chance.pick(&["r", "c.r", "new", "a", "b"])).to_owned()),
            "$push" => match chance.below(3) {
                0 => update_value(chance),
                1 => bson!({ "$each": [scalar(chance), scalar(chance)], "$slice": *chance.pick(&[-2, 0, 3]) }),
                _ => {
                    bson!({ "$each": [scalar(chance)], "$position": *chance.pick(&[0, 1, -1]), "$sort": *chance.pick(&[1, -1]) })
                }
            },
            "$addToSet" => {
                if chance.one_in(2) {
                    update_value(chance)
                } else {
                    bson!({ "$each": [scalar(chance), scalar(chance), scalar(chance)] })
                }
            }
            "$pull" => match chance.below(3) {
                0 => scalar(chance),
                1 => bson!({ "$gte": scalar(chance) }),
                _ => bson!({ "x": scalar(chance) }),
            },
            "$pullAll" => bson!([scalar(chance), scalar(chance)]),
            "$pop" => bson!(*chance.pick(&[1, -1])),
            _ => bson!({ *chance.pick(&["and", "or", "xor"]): *chance.pick(&[1, 6, 12]) }),
        };
        fields.insert(path, argument);
        document.insert(operator, fields);
    }
    document
}

fn expression(chance: &mut Chance, depth: usize) -> Bson {
    let leaf = |chance: &mut Chance| -> Bson {
        if chance.one_in(2) {
            Bson::String(
                (*chance.pick(&["$a", "$b", "$n", "$s", "$c.d", "$l", "$l.x", "$missing", "$c", "$_id"])).to_owned(),
            )
        } else {
            bson!({ "$literal": scalar(chance) })
        }
    };
    if depth > 2 {
        return leaf(chance);
    }
    let argument = |chance: &mut Chance| if chance.one_in(3) { expression(chance, depth + 1) } else { leaf(chance) };
    match chance.below(44) {
        0 => bson!({ "$add": [argument(chance), argument(chance)] }),
        1 => bson!({ "$subtract": [argument(chance), argument(chance)] }),
        2 => bson!({ "$multiply": [argument(chance), argument(chance)] }),
        3 => bson!({ "$divide": [argument(chance), argument(chance)] }),
        4 => bson!({ "$mod": [argument(chance), argument(chance)] }),
        5 => bson!({ "$floor": argument(chance) }),
        6 => bson!({ "$ceil": argument(chance) }),
        7 => bson!({ "$abs": argument(chance) }),
        8 => {
            bson!({ *chance.pick(&["$eq", "$ne", "$gt", "$gte", "$lt", "$lte", "$cmp"]): [argument(chance), argument(chance)] })
        }
        9 => bson!({ *chance.pick(&["$and", "$or"]): [argument(chance), argument(chance)] }),
        10 => bson!({ "$not": [argument(chance)] }),
        11 => bson!({ "$cond": [argument(chance), argument(chance), argument(chance)] }),
        12 => bson!({ "$ifNull": [argument(chance), argument(chance)] }),
        13 => bson!({ "$toLong": argument(chance) }),
        14 => bson!({ "$toString": argument(chance) }),
        15 => bson!({ "$toInt": argument(chance) }),
        16 => bson!({ "$toDouble": argument(chance) }),
        17 => bson!({ "$toBool": argument(chance) }),
        18 => bson!({ "$type": argument(chance) }),
        19 => bson!({ "$concat": [argument(chance), argument(chance)] }),
        20 => bson!({ "$substr": [argument(chance), *chance.pick(&[0, 1, 2]), *chance.pick(&[-1, 1, 2, 10])] }),
        21 => bson!({ "$substrCP": [argument(chance), *chance.pick(&[0, 1]), *chance.pick(&[0, 1, 3])] }),
        22 => bson!({ "$toLower": argument(chance) }),
        23 => bson!({ "$toUpper": argument(chance) }),
        24 => bson!({ "$size": argument(chance) }),
        25 => bson!({ "$arrayElemAt": [argument(chance), *chance.pick(&[0, 1, -1, 5])] }),
        26 => bson!({ "$in": [argument(chance), argument(chance)] }),
        27 => bson!({ "$literal": scalar(chance) }),
        28 => {
            bson!({ "$dateToString": { "date": argument(chance), "format": *chance.pick(&["%Y-%m-%d", "%H:%M:%S.%L", "%j %w %u %U %V %G", "%Y-%m-%dT%H:%M:%S.%LZ"]) } })
        }
        29 => {
            bson!({ "$dateToString": { "date": argument(chance), "timezone": *chance.pick(&["+05:30", "America/New_York", "UTC", "-0800"]) } })
        }
        30 => {
            bson!({ *chance.pick(&["$hour", "$dayOfWeek", "$year", "$month", "$dayOfMonth", "$minute", "$second", "$millisecond", "$dayOfYear", "$week", "$isoWeek", "$isoDayOfWeek"]): argument(chance) })
        }
        31 => {
            bson!({ "$regexMatch": { "input": argument(chance), "regex": *chance.pick(&["^a", "b", "A"]), "options": *chance.pick(&["", "i"]) } })
        }
        32 => bson!({ *chance.pick(&["$sum", "$avg", "$max", "$min"]): argument(chance) }),
        33 => bson!({ *chance.pick(&["$sum", "$avg", "$max", "$min"]): [argument(chance), argument(chance)] }),
        34 => bson!({ "$concatArrays": [argument(chance), argument(chance)] }),
        35 => bson!({ "$isArray": [argument(chance)] }),
        36 => bson!({ "$mergeObjects": [argument(chance), argument(chance)] }),
        37 => bson!({ "$strLenCP": argument(chance) }),
        38 => bson!({ "$split": [argument(chance), *chance.pick(&["a", "b", " "])] }),
        39 => bson!({ "$round": [argument(chance), *chance.pick(&[0, 1, -1])] }),
        40 => bson!({ "$trunc": [argument(chance)] }),
        41 => bson!({ "$first": argument(chance) }),
        42 => bson!({ "$objectToArray": argument(chance) }),
        _ => {
            bson!({ "$switch": { "branches": [{ "case": argument(chance), "then": argument(chance) }], "default": argument(chance) } })
        }
    }
}

fn pipeline(chance: &mut Chance) -> Vec<Document> {
    let mut stages = Vec::new();
    let count = 1 + chance.below(4);
    for _ in 0..count {
        match chance.below(13) {
            0 | 1 => {
                // Without MinKey and MaxKey : MongoDB's two engines (classic, slot-based) match them apart.
                KEYS_ALLOWED.with(|allowed| allowed.set(false));
                stages.push(doc! { "$match": filter(chance, 1, PATHS) });
                KEYS_ALLOWED.with(|allowed| allowed.set(true));
            }
            2 => {
                let key = chance.pick(&[bson!("$b"), bson!("$s"), bson!(null), bson!({ "k": "$s", "t": { "$type": "$n" } }), bson!("$c.d")]).clone();
                let field = *chance.pick(&["$n", "$b", "$a", "$s", "$_id", "$c.d"]);
                stages.push(doc! { "$group": {
                    "_id": key,
                    "sum": { "$sum": field },
                    "count": { "$sum": 1 },
                    "avg": { "$avg": field },
                    "min": { "$min": field },
                    "max": { "$max": field },
                    "first": { "$first": field },
                    "last": { "$last": field },
                    "pushed": { "$push": field },
                    "set": { "$addToSet": field },
                } });
                stages.push(doc! { "$set": { "set": { "$sortArray": { "input": "$set", "sortBy": 1 } } } });
                stages.push(doc! { "$sort": { "_id": 1 } });
            }
            3 => {
                let path = *chance.pick(&["n", "s", "b", "a", "c.d"]);
                // `at` keeps apart the documents an `$unwind` made of one.
                stages.push(doc! { "$sort": { path: *chance.pick(&[1, -1]), "_id": 1, "at": 1 } });
            }
            4 => stages.push(doc! { "$limit": i32::try_from(1 + chance.below(20)).unwrap() }),
            5 => stages.push(doc! { "$skip": i32::try_from(chance.below(10)).unwrap() }),
            6 => {
                // The ids stay : a later sort then has no ties, which MongoDB orders as it likes.
                let mut kept = projection(chance);
                kept.remove("_id");
                stages.push(doc! { "$project": kept });
            }
            7 => stages.push(doc! { "$addFields": { "computed": expression(chance, 1) } }),
            // `at` always : the documents an `$unwind` makes of one are kept apart by a later sort.
            8 => stages.push(doc! { "$unwind": { "path": "$l", "includeArrayIndex": "at", "preserveNullAndEmptyArrays": chance.one_in(2) } }),
            9 => stages.push(doc! { "$count": "total" }),
            10 => stages.push(doc! { "$facet": { "few": [{ "$limit": 2 }], "count": [{ "$count": "n" }] } }),
            11 => {
                stages.push(doc! { "$sortByCount": *chance.pick(&["$s", "$b"]) });
                stages.push(doc! { "$sort": { "count": -1, "_id": 1 } });
            }
            _ => {
                stages.push(doc! { "$lookup": { "from": "corpus", "localField": *chance.pick(&["n", "b", "l.x"]), "foreignField": *chance.pick(&["n", "_id", "s"]), "as": "joined" } });
                // The ids of what was joined are enough to hold the crate to it, and keep the vectors small.
                stages.push(doc! { "$set": { "joined": "$joined._id" } });
            }
        }
    }
    stages
}

fn index_pattern(chance: &mut Chance) -> Document {
    let mut key = Document::new();
    let count = 1 + chance.below(2);
    for _ in 0..count {
        let path = *chance.pick(&["a", "b", "l", "l.x", "l.y", "c.d", "a.x", "s", "n", "zz"]);
        if key.contains_key(path) {
            continue;
        }
        key.insert(path, *chance.pick(&[1, -1]));
    }
    key
}

fn message_of(error: &mongodb::error::Error) -> String {
    match error.kind.as_ref() {
        mongodb::error::ErrorKind::Command(command) => command.message.clone(),
        mongodb::error::ErrorKind::Write(mongodb::error::WriteFailure::WriteError(write)) => write.message.clone(),
        other => format!("{other:?}"),
    }
}

fn code_of(error: &mongodb::error::Error) -> i32 {
    match error.kind.as_ref() {
        mongodb::error::ErrorKind::Command(command) => command.code,
        mongodb::error::ErrorKind::Write(mongodb::error::WriteFailure::WriteError(write)) => write.code,
        other => panic!("an error without a code : {other:?}"),
    }
}

struct Recorder {
    database: mongodb::Database,
    out: Vec<u8>,
    count: usize,
}

impl Recorder {
    fn keep(&mut self, vector: Document) {
        vector.to_writer(&mut self.out).expect("written");
        self.count += 1;
    }

    async fn command(&self, command: Document) -> Result<Document, i32> {
        self.said(command).await.map_err(|(code, _)| code)
    }

    /// A command : its answer, or the code and the text of its error.
    async fn said(&self, command: Document) -> Result<Document, (i32, String)> {
        match self.database.run_command(command).await {
            Ok(reply) => {
                if let Ok(errors) = reply.get_array("writeErrors")
                    && let Some(Bson::Document(first)) = errors.first()
                {
                    return Err((
                        first.get_i32("code").unwrap_or(-1),
                        first.get_str("errmsg").unwrap_or_default().to_owned(),
                    ));
                }
                Ok(reply)
            }
            Err(error) => Err((code_of(&error), message_of(&error))),
        }
    }

    async fn documents(&self, command: Document) -> Result<Vec<Document>, i32> {
        self.documents_said(command).await.map_err(|(code, _)| code)
    }

    async fn documents_said(&self, command: Document) -> Result<Vec<Document>, (i32, String)> {
        let reply = self.said(command).await?;
        let cursor = reply.get_document("cursor").expect("a cursor");
        assert_eq!(cursor.get_i64("id").unwrap_or(0), 0, "everything in the first batch");
        Ok(cursor.get_array("firstBatch").expect("a batch").iter().filter_map(Bson::as_document).cloned().collect())
    }

    async fn reset(&self, collection: &str, documents: &[Document]) {
        let _ = self.command(doc! { "drop": collection }).await;
        if !documents.is_empty() {
            self.command(doc! { "insert": collection, "documents": documents.iter().cloned().map(Bson::Document).collect::<Vec<_>>() })
                .await
                .expect("inserted");
        }
    }
}

fn answer(vector: &mut Document, key: &str, answered: Result<Bson, (i32, String)>) {
    match answered {
        Ok(value) => {
            vector.insert(key, value);
        }
        Err((code, message)) => {
            vector.insert("code", code);
            vector.insert("message", message);
        }
    }
}

fn as_list(documents: Vec<Document>) -> Bson {
    Bson::Array(documents.into_iter().map(Bson::Document).collect())
}

fn ids(documents: Vec<Document>) -> Bson {
    Bson::Array(documents.into_iter().map(|document| document.get("_id").cloned().unwrap_or(Bson::Null)).collect())
}

#[tokio::test(flavor = "multi_thread")]
async fn record_the_vectors() {
    let Ok(server) = std::env::var("AM_DOCDB_RECORD") else { return };
    let client = mongodb::Client::with_uri_str(&server).await.expect("a client");
    let database = client.database("am_docdb_vectors");
    database.drop().await.expect("a clean database");
    let mut recorder = Recorder { database, out: Vec::new(), count: 0 };
    let mut chance = Chance(0x005e_ed0f_a11d_0cdb);
    let big = |name: &str| doc! { "find": name, "batchSize": 1_000_000 };

    // The corpus.
    KEYS_ALLOWED.with(|allowed| allowed.set(false));
    let corpus: Vec<Document> = (0..200).map(|id| corpus_document(&mut chance, id)).collect();
    KEYS_ALLOWED.with(|allowed| allowed.set(true));
    recorder.reset("corpus", &corpus).await;
    recorder.keep(doc! { "kind": "corpus", "documents": as_list(corpus.clone()) });

    // Filters.
    for _ in 0..3000 {
        let filter = filter(&mut chance, 0, PATHS);
        let mut command = big("corpus");
        command.insert("filter", filter.clone());
        command.insert("sort", doc! { "_id": 1 });
        command.insert("projection", doc! { "_id": 1 });
        let mut vector = doc! { "kind": "filter", "filter": filter };
        answer(&mut vector, "ids", recorder.documents_said(command).await.map(ids));
        recorder.keep(vector);
    }
    println!("filters : {}", recorder.count);

    // Projections.
    for _ in 0..400 {
        let projection = projection(&mut chance);
        let mut command = big("corpus");
        command.insert("filter", doc! { "_id": { "$lt": 60 } });
        command.insert("sort", doc! { "_id": 1 });
        command.insert("projection", projection.clone());
        let mut vector = doc! { "kind": "projection", "projection": projection };
        answer(&mut vector, "documents", recorder.documents_said(command).await.map(as_list));
        recorder.keep(vector);
    }

    // Sorts.
    for _ in 0..300 {
        let mut sort = Document::new();
        for _ in 0..(1 + chance.below(2)) {
            sort.insert(
                *chance.pick(&["a", "b", "c", "c.d", "l", "l.x", "s", "n", "zz", "a.x"]),
                *chance.pick(&[1, -1]),
            );
        }
        sort.insert("_id", 1);
        let mut command = big("corpus");
        command.insert("sort", sort.clone());
        command.insert("projection", doc! { "_id": 1 });
        let mut vector = doc! { "kind": "sort", "sort": sort };
        answer(&mut vector, "ids", recorder.documents_said(command).await.map(ids));
        recorder.keep(vector);
    }
    println!("projections and sorts : {}", recorder.count);

    // Updates : operators, replacements, pipelines.
    for at in 0..2500 {
        let mut document = corpus_document(&mut chance, 1);
        let modifications: Bson = match at % 10 {
            0 => {
                let mut replacement = corpus_document(&mut chance, 1);
                if chance.one_in(2) {
                    replacement.remove("_id");
                } else if chance.one_in(4) {
                    replacement.insert("_id", 2);
                }
                Bson::Document(replacement)
            }
            1 => {
                bson!([{ "$set": { "total": expression(&mut chance, 1), "s": "$b" } }, { "$unset": *chance.pick(&["a", "l", "c.d"]) }])
            }
            _ => Bson::Document(update(&mut chance, false)),
        };
        if chance.one_in(3) {
            document.insert("n", *chance.pick(&[1, 13, 2_000_000_000]));
        }
        recorder.reset("updates", std::slice::from_ref(&document)).await;
        let updated = recorder
            .said(doc! { "update": "updates", "updates": [{ "q": { "_id": 1 }, "u": modifications.clone() }] })
            .await;
        let mut vector = doc! { "kind": "update", "document": document, "update": modifications };
        let answered = match updated {
            Ok(_) => recorder.documents_said(big("updates")).await.map(|mut found| Bson::Document(found.remove(0))),
            Err(code) => Err(code),
        };
        answer(&mut vector, "result", answered);
        recorder.keep(vector);
    }
    println!("updates : {}", recorder.count);

    // Upserts.
    for at in 0..400 {
        let mut filter = Document::new();
        if chance.one_in(3) {
            filter.insert("_id", scalar(&mut chance));
        }
        for _ in 0..(1 + chance.below(3)) {
            let path = *chance.pick(&["a", "b", "c.d", "c.e", "s", "n", "x.y.z"]);
            if filter.keys().any(|known| known.starts_with(path) || path.starts_with(known.as_str())) {
                continue;
            }
            filter.insert(
                path,
                if chance.one_in(4) { bson!({ "$eq": scalar(&mut chance) }) } else { scalar(&mut chance) },
            );
        }
        if chance.one_in(4) {
            filter.insert("n2", doc! { "$gt": 1 });
        }
        let replacement = at % 5 == 0;
        let modifications = if replacement {
            Bson::Document(doc! { "r": 1, "s": "x" })
        } else {
            Bson::Document(update(&mut chance, true))
        };
        recorder.reset("upserts", &[]).await;
        let upserted = recorder
            .said(doc! { "update": "upserts", "updates": [{ "q": filter.clone(), "u": modifications.clone(), "upsert": true }] })
            .await;
        let mut vector =
            doc! { "kind": "upsert", "filter": filter, "update": modifications, "replacement": replacement };
        let answered = match upserted {
            Ok(_) => recorder.documents_said(big("upserts")).await.map(|mut found| Bson::Document(found.remove(0))),
            Err(code) => Err(code),
        };
        answer(&mut vector, "result", answered);
        recorder.keep(vector);
    }
    println!("upserts : {}", recorder.count);

    // Expressions, on the first 40 documents of the corpus.
    for _ in 0..2000 {
        let expression = expression(&mut chance, 0);
        let command = doc! {
            "aggregate": "corpus",
            "pipeline": [{ "$match": { "_id": { "$lt": 40 } } }, { "$sort": { "_id": 1 } }, { "$project": { "_id": 1, "r": expression.clone() } }],
            "cursor": { "batchSize": 1_000_000 },
        };
        let mut vector = doc! { "kind": "expression", "expression": expression };
        answer(&mut vector, "documents", recorder.documents_said(command).await.map(as_list));
        recorder.keep(vector);
    }
    println!("expressions : {}", recorder.count);

    // Pipelines.
    for _ in 0..700 {
        let pipeline = pipeline(&mut chance);
        let mut stages = vec![Bson::Document(doc! { "$sort": { "_id": 1 } })];
        stages.extend(pipeline.iter().cloned().map(Bson::Document));
        let command = doc! { "aggregate": "corpus", "pipeline": stages, "cursor": { "batchSize": 1_000_000 } };
        let mut vector =
            doc! { "kind": "pipeline", "pipeline": pipeline.into_iter().map(Bson::Document).collect::<Vec<_>>() };
        answer(&mut vector, "documents", recorder.documents_said(command).await.map(as_list));
        recorder.keep(vector);
    }
    println!("pipelines : {}", recorder.count);

    // Keys of indexes : how many keys a document gives (an index scan of it, `totalKeysExamined`), and whether two
    // documents give a key in common (a unique index refuses the second).
    for _ in 0..800 {
        let document = corpus_document(&mut chance, 1);
        let other = if chance.one_in(3) {
            let mut copy = document.clone();
            copy.insert("_id", 2);
            copy
        } else {
            corpus_document(&mut chance, 2)
        };
        let key = index_pattern(&mut chance);
        let mut index = doc! { "key": key.clone(), "name": "probe" };
        if chance.one_in(8) {
            index.insert("sparse", true);
        }
        recorder.reset("keys", &[]).await;
        let mut vector =
            doc! { "kind": "keys", "document": document.clone(), "other": other.clone(), "index": index.clone() };
        let created = recorder.said(doc! { "createIndexes": "keys", "indexes": [index.clone()] }).await;
        let answered = match created {
            Err(error) => Err(error),
            Ok(_) => match recorder.said(doc! { "insert": "keys", "documents": [document] }).await {
                Err(error) => Err(error),
                Ok(_) => {
                    let explained = recorder
                        .command(doc! { "explain": { "find": "keys", "filter": {}, "hint": "probe" }, "verbosity": "executionStats" })
                        .await
                        .expect("explained");
                    let stats = explained.get_document("executionStats").expect("stats");
                    let count = stats
                        .get_i32("totalKeysExamined")
                        .map(i64::from)
                        .or_else(|_| stats.get_i64("totalKeysExamined"))
                        .expect("keys");
                    Ok(Bson::Int64(count))
                }
            },
        };
        answer(&mut vector, "count", answered);
        // The second document under a unique index of the same keys.
        let mut unique = index.clone();
        unique.insert("unique", true);
        unique.insert("name", "unique");
        recorder.reset("keys", &[]).await;
        let conflict = match recorder.command(doc! { "createIndexes": "keys", "indexes": [unique] }).await {
            Err(code) => code,
            Ok(_) => match recorder.command(doc! { "insert": "keys", "documents": [vector.get_document("document").expect("a document").clone()] }).await {
                Err(code) => code,
                Ok(_) => match recorder.command(doc! { "insert": "keys", "documents": [other] }).await {
                    Err(code) => code,
                    Ok(_) => 0,
                },
            },
        };
        vector.insert("conflict", conflict);
        recorder.keep(vector);
    }
    println!("keys : {}", recorder.count);

    // The order of values : $cmp of every pair.
    let mut values: Vec<Bson> = Vec::new();
    let mut seen_chance = Chance(7);
    for _ in 0..90 {
        values.push(value(&mut seen_chance, 1));
    }
    let documents: Vec<Document> = values
        .iter()
        .enumerate()
        .map(|(at, value)| doc! { "_id": i32::try_from(at).unwrap(), "v": value.clone() })
        .collect();
    recorder.reset("values", &documents).await;
    let literals: Vec<Bson> = values.iter().map(|value| bson!({ "$literal": value.clone() })).collect();
    let command = doc! {
        "aggregate": "values",
        "pipeline": [{ "$sort": { "_id": 1 } }, { "$project": { "c": { "$map": { "input": literals, "in": { "$cmp": ["$v", "$$this"] } } } } }],
        "cursor": { "batchSize": 1_000_000 },
    };
    let rows = recorder.documents(command).await.expect("compared");
    recorder.keep(doc! { "kind": "compare", "values": values, "rows": as_list(rows) });

    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/vectors.bson");
    let mut file = std::fs::File::create(&path).expect("the file of the vectors");
    file.write_all(&recorder.out).expect("written");
    println!("{} vectors, {} bytes, in {}", recorder.count, recorder.out.len(), path.display());
    recorder.database.drop().await.expect("dropped");
}
