use bson::bson;

use super::*;

fn settings(owner: Document) -> Document {
    doc! { "rowAccess": "owner", "rowOwner": owner }
}

fn read(owner: &Document) -> RowOwner {
    declared(&settings(owner.clone())).expect("an owner").unwrap_or_else(|problem| panic!("{owner} : {problem}"))
}

#[test]
fn the_settings_say_whose_a_row_is() {
    assert_eq!(declared(&doc! {}), None);
    assert_eq!(declared(&doc! { "rowAccess": Bson::Null }), None);
    assert_eq!(declared(&doc! { "rowAccess": "shared" }), None);
    let own = read(&doc! { "column": " customer_id ", "identity": "authAMDB._id" });
    assert_eq!((own.column.as_str(), own.way.len(), own.identity.as_str()), ("customer_id", 0, "authAMDB._id"));
    let one = doc! { "column": "ticket_id", "table": "tickets", "ownerColumn": "user_id" };
    for through in [Bson::Document(one.clone()), bson!([one])] {
        let hangs = read(&doc! { "through": through, "authorColumn": "user_id", "identity": "authGoogle.sub" });
        assert_eq!((hangs.column.as_str(), hangs.author.as_deref()), ("ticket_id", Some("user_id")));
        assert_eq!(hangs.way.len(), 1);
        assert_eq!((hangs.way[0].table.as_str(), hangs.way[0].by.as_str()), ("tickets", "user_id"));
    }
    // Two tables away : the one persons own is read first.
    let two = read(&doc! {
        "through": [
            { "column": "item_id", "table": "order_items", "key": "id" },
            { "column": "order_id", "table": "orders", "ownerColumn": "customer_id", "database": "shop" },
        ],
        "identity": "authAMDB._id",
    });
    assert_eq!(two.column, "item_id");
    let way: Vec<(&str, &str)> = two.way.iter().map(|step| (step.table.as_str(), step.by.as_str())).collect();
    assert_eq!(way, [("orders", "customer_id"), ("order_items", "order_id")]);
    assert_eq!((two.way[0].database.as_deref(), two.way[1].key.as_deref()), (Some("shop"), Some("id")));
}

/// What can not be read is told to who writes it, and lets nobody in.
#[test]
fn settings_which_can_not_be_read_say_what_is_wrong() {
    let identity = "authAMDB._id";
    for (given, says) in [
        (doc! { "rowAccess": "OWNER" }, "'shared' or 'owner'"),
        (doc! { "rowAccess": true }, "'shared' or 'owner'"),
        (doc! { "rowAccess": "owner" }, "needs rowOwner"),
        (settings(doc! { "identity": identity }), "neither column nor through"),
        (settings(doc! { "column": "a", "through": {}, "identity": identity }), "not both"),
        (settings(doc! { "column": "a" }), "names no identity"),
        (settings(doc! { "column": "a", "identity": "_id" }), "a field of the token"),
        (settings(doc! { "column": "a", "identity": "authAMDB" }), "a field of the token"),
        (settings(doc! { "through": [], "identity": identity }), "names a table"),
        (
            settings(doc! { "through": { "table": "t", "ownerColumn": "u" }, "identity": identity }),
            "column of the link",
        ),
        (settings(doc! { "through": { "table": "t", "column": "c" }, "identity": identity }), "its owner"),
        (
            settings(doc! { "column": "a", "identity": identity, "everybody": { "field": "authAMDB.role" } }),
            "names the values",
        ),
        (
            settings(doc! { "column": "a", "identity": identity, "everybody": { "field": "role", "values": ["x"] } }),
            "a field of the token",
        ),
        (
            settings(
                doc! { "column": "a", "identity": identity, "everybody": { "field": "authAMDB.role", "values": [""] } },
            ),
            "names the values",
        ),
    ] {
        let problem = declared(&given).expect("something").expect_err("a problem");
        assert!(problem.contains(says), "{given} : {problem}");
    }
}

#[test]
fn some_persons_reach_every_row() {
    let owner = read(&doc! {
        "column": "a", "identity": "authAMDB._id",
        "everybody": [{ "field": "authAMDB.user_type", "values": ["ROOT"] }, { "field": "authAMDB.groups", "values": ["support", 7] }],
    });
    for (person, everybody) in [
        (doc! { "user_type": "ROOT" }, true),
        (doc! { "user_type": "ROOTS" }, false),
        (doc! { "user_type": Bson::Null, "groups": "a, support" }, true),
        (doc! { "groups": ["a", "support"] }, true),
        (doc! { "groups": 7 }, true),
        (doc! { "groups": "supporters" }, false),
        (doc! {}, false),
    ] {
        assert_eq!(owner.is_for_everybody(&doc! { "authAMDB": person.clone() }), everybody, "{person}");
    }
}

/// The scope of the person 7, whose tickets are 1 and 2.
fn scope_of(owner: &Document) -> Scope {
    let owner = read(owner);
    let keys = vec![Bson::Int32(1), Bson::Int32(2)];
    let find = if owner.way.is_empty() {
        doc! { &owner.column: 7 }
    } else {
        doc! { &owner.column: { "$in": keys.clone() } }
    };
    Scope { declared: Arc::new(Ok(owner)), me: Bson::Int32(7), keys, find }
}

fn own() -> Scope {
    scope_of(&doc! { "column": "user_id", "identity": "authAMDB._id" })
}

fn hanging() -> Scope {
    let through = doc! { "column": "ticket_id", "table": "tickets", "ownerColumn": "user_id" };
    scope_of(&doc! { "through": through, "authorColumn": "user_id", "identity": "authAMDB._id" })
}

fn status_of(outcome: &Outcome<()>) -> Option<i32> {
    match outcome {
        Err(Thrown::Errors(errors)) => errors[0].get_i32("code").ok(),
        _ => None,
    }
}

#[test]
fn the_owner_goes_beside_the_filter_of_the_caller_once() {
    let scope = own();
    for (asked, wanted) in [
        (doc! {}, doc! { "user_id": 7 }),
        (doc! { "find": {} }, doc! { "user_id": 7 }),
        (doc! { "find": Bson::Null }, doc! { "user_id": 7 }),
        (doc! { "find": { "user_id": 9 } }, doc! { "$and": [{ "user_id": 9 }, { "user_id": 7 }] }),
        (doc! { "find": { "$or": [{}] } }, doc! { "$and": [{ "$or": [{}] }, { "user_id": 7 }] }),
    ] {
        let mut holder = asked.clone();
        for _ in 0..2 {
            scope.narrow(&mut holder);
            assert_eq!(holder.get_document("find").ok(), Some(&wanted), "{asked}");
        }
    }
    // A hook which put a filter of its own in the place of the whole gets the owner beside it again.
    let mut holder = doc! { "find": { "$and": [{ "status": "open" }, { "user_id": 9 }] } };
    scope.narrow(&mut holder);
    assert_eq!(holder.get_document("find").and_then(|find| find.get_array("$and")).map(Vec::len).ok(), Some(2));
    assert!(holder.to_string().contains("\"user_id\": 7"), "{holder}");
    // The runner of JavaScript gives numbers back as its own.
    let mut holder = doc! { "find": { "$and": [{ "a": 1 }, { "user_id": 7.0 }] } };
    scope.narrow(&mut holder);
    assert_eq!(holder, doc! { "find": { "$and": [{ "a": 1 }, { "user_id": 7.0 }] } });
}

#[test]
fn a_row_is_written_for_the_person() {
    let scope = own();
    let mut rows = bson!([{ "user_id": 9, "a": 1 }, { "a": 2 }, 5]);
    scope.rows(&mut rows).expect("theirs");
    assert_eq!(rows, bson!([{ "user_id": 7, "a": 1 }, { "a": 2, "user_id": 7 }, 5]));
    let mut change = bson!({ "a": 1 });
    scope.change(&mut change, false).expect("a change");
    assert_eq!(change, bson!({ "a": 1 }), "a change which names nobody stays as it is");
    let mut change = bson!({ "a": 1, "user_id": 9 });
    scope.change(&mut change, false).expect("a change");
    assert_eq!(change, bson!({ "a": 1, "user_id": 7 }));
    for (changes, status) in [
        (bson!({ "$set": { "user_id": 9 } }), None),
        (bson!({ "$inc": { "user_id": 1 } }), Some(403)),
        (bson!({ "$unset": { "user_id": "" } }), Some(403)),
        (bson!({ "$rename": { "a": "user_id" } }), Some(403)),
        (bson!({ "$inc": { "a": 1 } }), None),
        (bson!([{ "$set": { "user_id": 9 } }]), Some(403)),
    ] {
        let mut changed = changes.clone();
        assert_eq!(status_of(&scope.change(&mut changed, false)), status, "{changes}");
        assert!(status.is_some() || !changed.to_string().contains("9"), "{changed}");
    }
}

/// The owner is a part of a nested row : written in the place the row has it, and never written over from above or below.
#[test]
fn the_owner_can_be_a_part_of_a_nested_row() {
    let scope = scope_of(&doc! { "column": "customer.id", "identity": "authAMDB._id" });
    for (row, new, wanted) in [
        (doc! { "a": 1 }, true, Some(doc! { "a": 1, "customer": { "id": 7 } })),
        (doc! { "customer": { "id": 9, "name": "x" } }, true, Some(doc! { "customer": { "id": 7, "name": "x" } })),
        (doc! { "customer": { "name": "x" } }, false, Some(doc! { "customer": { "name": "x", "id": 7 } })),
        (doc! { "customer.id": 9 }, false, Some(doc! { "customer.id": 7 })),
        (doc! { "customer.name": "x" }, false, Some(doc! { "customer.name": "x" })),
        (doc! { "customer": 5 }, false, None),
        (doc! { "customer.id.x": 5 }, false, None),
    ] {
        let mut written = row.clone();
        let outcome = scope.columns(&mut written, new);
        match wanted {
            Some(wanted) => assert_eq!(written, wanted, "{row}"),
            None => assert_eq!(status_of(&outcome), Some(403), "{row}"),
        }
    }
}

#[test]
fn a_row_hangs_on_a_row_of_the_person() {
    let scope = hanging();
    let mut row = bson!({ "ticket_id": "2", "user_id": 9 });
    scope.rows(&mut row).expect("a ticket of theirs");
    assert_eq!(row, bson!({ "ticket_id": 2, "user_id": 7 }), "the key as its table holds it, the person who writes");
    for row in [
        bson!({ "ticket_id": 3 }),
        bson!({}),
        bson!({ "ticket_id": Bson::Null }),
        bson!({ "ticket_id": { "title": "new" } }),
    ] {
        assert_eq!(status_of(&scope.rows(&mut row.clone())), Some(403), "{row}");
    }
    let mut change = bson!({ "words": "x" });
    scope.change(&mut change, false).expect("a change");
    assert_eq!(change, bson!({ "words": "x" }));
    assert_eq!(status_of(&scope.change(&mut bson!({ "words": "x" }), true)), Some(403), "an upsert names its ticket");
    assert_eq!(status_of(&scope.change(&mut bson!({ "$set": { "words": "x" } }), true)), Some(403));
    assert_eq!(status_of(&scope.change(&mut bson!({ "$set": { "words": "x", "ticket_id": 1 } }), true)), None);
}

#[test]
fn what_can_not_be_limited_is_refused() {
    let scope = own();
    let mut stages = bson!([{ "$match": { "a": 1 } }, { "$group": { "_id": "$a" } }]);
    scope.pipeline(&mut stages).expect("a pipeline");
    assert_eq!(
        stages,
        bson!([{ "$match": { "$and": [{ "a": 1 }, { "user_id": 7 }] } }, { "$group": { "_id": "$a" } }])
    );
    let again = stages.clone();
    scope.pipeline(&mut stages).expect("a pipeline");
    assert_eq!(stages, again);
    let mut stages = bson!([{ "$sort": { "a": 1 } }]);
    scope.pipeline(&mut stages).expect("a pipeline");
    assert_eq!(stages, bson!([{ "$match": { "user_id": 7 } }, { "$sort": { "a": 1 } }]));
    for stages in [
        bson!([{ "$lookup": { "from": "people", "as": "p" } }]),
        bson!([{ "$out": "copy" }]),
        bson!([{ "$geoNear": { "near": [0, 0] } }]),
        bson!([{ "$indexStats": {} }]),
        bson!([{ "$scoreFusion": { "input": {} } }]),
        bson!([{ "$listCatalog": {} }]),
        bson!([{ "$queryStats": {} }]),
    ] {
        assert_eq!(status_of(&scope.pipeline(&mut stages.clone())), Some(403), "{stages}");
    }
    // MongoDB searches a text in the first stage only : the condition of the person goes into that one.
    let mut stages = bson!([{ "$match": { "$text": { "$search": "tea" } } }, { "$limit": 5 }]);
    scope.pipeline(&mut stages).expect("a pipeline");
    assert_eq!(
        stages,
        bson!([{ "$match": { "$and": [{ "$text": { "$search": "tea" } }, { "user_id": 7 }] } }, { "$limit": 5 }])
    );
    let operation = |operation: Document| scope.list_operation(&operation);
    assert_eq!(status_of(&operation(doc! { "operation": "push", "path": "tags", "dataToPush": 1 })), None);
    assert_eq!(status_of(&operation(doc! { "operation": "push", "path": "user_id", "dataToPush": 1 })), Some(403));
    assert_eq!(status_of(&operation(doc! { "operation": "set", "dataToSet": { "user_id": 9 } })), Some(403));
    // A removal without a filter is refused by the API, and not made a removal of all the rows of the person.
    let mut body = doc! { "find": {} };
    scope.on_body("SCHEMA_POST_QUERY_DELETE", &mut body).expect("left as it is");
    assert_eq!(body, doc! { "find": {} });
}

#[test]
fn a_registration_keeps_what_the_settings_look_at_in_a_token() {
    let owner = read(&doc! {
        "column": "customer_id", "identity": "authAMDB._id",
        "everybody": [{ "field": "authAMDB.role", "values": ["SUPPORT"] }, { "field": "authAMDB.groups", "values": ["all"] }],
    });
    let id = bson::oid::ObjectId::new();
    let diya = doc! {
        "authAMUser": { "username": "app" },
        "authAMDB": { "_id": id, "email": "diya@example.com", "role": "CUSTOMER", "groups": ["a", "b"] },
    };
    let kept = owner.looked_at(&diya).expect("a person");
    assert_eq!(
        kept,
        doc! { "authAMDB": { "_id": id.to_hex(), "role": "CUSTOMER", "groups": ["a", "b"] } },
        "and nothing else of the token"
    );
    // It says whose rows the person reaches as the token does.
    for auth in [&diya, &kept] {
        assert_eq!(reach_of(&owner, auth), Reach::Of(id.to_hex()));
    }
    let support = doc! { "authAMDB": { "_id": 3, "role": "SUPPORT" } };
    assert_eq!(reach_of(&owner, &owner.looked_at(&support).expect("a person")), Reach::Every);
    // Settings which changed since : they ask for something which was not kept.
    let other = read(&doc! { "column": "customer_id", "identity": "authAMDB.email" });
    assert_eq!(reach_of(&other, &kept), Reach::None);
    let stricter = read(&doc! { "column": "customer_id", "identity": "authAMDB._id" });
    assert_eq!(reach_of(&stricter, &owner.looked_at(&support).expect("a person")), Reach::Of("3".to_owned()));

    // Nobody : as the APIs of the table answer.
    for auth in [doc! {}, doc! { "authAMUser": { "username": "app" } }, doc! { "authAMDB": { "_id": "" } }] {
        assert_eq!(reach_of(&owner, &auth), Reach::None, "{auth}");
        assert_eq!(status_of(&owner.looked_at(&auth).map(drop)), Some(401), "{auth}");
    }
    assert!(super::read(&Ok(owner)).is_ok());
    assert_eq!(status_of(&super::read(&Err("no column".to_owned())).map(|_| ())), Some(500));
}

#[test]
fn a_call_is_limited_to_the_rows_of_its_person() {
    let owner = read(&doc! {
        "column": "customer_id", "identity": "authAMDB._id", "everybody": { "field": "authAMDB.role", "values": ["SUPPORT"] },
    });
    let call = |declared: Option<Declared>, auth: Document, internals: Internals| {
        let mut am = Common::of_account(Arc::new(doc! {}));
        am.hooks.row_owner = declared.map(Arc::new);
        am.auth = auth;
        am.internals = internals;
        person_of(&am)
    };
    let diya = || doc! { "authAMDB": { "_id": 1 } };
    let own = || Some(Ok(owner.clone()));
    assert_eq!(call(own(), diya(), Internals::default()).as_deref(), Some("1"));
    assert_eq!(call(own(), doc! { "authAMDB": { "_id": 3, "role": "SUPPORT" } }, Internals::default()), None);
    let by_code = Internals { is_api_request_from_user: Some(false), ..Internals::default() };
    assert_eq!(call(own(), diya(), by_code), None);
    assert_eq!(call(None, diya(), Internals::default()), None);
    assert_eq!(call(Some(Err("no column".to_owned())), diya(), Internals::default()), None);
}
