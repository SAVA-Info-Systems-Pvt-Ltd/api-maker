//! Every operator of MongoDB, through the APIs : the operators of a condition, of an expression, of a group and of a window, the
//! stages of an aggregation, the operators of an update, and what a selection and an order can say.
//!
//! Each has an example, which is asked twice : of an API, as a client writes it in JSON (an id and a date are texts there), and
//! of the driver of MongoDB, with the values as they are. Both have to give the same rows, or be refused with the same words.
//!
//! The server names every operator it knows (`serverStatus`). One without an example here fails the test : a new version of
//! MongoDB says what is new in it.
//!
//! The tests need a MongoDB and a Redis (`AM_TEST_MONGODB`, `AM_TEST_REDIS`).

use std::collections::BTreeSet;

use bson::oid::ObjectId;
use bson::{Bson, Document, bson, doc};
use futures_util::TryStreamExt as _;
use mongodb::Collection;

use super::row_owner_live_tests::{Said, Site};
use crate::app::collection;
use crate::consts::{InstanceApi, InstanceApiKind as K};

/// Conditions. `$date` and `$oid` stand for the date and the id a client writes as text.
const CONDITIONS: &[(&str, &str)] = &[
    ("$eq", r#"{ "qty": 5 }"#),
    ("$eq", r#"{ "qty": { "$eq": 5 } }"#),
    ("$eq", r#"{ "owner": { "$oid": "65a0000000000000000000a1" } }"#),
    ("$eq", r#"{ "created": { "$eq": { "$date": "2024-02-29T10:20:30.000Z" } } }"#),
    ("$eq", r#"{ "tags": "red" }"#),
    ("$eq", r#"{ "nested.a.b": 1 }"#),
    ("$eq", r#"{ "nothing": null }"#),
    ("$eq", r#"{ "scores.0": 80 }"#),
    ("$ne", r#"{ "owner": { "$ne": { "$oid": "65a0000000000000000000a1" } } }"#),
    ("$ne", r#"{ "tags": { "$ne": "red" } }"#),
    ("$gt", r#"{ "price": { "$gt": 12.5 } }"#),
    ("$gt", r#"{ "scores": { "$gt": 90 } }"#),
    ("$gte", r#"{ "created": { "$gte": { "$date": "2024-02-29T10:20:30.000Z" } } }"#),
    ("$lt", r#"{ "name": { "$lt": "Delta" } }"#),
    ("$lte", r#"{ "big": { "$lte": 5000000000 }, "created": { "$lte": { "$date": "2024-06-01T00:00:00.000Z" } } }"#),
    (
        "$in",
        r#"{ "owner": { "$in": [{ "$oid": "65a0000000000000000000a1" }, { "$oid": "65a0000000000000000000a3" }] } }"#,
    ),
    ("$in", r#"{ "qty": { "$in": [5, null] } }"#),
    ("$in", r#"{ "items.ref": { "$in": [{ "$oid": "65a0000000000000000000b1" }] } }"#),
    ("$in", r#"{ "items.at": { "$in": [{ "$date": "2024-01-01T00:00:00.000Z" }] } }"#),
    ("$in", r#"{ "tags": { "$in": [] } }"#),
    ("$nin", r#"{ "tags": { "$nin": ["red", "green"] } }"#),
    ("$nin", r#"{ "qty": { "$nin": [] } }"#),
    (
        "$and",
        r#"{ "$and": [{ "qty": { "$gt": 1 } }, { "$or": [{ "name": "Alpha" }, { "created": { "$gt": { "$date": "2024-03-01T00:00:00.000Z" } } }] }] }"#,
    ),
    (
        "$or",
        r#"{ "$or": [{ "qty": 5 }, { "tags": { "$size": 0 } }, { "owner": { "$oid": "65a0000000000000000000a3" } }], "active": true }"#,
    ),
    ("$nor", r#"{ "$nor": [{ "qty": { "$lt": 5 } }, { "tags": "green" }] }"#),
    ("$nor", r#"{ "$nor": [{ "$and": [{ "qty": 5 }, { "active": true }] }], "$or": [{ "qty": 5 }, { "qty": 20 }] }"#),
    ("$not", r#"{ "price": { "$not": { "$gt": 12.5 } } }"#),
    ("$not", r#"{ "scores": { "$not": { "$elemMatch": { "$gt": 90 } } } }"#),
    ("$not", r#"{ "name": { "$not": { "$regex": "^a", "$options": "i" } } }"#),
    ("$exists", r#"{ "nested": { "$exists": true } }"#),
    ("$exists", r#"{ "qty": { "$exists": false } }"#),
    ("$type", r#"{ "qty": { "$type": "int" } }"#),
    ("$type", r#"{ "price": { "$type": ["double", "decimal"] } }"#),
    ("$type", r#"{ "tags": { "$type": 4 } }"#),
    ("$expr", r#"{ "$expr": { "$gt": ["$price", "$qty"] } }"#),
    ("$expr", r#"{ "$expr": { "$gt": ["$created", { "$date": "2024-02-29T10:20:30.000Z" }] } }"#),
    ("$expr", r#"{ "$expr": { "$eq": ["$owner", { "$oid": "65a0000000000000000000a1" }] } }"#),
    ("$expr", r#"{ "$expr": { "$in": ["red", { "$ifNull": ["$tags", []] }] } }"#),
    (
        "$jsonSchema",
        r#"{ "$jsonSchema": { "required": ["nested"], "properties": { "qty": { "bsonType": "int", "minimum": 5 } } } }"#,
    ),
    ("$mod", r#"{ "qty": { "$mod": [5, 0] } }"#),
    ("$regex", r#"{ "name": { "$regex": "^al" } }"#),
    ("$regex", r#"{ "name": { "$regex": "^al", "$options": "i" } }"#),
    ("$regex", r#"{ "name": { "$regex": "A$", "$options": "i" }, "tags": { "$regex": "^r" } }"#),
    ("$text", r#"{ "$text": { "$search": "tea -black" } }"#),
    ("$text", r#"{ "$text": { "$search": "\"green tea\"", "$caseSensitive": false }, "qty": { "$gt": 1 } }"#),
    ("$where", r#"{ "$where": "this.qty > this.price" }"#),
    ("$where", r#"{ "$where": "function() { return this.tags && this.tags.length == 2 }", "active": true }"#),
    ("$sampleRate", r#"{ "$sampleRate": 1.0 }"#),
    ("$sampleRate", r#"{ "$sampleRate": 0.0 }"#),
    ("$comment", r#"{ "$comment": "2024-02-29T10:20:30.000Z", "qty": 5 }"#),
    ("$alwaysTrue", r#"{ "$alwaysTrue": 1 }"#),
    ("$alwaysFalse", r#"{ "$alwaysFalse": 1 }"#),
    ("$all", r#"{ "tags": { "$all": ["red", "blue"] } }"#),
    ("$all", r#"{ "items": { "$all": [{ "$elemMatch": { "sku": "a", "qty": { "$gte": 2 } } }] } }"#),
    ("$elemMatch", r#"{ "items": { "$elemMatch": { "sku": "b", "qty": { "$gt": 5 } } } }"#),
    (
        "$elemMatch",
        r#"{ "items": { "$elemMatch": { "ref": { "$oid": "65a0000000000000000000b1" }, "at": { "$lt": { "$date": "2025-01-01T00:00:00.000Z" } } } } }"#,
    ),
    ("$elemMatch", r#"{ "scores": { "$elemMatch": { "$gte": 80, "$lt": 90 } } }"#),
    ("$size", r#"{ "tags": { "$size": 2 } }"#),
    ("$bitsAllSet", r#"{ "flags": { "$bitsAllSet": [0, 1, 5] } }"#),
    ("$bitsAnySet", r#"{ "flags": { "$bitsAnySet": 6 } }"#),
    ("$bitsAllClear", r#"{ "flags": { "$bitsAllClear": [2, 3] } }"#),
    ("$bitsAnyClear", r#"{ "flags": { "$bitsAnyClear": 35 } }"#),
    (
        "$geoIntersects",
        r#"{ "place": { "$geoIntersects": { "$geometry": { "type": "Polygon", "coordinates": [[[72, 22], [73, 22], [73, 24], [72, 24], [72, 22]]] } } } }"#,
    ),
    ("$geoWithin", r#"{ "place": { "$geoWithin": { "$centerSphere": [[72.5, 23.0], 0.01] } } }"#),
    ("$geoWithin", r#"{ "spot": { "$geoWithin": { "$box": [[0, 0], [5, 5]] } } }"#),
    ("$geoWithin", r#"{ "spot": { "$geoWithin": { "$center": [[1, 2], 1] } } }"#),
    ("$geoWithin", r#"{ "spot": { "$geoWithin": { "$polygon": [[0, 0], [0, 9], [9, 0]] } } }"#),
    (
        "$near",
        r#"{ "place": { "$near": { "$geometry": { "type": "Point", "coordinates": [72.5, 23.0] }, "$maxDistance": 50000, "$minDistance": 1 } } }"#,
    ),
    ("$near", r#"{ "spot": { "$near": [1, 2], "$maxDistance": 5 }, "active": true }"#),
    (
        "$nearSphere",
        r#"{ "place": { "$nearSphere": { "$geometry": { "type": "Point", "coordinates": [72.5, 23.0] } } } }"#,
    ),
];

/// Expressions, each as the value of a field of a projection.
const EXPRESSIONS: &[(&str, &str)] = &[
    ("$abs", r#"{ "$abs": { "$subtract": ["$qty", 10] } }"#),
    ("$acos", r#"{ "$acos": 0.5 }"#),
    ("$acosh", r#"{ "$acosh": 3 }"#),
    ("$add", r#"{ "$add": ["$qty", "$price", 1] }"#),
    ("$add", r#"{ "$add": ["$created", 86400000] }"#),
    ("$allElementsTrue", r#"{ "$allElementsTrue": [{ "$ifNull": ["$scores", []] }] }"#),
    ("$and", r#"{ "$and": ["$active", { "$gt": ["$qty", 1] }] }"#),
    ("$anyElementTrue", r#"{ "$anyElementTrue": [[false, "$active"]] }"#),
    ("$arrayElemAt", r#"{ "$arrayElemAt": ["$tags", -1] }"#),
    ("$arrayToObject", r#"{ "$arrayToObject": [[["a", "$qty"], ["b", 2]]] }"#),
    ("$asin", r#"{ "$asin": 0.5 }"#),
    ("$asinh", r#"{ "$asinh": "$qty" }"#),
    ("$atan", r#"{ "$atan": "$qty" }"#),
    ("$atan2", r#"{ "$atan2": ["$qty", 2] }"#),
    ("$atanh", r#"{ "$atanh": 0.5 }"#),
    ("$avg", r#"{ "$avg": "$scores" }"#),
    ("$binarySize", r#"{ "$binarySize": "$name" }"#),
    ("$bitAnd", r#"{ "$bitAnd": ["$flags", 3] }"#),
    ("$bitNot", r#"{ "$bitNot": "$flags" }"#),
    ("$bitOr", r#"{ "$bitOr": ["$flags", 4] }"#),
    ("$bitXor", r#"{ "$bitXor": ["$flags", 1] }"#),
    ("$bsonSize", r#"{ "$bsonSize": "$$ROOT" }"#),
    ("$ceil", r#"{ "$ceil": "$price" }"#),
    ("$cmp", r#"{ "$cmp": ["$qty", "$price"] }"#),
    ("$concat", r#"{ "$concat": ["$name", "-", { "$toString": "$_id" }] }"#),
    ("$concatArrays", r#"{ "$concatArrays": ["$tags", ["new"]] }"#),
    ("$cond", r#"{ "$cond": { "if": { "$gte": ["$qty", 5] }, "then": "many", "else": "few" } }"#),
    ("$cond", r#"{ "$cond": ["$active", 1, 0] }"#),
    ("$const", r#"{ "$const": "$name" }"#),
    ("$convert", r#"{ "$convert": { "input": "$name", "to": "int", "onError": "no number", "onNull": null } }"#),
    ("$cos", r#"{ "$cos": "$qty" }"#),
    ("$cosh", r#"{ "$cosh": 1 }"#),
    ("$dateAdd", r#"{ "$dateAdd": { "startDate": "$created", "unit": "day", "amount": 3 } }"#),
    (
        "$dateDiff",
        r#"{ "$dateDiff": { "startDate": "$created", "endDate": { "$toDate": "2025-01-01T00:00:00.000Z" }, "unit": "week" } }"#,
    ),
    (
        "$dateFromParts",
        r#"{ "$dateFromParts": { "year": 2024, "month": 2, "day": "$qty", "timezone": "Asia/Kolkata" } }"#,
    ),
    ("$dateFromString", r#"{ "$dateFromString": { "dateString": "29-02-2024", "format": "%d-%m-%Y" } }"#),
    ("$dateSubtract", r#"{ "$dateSubtract": { "startDate": "$created", "unit": "month", "amount": 1 } }"#),
    ("$dateToParts", r#"{ "$dateToParts": { "date": "$created", "iso8601": true } }"#),
    (
        "$dateToString",
        r#"{ "$dateToString": { "date": "$created", "format": "%Y-%m-%d", "timezone": "+05:30", "onNull": "never" } }"#,
    ),
    ("$dateTrunc", r#"{ "$dateTrunc": { "date": "$created", "unit": "month" } }"#),
    ("$dayOfMonth", r#"{ "$dayOfMonth": "$created" }"#),
    ("$dayOfWeek", r#"{ "$dayOfWeek": "$created" }"#),
    ("$dayOfYear", r#"{ "$dayOfYear": { "date": "$created", "timezone": "Asia/Kolkata" } }"#),
    ("$degreesToRadians", r#"{ "$degreesToRadians": 180 }"#),
    ("$divide", r#"{ "$divide": ["$price", 4] }"#),
    ("$eq", r#"{ "$eq": ["$qty", 5] }"#),
    ("$exp", r#"{ "$exp": 1 }"#),
    ("$expr", r#"{ "$expr": { "$add": ["$qty", 1] } }"#),
    ("$filter", r#"{ "$filter": { "input": "$scores", "as": "s", "cond": { "$gte": ["$$s", 85] } } }"#),
    ("$first", r#"{ "$first": "$tags" }"#),
    ("$firstN", r#"{ "$firstN": { "input": { "$ifNull": ["$scores", []] }, "n": 1 } }"#),
    ("$floor", r#"{ "$floor": "$price" }"#),
    (
        "$function",
        r#"{ "$function": { "body": "function(a, b) { return (a || 0) + (b || 0); }", "args": ["$qty", 2], "lang": "js" } }"#,
    ),
    ("$getField", r#"{ "$getField": { "field": "name", "input": "$$ROOT" } }"#),
    ("$gt", r#"{ "$gt": ["$qty", 5] }"#),
    ("$gte", r#"{ "$gte": ["$qty", 5] }"#),
    ("$hour", r#"{ "$hour": "$created" }"#),
    ("$ifNull", r#"{ "$ifNull": ["$qty", "$price", "none"] }"#),
    ("$in", r#"{ "$in": ["red", { "$ifNull": ["$tags", []] }] }"#),
    ("$indexOfArray", r#"{ "$indexOfArray": ["$tags", "blue"] }"#),
    ("$indexOfBytes", r#"{ "$indexOfBytes": ["$name", "a"] }"#),
    ("$indexOfCP", r#"{ "$indexOfCP": ["$name", "a"] }"#),
    ("$isArray", r#"{ "$isArray": "$tags" }"#),
    ("$isNumber", r#"{ "$isNumber": "$qty" }"#),
    ("$isoDayOfWeek", r#"{ "$isoDayOfWeek": "$created" }"#),
    ("$isoWeek", r#"{ "$isoWeek": "$created" }"#),
    ("$isoWeekYear", r#"{ "$isoWeekYear": "$created" }"#),
    ("$last", r#"{ "$last": "$tags" }"#),
    ("$lastN", r#"{ "$lastN": { "input": { "$ifNull": ["$scores", []] }, "n": 1 } }"#),
    ("$let", r#"{ "$let": { "vars": { "twice": { "$multiply": ["$qty", 2] } }, "in": { "$add": ["$$twice", 1] } } }"#),
    ("$literal", r#"{ "$literal": "$name" }"#),
    ("$ln", r#"{ "$ln": 10 }"#),
    ("$log", r#"{ "$log": [100, 10] }"#),
    ("$log10", r#"{ "$log10": 1000 }"#),
    ("$lt", r#"{ "$lt": ["$qty", 5] }"#),
    ("$lte", r#"{ "$lte": ["$qty", 5] }"#),
    ("$ltrim", r#"{ "$ltrim": { "input": "  x " } }"#),
    ("$map", r#"{ "$map": { "input": "$items", "as": "i", "in": { "$concat": ["$$i.sku", "!"] } } }"#),
    ("$max", r#"{ "$max": "$scores" }"#),
    ("$maxN", r#"{ "$maxN": { "input": { "$ifNull": ["$scores", []] }, "n": 1 } }"#),
    ("$median", r#"{ "$median": { "input": "$scores", "method": "approximate" } }"#),
    ("$mergeObjects", r#"{ "$mergeObjects": ["$nested", { "x": "$qty" }] }"#),
    ("$meta", r#"{ "$meta": "sortKey" }"#),
    ("$millisecond", r#"{ "$millisecond": "$created" }"#),
    ("$min", r#"{ "$min": "$scores" }"#),
    ("$minN", r#"{ "$minN": { "input": { "$ifNull": ["$scores", []] }, "n": 1 } }"#),
    ("$minute", r#"{ "$minute": "$created" }"#),
    ("$mod", r#"{ "$mod": ["$qty", 3] }"#),
    ("$month", r#"{ "$month": "$created" }"#),
    ("$multiply", r#"{ "$multiply": ["$qty", "$price"] }"#),
    ("$ne", r#"{ "$ne": ["$qty", 5] }"#),
    ("$not", r#"{ "$not": ["$active"] }"#),
    ("$objectToArray", r#"{ "$objectToArray": "$nested" }"#),
    ("$or", r#"{ "$or": ["$active", { "$eq": ["$qty", 3] }] }"#),
    ("$percentile", r#"{ "$percentile": { "input": "$scores", "p": [0.5, 0.9], "method": "approximate" } }"#),
    ("$pow", r#"{ "$pow": ["$qty", 2] }"#),
    ("$radiansToDegrees", r#"{ "$radiansToDegrees": 3 }"#),
    ("$rand", r#"{ "$lt": [{ "$rand": {} }, 1] }"#),
    ("$range", r#"{ "$range": [0, { "$ifNull": ["$qty", 1] }, 2] }"#),
    (
        "$reduce",
        r#"{ "$reduce": { "input": "$tags", "initialValue": "", "in": { "$concat": ["$$value", "$$this"] } } }"#,
    ),
    ("$regexFind", r#"{ "$regexFind": { "input": "$name", "regex": "a", "options": "i" } }"#),
    ("$regexFindAll", r#"{ "$regexFindAll": { "input": "$name", "regex": "a" } }"#),
    ("$regexMatch", r#"{ "$regexMatch": { "input": "$name", "regex": "^al", "options": "i" } }"#),
    ("$replaceAll", r#"{ "$replaceAll": { "input": "$name", "find": "a", "replacement": "o" } }"#),
    ("$replaceOne", r#"{ "$replaceOne": { "input": "$name", "find": "a", "replacement": "o" } }"#),
    ("$reverseArray", r#"{ "$reverseArray": "$tags" }"#),
    ("$round", r#"{ "$round": ["$price", 1] }"#),
    ("$rtrim", r#"{ "$rtrim": { "input": "xx--", "chars": "-" } }"#),
    ("$second", r#"{ "$second": "$created" }"#),
    ("$setDifference", r#"{ "$setDifference": ["$tags", ["red"]] }"#),
    ("$setEquals", r#"{ "$setEquals": [{ "$ifNull": ["$tags", []] }, ["blue", "red"]] }"#),
    ("$setField", r#"{ "$setField": { "field": "name", "input": "$nested", "value": "$qty" } }"#),
    ("$setIntersection", r#"{ "$setIntersection": ["$tags", ["red", "green"]] }"#),
    ("$setIsSubset", r#"{ "$setIsSubset": [["red"], { "$ifNull": ["$tags", []] }] }"#),
    ("$setUnion", r#"{ "$sortArray": { "input": { "$setUnion": ["$tags", ["zebra"]] }, "sortBy": 1 } }"#),
    ("$sin", r#"{ "$sin": "$qty" }"#),
    ("$sinh", r#"{ "$sinh": 1 }"#),
    ("$size", r#"{ "$size": { "$ifNull": ["$tags", []] } }"#),
    ("$slice", r#"{ "$slice": ["$scores", 1] }"#),
    ("$sortArray", r#"{ "$sortArray": { "input": "$scores", "sortBy": -1 } }"#),
    ("$split", r#"{ "$split": ["$note", " "] }"#),
    ("$sqrt", r#"{ "$sqrt": "$qty" }"#),
    ("$stdDevPop", r#"{ "$stdDevPop": "$scores" }"#),
    ("$stdDevSamp", r#"{ "$stdDevSamp": "$scores" }"#),
    ("$strLenBytes", r#"{ "$strLenBytes": { "$ifNull": ["$name", ""] } }"#),
    ("$strLenCP", r#"{ "$strLenCP": { "$ifNull": ["$name", ""] } }"#),
    ("$strcasecmp", r#"{ "$strcasecmp": ["$name", "ALPHA"] }"#),
    ("$substr", r#"{ "$substr": ["$name", 0, 2] }"#),
    ("$substrBytes", r#"{ "$substrBytes": ["$name", 0, 2] }"#),
    ("$substrCP", r#"{ "$substrCP": ["$name", 1, 2] }"#),
    ("$subtract", r#"{ "$subtract": ["$price", "$qty"] }"#),
    ("$subtract", r#"{ "$subtract": [{ "$toDate": "2025-01-01T00:00:00.000Z" }, "$created"] }"#),
    ("$sum", r#"{ "$sum": "$scores" }"#),
    (
        "$switch",
        r#"{ "$switch": { "branches": [{ "case": { "$gt": ["$qty", 5] }, "then": "many" }, { "case": { "$eq": ["$qty", 5] }, "then": "five" }], "default": "few" } }"#,
    ),
    ("$tan", r#"{ "$tan": "$qty" }"#),
    ("$tanh", r#"{ "$tanh": "$qty" }"#),
    ("$toBool", r#"{ "$toBool": "$qty" }"#),
    ("$toDate", r#"{ "$toDate": "$big" }"#),
    ("$toDecimal", r#"{ "$toDecimal": "$qty" }"#),
    ("$toDouble", r#"{ "$toDouble": "$qty" }"#),
    ("$toHashedIndexKey", r#"{ "$toHashedIndexKey": "$name" }"#),
    ("$toInt", r#"{ "$toInt": "$price" }"#),
    ("$toLong", r#"{ "$toLong": "$qty" }"#),
    ("$toLower", r#"{ "$toLower": "$name" }"#),
    ("$toObjectId", r#"{ "$toObjectId": "65a0000000000000000000a1" }"#),
    ("$toString", r#"{ "$toString": "$created" }"#),
    ("$toUUID", r#"{ "$toString": { "$toUUID": "0e3b9063-8abd-4eb3-9f9f-f4c59fd30a60" } }"#),
    ("$toUpper", r#"{ "$toUpper": "$name" }"#),
    ("$trim", r#"{ "$trim": { "input": " x " } }"#),
    ("$trunc", r#"{ "$trunc": ["$price", 1] }"#),
    ("$tsIncrement", r#"{ "$tsIncrement": "$stamp" }"#),
    ("$tsSecond", r#"{ "$tsSecond": "$stamp" }"#),
    ("$type", r#"{ "$type": "$qty" }"#),
    ("$unsetField", r#"{ "$unsetField": { "field": "a", "input": "$nested" } }"#),
    ("$week", r#"{ "$week": "$created" }"#),
    ("$year", r#"{ "$year": "$created" }"#),
    ("$zip", r#"{ "$zip": { "inputs": ["$tags", "$scores"], "useLongestLength": true, "defaults": ["none", 0] } }"#),
];

/// What a group makes of the values of its rows.
const OF_GROUPS: &[(&str, &str)] = &[
    (
        "$accumulator",
        r#"{ "$accumulator": { "init": "function() { return 0; }", "accumulate": "function(state, value) { return state + (value || 0); }", "accumulateArgs": ["$qty"], "merge": "function(a, b) { return a + b; }", "lang": "js" } }"#,
    ),
    ("$addToSet", r#"{ "$addToSet": { "$type": "$name" } }"#),
    ("$avg", r#"{ "$avg": "$price" }"#),
    ("$bottom", r#"{ "$bottom": { "output": "$name", "sortBy": { "qty": 1, "_id": 1 } } }"#),
    ("$bottomN", r#"{ "$bottomN": { "output": "$name", "sortBy": { "qty": 1, "_id": 1 }, "n": 2 } }"#),
    ("$count", r#"{ "$count": {} }"#),
    ("$first", r#"{ "$first": "$name" }"#),
    ("$firstN", r#"{ "$firstN": { "input": "$name", "n": 2 } }"#),
    ("$last", r#"{ "$last": "$name" }"#),
    ("$lastN", r#"{ "$lastN": { "input": "$name", "n": 2 } }"#),
    ("$max", r#"{ "$max": "$created" }"#),
    ("$maxN", r#"{ "$maxN": { "input": "$qty", "n": 2 } }"#),
    ("$median", r#"{ "$median": { "input": "$qty", "method": "approximate" } }"#),
    ("$mergeObjects", r#"{ "$mergeObjects": "$nested" }"#),
    ("$min", r#"{ "$min": "$created" }"#),
    ("$minN", r#"{ "$minN": { "input": "$qty", "n": 2 } }"#),
    ("$percentile", r#"{ "$percentile": { "input": "$qty", "p": [0.9], "method": "approximate" } }"#),
    ("$push", r#"{ "$push": { "n": "$name", "o": "$owner" } }"#),
    ("$stdDevPop", r#"{ "$stdDevPop": "$qty" }"#),
    ("$stdDevSamp", r#"{ "$stdDevSamp": "$qty" }"#),
    ("$sum", r#"{ "$sum": "$dec" }"#),
    ("$top", r#"{ "$top": { "output": "$name", "sortBy": { "qty": -1, "_id": 1 } } }"#),
    ("$topN", r#"{ "$topN": { "output": "$name", "sortBy": { "qty": -1, "_id": 1 }, "n": 2 } }"#),
];

/// What a window makes of the values of its rows.
const OF_WINDOWS: &[(&str, &str)] = &[
    ("$addToSet", r#"{ "$addToSet": "$active", "window": { "documents": [0, 0] } }"#),
    ("$avg", r#"{ "$avg": "$price", "window": { "documents": [-1, 1] } }"#),
    ("$bottom", r#"{ "$bottom": { "output": "$name", "sortBy": { "_id": 1 } } }"#),
    ("$bottomN", r#"{ "$bottomN": { "output": "$name", "sortBy": { "_id": 1 }, "n": 2 } }"#),
    ("$count", r#"{ "$count": {}, "window": { "documents": ["unbounded", "current"] } }"#),
    ("$covariancePop", r#"{ "$covariancePop": ["$price", "$flags"], "window": { "documents": [-2, 0] } }"#),
    ("$covarianceSamp", r#"{ "$covarianceSamp": ["$price", "$flags"], "window": { "documents": [-2, 0] } }"#),
    ("$denseRank", r#"{ "$denseRank": {} }"#),
    (
        "$derivative",
        r#"{ "$derivative": { "input": "$flags", "unit": "day" }, "window": { "range": [-90, 0], "unit": "day" } }"#,
    ),
    ("$documentNumber", r#"{ "$documentNumber": {} }"#),
    ("$expMovingAvg", r#"{ "$expMovingAvg": { "input": "$flags", "N": 2 } }"#),
    ("$first", r#"{ "$first": "$name", "window": { "documents": [-1, 0] } }"#),
    ("$firstN", r#"{ "$firstN": { "input": "$name", "n": 1 } }"#),
    (
        "$integral",
        r#"{ "$integral": { "input": "$flags", "unit": "day" }, "window": { "range": [-90, 0], "unit": "day" } }"#,
    ),
    ("$last", r#"{ "$last": "$name", "window": { "documents": [0, 1] } }"#),
    ("$lastN", r#"{ "$lastN": { "input": "$name", "n": 1 } }"#),
    ("$linearFill", r#"{ "$linearFill": "$gaps" }"#),
    ("$locf", r#"{ "$locf": "$gaps" }"#),
    ("$max", r#"{ "$max": "$qty", "window": { "documents": [-1, 0] } }"#),
    ("$maxN", r#"{ "$maxN": { "input": "$qty", "n": 2 } }"#),
    ("$median", r#"{ "$median": { "input": "$qty", "method": "approximate" } }"#),
    ("$min", r#"{ "$min": "$qty", "window": { "documents": [-1, 0] } }"#),
    ("$minN", r#"{ "$minN": { "input": "$qty", "n": 2 } }"#),
    ("$percentile", r#"{ "$percentile": { "input": "$qty", "p": [0.5], "method": "approximate" } }"#),
    ("$push", r#"{ "$push": "$name", "window": { "documents": [-1, 0] } }"#),
    ("$rank", r#"{ "$rank": {} }"#),
    ("$shift", r#"{ "$shift": { "output": "$name", "by": 1, "default": "none" } }"#),
    ("$stdDevPop", r#"{ "$stdDevPop": "$flags", "window": { "documents": [-1, 1] } }"#),
    ("$stdDevSamp", r#"{ "$stdDevSamp": "$flags", "window": { "documents": [-1, 1] } }"#),
    ("$sum", r#"{ "$sum": "$qty", "window": { "documents": ["unbounded", "current"] } }"#),
    ("$top", r#"{ "$top": { "output": "$name", "sortBy": { "_id": 1 } } }"#),
    ("$topN", r#"{ "$topN": { "output": "$name", "sortBy": { "_id": 1 }, "n": 2 } }"#),
];

/// Pipelines, by the stage they are the example of.
const STAGES: &[(&str, &str)] = &[
    ("$addFields", r#"[{ "$addFields": { "twice": { "$multiply": ["$qty", 2] } } }]"#),
    (
        "$bucket",
        r#"[{ "$bucket": { "groupBy": "$qty", "boundaries": [0, 5, 10], "default": "other", "output": { "n": { "$sum": 1 }, "names": { "$push": "$name" } } } }]"#,
    ),
    ("$bucketAuto", r#"[{ "$bucketAuto": { "groupBy": "$flags", "buckets": 2 } }]"#),
    ("$collStats", r#"[{ "$collStats": { "count": {} } }, { "$project": { "count": 1 } }]"#),
    ("$count", r#"[{ "$match": { "active": true } }, { "$count": "n" }]"#),
    (
        "$densify",
        r#"[{ "$match": { "gaps": { "$exists": true } } }, { "$densify": { "field": "gaps", "range": { "step": 1, "bounds": "full" } } }, { "$project": { "_id": 0, "gaps": 1 } }]"#,
    ),
    (
        "$documents",
        r#"[{ "$limit": 1 }, { "$lookup": { "pipeline": [{ "$documents": [{ "a": 1 }, { "a": 2 }] }, { "$match": { "a": { "$gt": 1 } } }], "as": "made" } }, { "$project": { "made": 1 } }]"#,
    ),
    (
        "$facet",
        r#"[{ "$facet": { "active": [{ "$match": { "active": true } }, { "$count": "n" }], "late": [{ "$match": { "created": { "$gte": { "$date": "2024-03-01T00:00:00.000Z" } } } }, { "$project": { "name": 1 } }] } }]"#,
    ),
    (
        "$fill",
        r#"[{ "$fill": { "sortBy": { "_id": 1 }, "output": { "gaps": { "method": "linear" }, "qty": { "value": 0 } } } }, { "$project": { "gaps": 1, "qty": 1 } }]"#,
    ),
    (
        "$geoNear",
        r#"[{ "$geoNear": { "near": { "type": "Point", "coordinates": [72.5, 23.0] }, "distanceField": "far", "key": "place", "query": { "owner": { "$oid": "65a0000000000000000000a1" } } } }, { "$project": { "name": 1, "far": 1 } }]"#,
    ),
    (
        "$geoNear",
        r#"[{ "$geoNear": { "near": { "type": "Point", "coordinates": [72.5, 23.0] }, "distanceField": "far", "key": "place", "query": { "created": { "$gte": { "$date": "2024-02-01T00:00:00.000Z" } } } } }, { "$project": { "name": 1 } }]"#,
    ),
    (
        "$graphLookup",
        r#"[{ "$graphLookup": { "from": "things", "startWith": "$parent", "connectFromField": "parent", "connectToField": "_id", "as": "above", "depthField": "steps" } }, { "$set": { "above": { "$sortArray": { "input": "$above", "sortBy": { "_id": 1 } } } } }, { "$project": { "above.name": 1, "above.steps": 1 } }]"#,
    ),
    (
        "$graphLookup",
        r#"[{ "$graphLookup": { "from": "things", "startWith": "$parent", "connectFromField": "parent", "connectToField": "_id", "as": "above", "restrictSearchWithMatch": { "created": { "$lt": { "$date": "2024-03-01T00:00:00.000Z" } } } } }, { "$set": { "above": { "$sortArray": { "input": "$above", "sortBy": { "_id": 1 } } } } }, { "$project": { "above.name": 1 } }]"#,
    ),
    ("$group", r#"[{ "$group": { "_id": "$owner", "n": { "$sum": 1 } } }, { "$sort": { "_id": 1 } }]"#),
    ("$indexStats", r#"[{ "$indexStats": {} }, { "$sort": { "name": 1 } }, { "$project": { "name": 1, "key": 1 } }]"#),
    ("$limit", r#"[{ "$sort": { "_id": 1 } }, { "$limit": 2 }]"#),
    ("$listSearchIndexes", r#"[{ "$listSearchIndexes": {} }]"#),
    (
        "$lookup",
        r#"[{ "$lookup": { "from": "things", "localField": "parent", "foreignField": "_id", "as": "above" } }, { "$project": { "above.name": 1 } }]"#,
    ),
    (
        "$lookup",
        r#"[{ "$lookup": { "from": "things", "let": { "id": "$_id" }, "pipeline": [{ "$match": { "$expr": { "$eq": ["$parent", "$$id"] } } }, { "$project": { "name": 1 } }], "as": "below" } }, { "$project": { "below": 1 } }]"#,
    ),
    (
        "$lookup",
        r#"[{ "$limit": 1 }, { "$lookup": { "from": "things", "pipeline": [{ "$match": { "owner": { "$oid": "65a0000000000000000000a1" }, "created": { "$gt": { "$date": "2024-01-15T00:00:00.000Z" } } } }, { "$project": { "name": 1 } }], "as": "others" } }, { "$project": { "others": 1 } }]"#,
    ),
    (
        "$match",
        r#"[{ "$match": { "owner": { "$oid": "65a0000000000000000000a1" }, "created": { "$gte": { "$date": "2024-02-29T10:20:30.000Z" } } } }]"#,
    ),
    ("$match", r#"[{ "$match": { "tags": { "$in": [] } } }, { "$count": "n" }]"#),
    ("$match", r#"[{ "$match": { "$and": [{ "tags": { "$in": [] } }, { "qty": 5 }] } }]"#),
    (
        "$match",
        r#"[{ "$match": { "$or": [{ "tags": { "$in": [] } }] } }, { "$group": { "_id": null, "n": { "$sum": 1 } } }]"#,
    ),
    (
        "$merge",
        r#"[{ "$project": { "name": 1 } }, { "$merge": { "into": "merged", "on": "_id", "whenMatched": "replace", "whenNotMatched": "insert" } }]"#,
    ),
    ("$out", r#"[{ "$project": { "name": 1 } }, { "$out": "written" }]"#),
    ("$planCacheStats", r#"[{ "$planCacheStats": {} }, { "$count": "n" }]"#),
    ("$project", r#"[{ "$project": { "name": 1, "first": { "$arrayElemAt": ["$tags", 0] }, "items.sku": 1 } }]"#),
    (
        "$redact",
        r#"[{ "$redact": { "$cond": [{ "$eq": ["$active", false] }, "$$PRUNE", "$$DESCEND"] } }, { "$project": { "name": 1 } }]"#,
    ),
    (
        "$replaceRoot",
        r#"[{ "$match": { "nested": { "$exists": true } } }, { "$replaceRoot": { "newRoot": "$nested" } }]"#,
    ),
    ("$replaceWith", r#"[{ "$replaceWith": { "n": "$name", "o": "$owner" } }]"#),
    ("$sample", r#"[{ "$sample": { "size": 3 } }, { "$count": "n" }]"#),
    ("$set", r#"[{ "$set": { "nested.c": "$qty", "seen": { "$toDate": "2024-01-01" } } }]"#),
    (
        "$setWindowFields",
        r#"[{ "$setWindowFields": { "partitionBy": "$active", "sortBy": { "created": 1 }, "output": { "sum": { "$sum": "$qty", "window": { "documents": ["unbounded", "current"] } } } } }, { "$sort": { "_id": 1 } }, { "$project": { "sum": 1 } }]"#,
    ),
    ("$skip", r#"[{ "$sort": { "_id": 1 } }, { "$skip": 2 }]"#),
    ("$sort", r#"[{ "$sort": { "active": 1, "qty": -1, "_id": 1 } }]"#),
    (
        "$sortByCount",
        r#"[{ "$unwind": "$tags" }, { "$sortByCount": "$tags" }, { "$sort": { "count": -1, "_id": 1 } }]"#,
    ),
    (
        "$unionWith",
        r#"[{ "$project": { "name": 1 } }, { "$unionWith": { "coll": "things", "pipeline": [{ "$match": { "created": { "$lt": { "$date": "2024-01-15T00:00:00.000Z" } } } }, { "$project": { "qty": 1 } }] } }]"#,
    ),
    ("$unset", r#"[{ "$unset": ["items", "nested.a", "place"] }]"#),
    (
        "$unwind",
        r#"[{ "$unwind": { "path": "$items", "includeArrayIndex": "at", "preserveNullAndEmptyArrays": true } }, { "$project": { "items": 1, "at": 1 } }]"#,
    ),
    // What a server takes for no collection, on Atlas only, or in a cluster : both say so with the same words.
    ("$changeStream", r#"[{ "$changeStream": { "fullDocument": "none" } }, { "$limit": 1 }]"#),
    ("$changeStreamSplitLargeEvent", r#"[{ "$changeStreamSplitLargeEvent": {} }]"#),
    ("$currentOp", r#"[{ "$currentOp": {} }]"#),
    ("$listCatalog", r#"[{ "$listCatalog": {} }, { "$project": { "name": 1, "type": 1 } }]"#),
    ("$listClusterCatalog", r#"[{ "$listClusterCatalog": {} }]"#),
    ("$listLocalSessions", r#"[{ "$listLocalSessions": {} }]"#),
    ("$listSampledQueries", r#"[{ "$listSampledQueries": {} }]"#),
    ("$listSessions", r#"[{ "$listSessions": {} }]"#),
    ("$querySettings", r#"[{ "$querySettings": {} }]"#),
    ("$queryStats", r#"[{ "$queryStats": {} }]"#),
    ("$rankFusion", r#"[{ "$rankFusion": { "input": { "pipelines": { "a": [{ "$sort": { "qty": 1 } }] } } } }]"#),
    ("$search", r#"[{ "$search": { "text": { "path": "name", "query": "Alpha" } } }]"#),
    ("$searchBeta", r#"[{ "$searchBeta": { "text": { "path": "name", "query": "Alpha" } } }]"#),
    ("$searchMeta", r#"[{ "$searchMeta": { "exists": { "path": "name" } } }]"#),
    ("$shardedDataDistribution", r#"[{ "$shardedDataDistribution": {} }]"#),
    (
        "$vectorSearch",
        r#"[{ "$vectorSearch": { "index": "v", "path": "scores", "queryVector": [1, 2], "numCandidates": 5, "limit": 1 } }]"#,
    ),
];

/// Stages a server counts and no client may send : it says so itself.
const NO_STAGES: [&str; 6] = [
    "$listCachedAndActiveUsers",
    "$mergeCursors",
    "$operationMetrics",
    "$queue",
    "$setMetadata",
    "$setVariableFromSubPipeline",
];

/// Changes, by the operator they are the example of.
const CHANGES: &[(&str, &str)] = &[
    (
        "$set",
        r#"{ "$set": { "name": "New", "nested.a.b": 5, "owner": { "$oid": "65a0000000000000000000a2" }, "created": { "$date": "2030-01-01T00:00:00.000Z" } } }"#,
    ),
    ("$unset", r#"{ "$unset": { "note": "", "nested.a": "" } }"#),
    ("$inc", r#"{ "$inc": { "qty": 2, "price": -0.5 } }"#),
    ("$mul", r#"{ "$mul": { "qty": 3 } }"#),
    ("$min", r#"{ "$min": { "qty": 4, "created": { "$date": "2024-02-01T00:00:00.000Z" } } }"#),
    ("$max", r#"{ "$max": { "qty": 6 } }"#),
    ("$rename", r#"{ "$rename": { "note": "remark" } }"#),
    ("$setOnInsert", r#"{ "$set": { "name": "x" }, "$setOnInsert": { "qty": 1 } }"#),
    ("$push", r#"{ "$push": { "tags": "new" } }"#),
    ("$push", r#"{ "$push": { "scores": { "$each": [70, 99], "$position": 0, "$slice": 3, "$sort": -1 } } }"#),
    ("$addToSet", r#"{ "$addToSet": { "tags": { "$each": ["red", "extra"] } } }"#),
    ("$pop", r#"{ "$pop": { "scores": -1 } }"#),
    ("$pull", r#"{ "$pull": { "scores": { "$gte": 90 }, "items": { "sku": "a" } } }"#),
    ("$pullAll", r#"{ "$pullAll": { "tags": ["red", "green"] } }"#),
    ("$bit", r#"{ "$bit": { "flags": { "xor": 5 } } }"#),
    ("$[]", r#"{ "$inc": { "items.$[].qty": 10 } }"#),
    (
        "a pipeline",
        r#"[{ "$set": { "qty": { "$add": [{ "$ifNull": ["$qty", 0] }, 1] }, "both": { "$concat": ["$name", "!"] } } }, { "$unset": "note" }]"#,
    ),
];

/// What a query selects and how it orders its rows.
const READS: &[(&str, &str)] = &[
    ("$slice", r#"{ "find": {}, "select": { "name": 1, "scores": { "$slice": 1 } } }"#),
    ("$slice", r#"{ "find": {}, "select": { "scores": { "$slice": [-1, 1] }, "name": 1 } }"#),
    ("$elemMatch", r#"{ "find": {}, "select": { "items": { "$elemMatch": { "qty": { "$gt": 5 } } } } }"#),
    (
        "$elemMatch",
        r#"{ "find": {}, "select": { "items": { "$elemMatch": { "ref": { "$oid": "65a0000000000000000000b1" } } } } }"#,
    ),
    ("$", r#"{ "find": { "scores": { "$gt": 90 } }, "select": { "scores.$": 1 } }"#),
    (
        "$meta",
        r#"{ "find": { "$text": { "$search": "tea" } }, "select": { "name": 1, "score": { "$meta": "textScore" } }, "sort": { "score": { "$meta": "textScore" }, "_id": 1 } }"#,
    ),
    (
        "an expression",
        r#"{ "find": { "qty": { "$gt": 1 } }, "select": { "twice": { "$multiply": ["$qty", 2] } }, "sort": { "qty": -1, "_id": 1 }, "skip": 1, "limit": 2 }"#,
    ),
];

/// The values of an example as they are : `$oid` and `$date` stand for an id and a date.
fn typed(value: &Bson) -> Bson {
    match value {
        Bson::Document(object) => {
            if let (1, Ok(id)) = (object.len(), object.get_str("$oid")) {
                return Bson::ObjectId(ObjectId::parse_str(id).expect("an id"));
            }
            if let (1, Ok(date)) = (object.len(), object.get_str("$date")) {
                return Bson::DateTime(bson::DateTime::parse_rfc3339_str(date).expect("a date"));
            }
            Bson::Document(object.iter().map(|(key, value)| (key.clone(), typed(value))).collect())
        }
        Bson::Array(items) => items.iter().map(typed).collect::<Vec<_>>().into(),
        other => other.clone(),
    }
}

/// The values of an example as JSON has them : an id and a date are texts.
fn as_text(value: &Bson) -> Bson {
    match value {
        Bson::Document(object) => {
            if let (1, Some((key, text))) = (object.len(), object.iter().next())
                && (key == "$oid" || key == "$date")
            {
                return text.clone();
            }
            Bson::Document(object.iter().map(|(key, value)| (key.clone(), as_text(value))).collect())
        }
        Bson::Array(items) => items.iter().map(as_text).collect::<Vec<_>>().into(),
        other => other.clone(),
    }
}

fn example(json: &str) -> Bson {
    am_value::json::parse(json).unwrap_or_else(|error| panic!("{json} : {error:?}"))
}

fn id(last: &str) -> ObjectId {
    ObjectId::parse_str(format!("65a00000000000000000{last:0>4}")).expect("an id")
}

fn date(text: &str) -> bson::DateTime {
    bson::DateTime::parse_rfc3339_str(text).expect("a date")
}

/// The rows the examples are asked of.
fn things() -> Vec<Document> {
    let place = |east: f64, north: f64| doc! { "type": "Point", "coordinates": [east, north] };
    let stamp = |time: u32| Bson::Timestamp(bson::Timestamp { time, increment: 3 });
    let decimal = |text: &str| Bson::Decimal128(text.parse().expect("a decimal"));
    vec![
        doc! {
            "_id": id("1"), "name": "Alpha", "qty": 5, "price": 12.5, "big": 5_000_000_000_i64, "dec": decimal("10.25"), "tags": ["red", "blue"],
            "scores": [80, 95], "items": [{ "sku": "a", "qty": 2, "at": date("2024-01-01T00:00:00Z"), "ref": id("b1") }, { "sku": "b", "qty": 7 }],
            "created": date("2024-01-10T08:00:00Z"), "owner": id("a1"), "active": true, "place": place(72.5, 23.0), "spot": [1, 2], "flags": 35,
            "nested": { "a": { "b": 1 }, "c": [1, 2] }, "nothing": Bson::Null, "note": "green tea and milk", "stamp": stamp(1_700_000_000), "gaps": 1,
        },
        doc! {
            "_id": id("2"), "name": "beta", "qty": 3, "price": 2.0, "big": 7_i64, "dec": decimal("0.1"), "tags": ["green"], "scores": [70],
            "items": [{ "sku": "b", "qty": 1, "ref": id("b2") }], "created": date("2024-02-29T10:20:30Z"), "owner": id("a1"), "active": false,
            "place": place(72.6, 23.1), "spot": [3, 4], "flags": 2, "nested": { "a": { "b": 2 } }, "note": "black tea", "parent": id("1"),
            "stamp": stamp(1_600_000_000),
        },
        doc! {
            "_id": id("3"), "name": "Gamma", "qty": 20, "price": 100.0, "big": 6_000_000_000_i64, "tags": [], "scores": [91, 60, 99],
            "created": date("2024-03-05T23:59:59.500Z"), "owner": id("a2"), "active": true, "place": place(80.0, 10.0), "spot": [50, 60], "flags": 0,
            "note": "coffee", "parent": id("2"), "gaps": 5,
        },
        doc! {
            "_id": id("4"), "name": "delta", "price": 5.5, "dec": decimal("3"), "tags": ["red"], "created": date("2025-01-01T00:00:00Z"),
            "owner": id("a3"), "active": true, "flags": 7, "note": "tea", "stamp": stamp(5),
        },
        doc! { "_id": id("5"), "name": "Épsilon", "qty": 5, "price": 5.0, "active": false, "flags": -1, "created": date("1969-12-31T00:00:00Z") },
    ]
}

/// The schema of the rows.
fn columns() -> Document {
    doc! {
        "_id": { "__type": "objectId", "isPrimaryKey": true }, "name": "string", "qty": "number", "price": "number", "big": "number", "dec": "number",
        "tags": ["string"], "scores": ["number"], "items": [{ "sku": "string", "qty": "number", "at": "date", "ref": "objectId" }], "created": "date",
        "owner": "objectId", "active": "boolean", "place": { "type": "string", "coordinates": ["number"] }, "spot": ["number"], "flags": "number",
        "nested": { "a": { "b": "number" }, "c": ["number"] }, "nothing": "string", "note": "string", "parent": "objectId", "gaps": "number",
        "stamp": "any",
    }
}

/// What the driver answers, as JSON, or the words of the server.
type Told = Result<String, String>;

struct Things {
    site: Site,
    rows: Collection<Document>,
}

impl Things {
    async fn open(name: &str) -> Option<Self> {
        let site = Site::open(name, "MONGO_DB", "AM_TEST_MONGODB").await?;
        let database = crate::testing::mongodb_of_instances().await.database(&site.database);
        let rows = database.collection::<Document>("things");
        rows.insert_many(things()).await.expect("the rows");
        for keys in [doc! { "place": "2dsphere" }, doc! { "spot": "2d" }, doc! { "note": "text" }] {
            rows.create_index(mongodb::IndexModel::builder().keys(keys).build()).await.expect("an index");
        }
        let schema = |table: &str| {
            doc! {
                "user": site.account, "active": true, "instanceName": "db", "databaseName": &site.database, "collectionName": table,
                "properties": columns(), "calculated": { "primaryKey": "_id" },
            }
        };
        site.store(collection::SCHEMAS, vec![schema("things"), schema("copy")]).await;
        Some(Self { site, rows })
    }

    fn api(kind: K, schema: bool) -> InstanceApi {
        InstanceApi { kind, schema }
    }

    /// Compares an answer of an API with the one of the driver.
    fn compare(&mut self, what: &str, said: &Said, told: &Told) {
        let is_right = match told {
            Ok(rows) => said.status == 200 && am_value::json::to_string(&said.data) == *rows,
            // Refused by the server : with the same words.
            Err(words) => said.status >= 400 && said.message.contains(words.as_str()),
        };
        let shown = format!(
            "{} {} {}\n    the driver : {told:?}",
            said.status,
            am_value::json::to_string(&said.data),
            said.message
        );
        self.site.check(what, is_right, &shown);
    }

    async fn close(mut self) {
        let wrong = std::mem::take(&mut self.site.wrong);
        self.site.close().await;
        assert!(wrong.is_empty(), "{} wrong :\n{}\n", wrong.len(), wrong.join("\n"));
    }

    async fn found(&self, find: &Document) -> Told {
        let rows = async { self.rows.find(find.clone()).await?.try_collect::<Vec<_>>().await };
        told(rows.await)
    }

    async fn aggregated(&self, stages: &Bson) -> Told {
        let stages = stages.as_array().into_iter().flatten().filter_map(Bson::as_document).cloned();
        let rows = async { self.rows.aggregate(stages).await?.try_collect::<Vec<_>>().await };
        told(rows.await)
    }
}

fn told(rows: Result<Vec<Document>, mongodb::error::Error>) -> Told {
    match rows {
        Ok(rows) => Ok(am_value::json::to_string(&Bson::from(rows))),
        Err(error) => Err(match *error.kind {
            mongodb::error::ErrorKind::Command(ref said) => said.message.clone(),
            ref other => other.to_string(),
        }),
    }
}

/// Every operator the server knows has an example.
#[tokio::test]
async fn every_operator_a_server_knows_has_an_example() {
    let Ok(server) = std::env::var("AM_TEST_MONGODB") else { return };
    let client = mongodb::Client::with_uri_str(&server).await.expect("a client");
    let status = client.database("admin").run_command(doc! { "serverStatus": 1 }).await.expect("the server says it");
    let metrics = status.get_document("metrics").expect("what it counts");
    let counted = metrics.get_document("operatorCounters").expect("the operators it knows");
    let names = |of: &[(&str, &str)]| of.iter().map(|(name, _)| (*name).to_owned()).collect::<BTreeSet<String>>();
    let mut stages = names(STAGES);
    stages.extend(NO_STAGES.map(str::to_owned));
    let mut missing = Vec::new();
    for (kind, known, given) in [
        ("condition", counted.get_document("match").ok(), names(CONDITIONS)),
        ("expression", counted.get_document("expressions").ok(), names(EXPRESSIONS)),
        ("group", counted.get_document("groupAccumulators").ok(), names(OF_GROUPS)),
        ("window", counted.get_document("windowAccumulators").ok(), names(OF_WINDOWS)),
        ("stage", metrics.get_document("aggStageCounters").ok(), stages),
    ] {
        let known: Vec<&String> =
            known.map(|known| known.keys().filter(|name| !name.starts_with("$_")).collect()).unwrap_or_default();
        assert!(!known.is_empty(), "{kind}");
        missing.extend(known.into_iter().filter(|name| !given.contains(*name)).map(|name| format!("{kind} {name}")));
    }
    assert!(missing.is_empty(), "no example of {missing:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn operators_of_a_condition() {
    let Some(mut things) = Things::open("mongo_conditions").await else { return };
    // The patterns of API Maker, alone and beside each other, as the expressions they stand for.
    let regex = am_value::js::value::regex;
    let first = things.rows.find_one(doc! {}).sort(doc! { "_id": 1 }).await.expect("read").expect("a row");
    let name = first.get_str("name").expect("a name").to_owned();
    let (start, end) = (&name[..1], &name[name.len() - 1..]);
    let (starts, ends) = (regex(&format!("^{start}"), "is"), regex(&format!("{end}$"), "is"));
    let both = doc! { "$and": [{ "name": starts.clone() }, { "name": ends.clone() }] };
    for (asked, meant) in [
        (bson!({ "name": { "$like": format!("{start}%") } }), doc! { "name": starts.clone() }),
        (bson!({ "name": { "$like": format!("{start}%"), "$regex": format!("%{end}") } }), both.clone()),
        (bson!({ "name": { "$regex": format!("%{end}"), "$like": format!("{start}%") } }), both.clone()),
        (
            bson!({ "$nor": [{ "name": { "$regex": format!("%{end}"), "$like": format!("{start}%") } }] }),
            doc! { "$nor": [both.clone()] },
        ),
        (
            bson!({ "name": { "$not": { "$regex": format!("%{end}"), "$like": format!("{start}%") } } }),
            doc! { "$nor": [both.clone()] },
        ),
    ] {
        let told = things.found(&meant).await;
        for schema in [true, false] {
            let body = (None, Document::new(), bson!({ "find": asked.clone() }));
            let said = things.site.ask("", "things", Things::api(K::Query, schema), body).await;
            things.compare(&format!("{asked} : {schema}"), &said, &told);
        }
        let stages = (None, Document::new(), bson!([{ "$match": asked.clone() }]));
        let said = things.site.ask("", "things", Things::api(K::Aggregate, true), stages).await;
        things.compare(&format!("{asked} : a pipeline"), &said, &told);
    }
    for (name, json) in CONDITIONS {
        let find = typed(&example(json)).as_document().cloned().expect("a condition");
        let asked = as_text(&example(json));
        let told = things.found(&find).await;
        let body = || (None, Document::new(), bson!({ "find": asked.clone() }));
        for schema in [true, false] {
            for kind in [K::Query, K::QueryStream] {
                let said = things.site.ask("", "things", Things::api(kind, schema), body()).await;
                things.compare(&format!("{name} {json} : {kind:?} {schema}"), &said, &told);
            }
            let query = doc! { "find": am_value::json::to_string(&asked) };
            let said =
                things.site.ask("", "things", Things::api(K::GetAll, schema), (None, query, Bson::Undefined)).await;
            things.compare(&format!("{name} {json} : get all {schema}"), &said, &told);

            let rows = told.as_ref().map(|rows| example(rows).as_array().map_or(0, Vec::len));
            let count = rows.map(|rows| rows.to_string()).map_err(Clone::clone);
            let said = things.site.ask("", "things", Things::api(K::Count, schema), body()).await;
            things.compare(&format!("{name} {json} : count {schema}"), &said, &count);
            let total = bson!({ "find": asked.clone(), "limit": 1, "getTotalCount": true });
            let request =
                things.site.request("", "things", Things::api(K::Query, schema), (None, Document::new(), total));
            let envelope =
                Box::pin(crate::instance::call(&things.site.app, request, Things::api(K::Query, schema))).await;
            let envelope = envelope.expect("an answer");
            let counted = envelope.get("totalCount").map(am_value::json::to_string).unwrap_or_default();
            things.site.check(
                &format!("{name} {json} : total count {schema}"),
                count.is_err() || count.as_deref() == Ok(counted.as_str()),
                &format!("{counted}, not {count:?}"),
            );

            // The names of the rows, each once.
            let names = match told.as_ref() {
                Ok(rows) => {
                    let rows = example(rows);
                    let names =
                        rows.as_array().into_iter().flatten().filter_map(|row| row.as_document()?.get("name").cloned());
                    let names: BTreeSet<String> = names.map(|name| am_value::json::to_string(&name)).collect();
                    Ok(format!(
                        "[{}]",
                        names.into_iter().map(|name| format!(r#"{{"name":{name}}}"#)).collect::<Vec<_>>().join(",")
                    ))
                }
                Err(words) => Err(words.clone()),
            };
            let api = Things::api(K::DistinctQuery, schema);
            let mut request = things.site.request("", "things", api, body());
            request.params.insert("field", "name");
            let envelope = Box::pin(crate::instance::call(&things.site.app, request, api)).await.expect("an answer");
            let said = Said::of(&envelope);
            things.compare(&format!("{name} {json} : distinct {schema}"), &said, &names);
        }
    }
    things.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn operators_of_an_expression_a_group_and_a_window() {
    let Some(mut things) = Things::open("mongo_expressions").await else { return };
    let in_order = bson!({ "$sort": { "_id": 1 } });
    let mut asked: Vec<(String, Bson)> = Vec::new();
    for (name, json) in EXPRESSIONS {
        asked.push((format!("{name} {json}"), bson!([in_order.clone(), { "$project": { "r": example(json) } }])));
    }
    for (name, json) in OF_GROUPS {
        asked.push((
            format!("group {name}"),
            bson!([in_order.clone(), { "$group": { "_id": null, "r": example(json) } }]),
        ));
    }
    for (name, json) in OF_WINDOWS {
        // (By a date for the ones which go by time.)
        let by = if matches!(*name, "$derivative" | "$integral" | "$linearFill") { "created" } else { "_id" };
        let window = bson!({ "$setWindowFields": { "sortBy": { by: 1 }, "output": { "r": example(json) } } });
        asked.push((format!("window {name}"), bson!([window, { "$sort": { "_id": 1 } }, { "$project": { "r": 1 } }])));
    }
    for (what, stages) in asked {
        let told = things.aggregated(&stages).await;
        // An example which is no good shows nothing.
        things.site.check(&format!("the example of {what}"), told.is_ok(), &format!("{told:?}"));
        for schema in [true, false] {
            let said = things
                .site
                .ask("", "things", Things::api(K::Aggregate, schema), (None, Document::new(), stages.clone()))
                .await;
            things.compare(&format!("{what} : {schema}"), &said, &told);
        }
    }
    things.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn stages_of_an_aggregation() {
    let Some(mut things) = Things::open("mongo_stages").await else { return };
    let database = things.rows.client().database(&things.site.database);
    for (name, json) in STAGES {
        let told = things.aggregated(&typed(&example(json))).await;
        for schema in [true, false] {
            let stages = as_text(&example(json));
            let said =
                things.site.ask("", "things", Things::api(K::Aggregate, schema), (None, Document::new(), stages)).await;
            things.compare(&format!("{name} {json} : {schema}"), &said, &told);
        }
    }
    for written in ["merged", "written"] {
        let count = database.collection::<Document>(written).count_documents(doc! {}).await.expect("counted");
        things.site.check(written, count == 5, &count.to_string());
    }
    // An order as a text, and the values of a first `$match` which follow a column of another table are of API Maker.
    let told = things.aggregated(&bson!([{ "$sort": { "qty": -1, "_id": 1 } }, { "$limit": 2 }])).await;
    let stages = bson!([{ "$sort": "-qty,_id" }, { "$limit": 2 }]);
    let said = things.site.ask("", "things", Things::api(K::Aggregate, true), (None, Document::new(), stages)).await;
    things.compare("$sort as a text", &said, &told);
    things.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn operators_of_an_update() {
    let Some(mut things) = Things::open("mongo_changes").await else { return };
    let database = things.rows.client().database(&things.site.database);
    let (copy, own) = (database.collection::<Document>("copy"), database.collection::<Document>("own"));
    // A filter which finds every row though its words may not tell removes nothing.
    for find in [bson!({}), bson!({ "$and": [{}] }), bson!({ "$or": [{}, { "name": "a" }] }), bson!({ "$nor": [] })] {
        for schema in [true, false] {
            let body = (None, Document::new(), bson!({ "find": find.clone() }));
            let said = things.site.ask("", "things", Things::api(K::QueryDelete, schema), body).await;
            let is_refused = said.status >= 400 && said.message.contains("having query to remove data");
            let is_there = things.rows.count_documents(doc! {}).await.expect("counted") > 0;
            let what = format!("remove by {find}, {schema}");
            things.site.check(&what, is_refused && is_there, &format!("{} {}", said.status, said.message));
        }
    }
    for (name, json) in CHANGES {
        // Rows whose lists are there.
        let find = doc! { "scores": { "$exists": true }, "items": { "$exists": true }, "flags": { "$gt": 0 } };
        let change = typed(&example(json));
        for schema in [true, false] {
            for rows in [&copy, &own] {
                rows.delete_many(doc! {}).await.expect("emptied");
                rows.insert_many(things_of(schema)).await.expect("the rows");
            }
            let update = match &change {
                Bson::Array(stages) => mongodb::options::UpdateModifications::Pipeline(
                    stages.iter().filter_map(Bson::as_document).cloned().collect(),
                ),
                other => {
                    mongodb::options::UpdateModifications::Document(other.as_document().cloned().expect("a change"))
                }
            };
            let changed = own.update_many(find.clone(), update).await.expect("changed").modified_count;
            things.site.check(&format!("the example of {name}"), changed > 0, &format!("{json} changes nothing"));
            let body = bson!({ "find": find.clone(), "updateData": as_text(&example(json)) });
            let api = Things::api(K::UpdateMany, schema);
            let said = things.site.ask("", "copy", api, (None, Document::new(), body)).await;
            if schema {
                // An update by the schema takes columns : it says so, and changes nothing.
                things.site.check(
                    &format!("{name} : update many by the schema"),
                    said.status == 400 && said.message.contains("Property not found in schema"),
                    &format!("{} {} {}", said.status, said.data, said.message),
                );
                continue;
            }
            let of = |rows: Collection<Document>| async move {
                let rows = rows.find(doc! {}).sort(doc! { "_id": 1 }).await.expect("read");
                am_value::json::to_string(&Bson::from(rows.try_collect::<Vec<_>>().await.expect("read")))
            };
            let (ours, theirs) = (of(copy.clone()).await, of(own.clone()).await);
            things.site.check(
                &format!("{name} {json} : update many {schema}"),
                said.status == 200 && ours == theirs,
                &format!("{} {} {}\n    {ours}\n    the driver : {theirs}", said.status, said.data, said.message),
            );
        }
    }
    things.close().await;
}

/// The rows of an update. (A schema has no type for a stamp : the ones of a table with one go without.)
fn things_of(schema: bool) -> Vec<Document> {
    let mut rows = things();
    if schema {
        rows.iter_mut().for_each(|row| drop(row.remove("stamp")));
    }
    rows
}

#[tokio::test(flavor = "multi_thread")]
async fn selections_and_orders() {
    let Some(mut things) = Things::open("mongo_reads").await else { return };
    for (name, json) in READS {
        let query = typed(&example(json)).as_document().cloned().expect("a query");
        let part = |of: &str| query.get_document(of).ok().cloned();
        let number = |of: &str| query.get(of).and_then(am_value::js::value::as_number);
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "small numbers of the examples")]
        let read = async {
            let mut find = things.rows.find(part("find").unwrap_or_default());
            if let Some(select) = part("select") {
                find = find.projection(select);
            }
            if let Some(sort) = part("sort") {
                find = find.sort(sort);
            }
            if let Some(skip) = number("skip") {
                find = find.skip(skip as u64);
            }
            if let Some(limit) = number("limit") {
                find = find.limit(limit as i64);
            }
            find.await?.try_collect::<Vec<_>>().await
        };
        let told = told(read.await);
        things.site.check(&format!("the example of {name}"), told.is_ok(), &format!("{told:?}"));
        for schema in [true, false] {
            let body = (None, Document::new(), as_text(&example(json)));
            let said = things.site.ask("", "things", Things::api(K::Query, schema), body).await;
            if schema && *name == "an expression" {
                // Nothing is computed there : it could show a column the caller may not read.
                let is_refused = said.status >= 400 && said.message.contains("Unable to find [twice] columns");
                things.site.check(name, is_refused, &format!("{} {} {}", said.status, said.data, said.message));
                continue;
            }
            things.compare(&format!("{name} {json} : {schema}"), &said, &told);
        }
    }
    things.close().await;
}
