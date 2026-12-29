use bson::bson;

use super::*;

fn writes() -> ServerWrites {
    let said =
        declared(&doc! { "serverWrites": { "status": "OPEN", "active": true } }).expect("something").expect("right");
    said.of_a_table_with(Some("id".to_owned()))
}

/// What a request has in its body once the columns of the server are done.
fn sent(api: &str, body: Bson) -> Result<Bson, String> {
    let mut request = ApiRequest { body, ..ApiRequest::default() };
    match writes().on(&mut request, api, &Query::Sent) {
        Ok(()) => Ok(request.body),
        Err(crate::error::Thrown::Errors(errors)) => Err(errors[0].get_str("message").unwrap_or_default().to_owned()),
        Err(other) => panic!("{other:?}"),
    }
}

#[test]
fn the_settings_name_the_columns_and_their_values() {
    for nothing in [doc! {}, doc! { "serverWrites": Bson::Null }, doc! { "serverWrites": {} }] {
        assert!(declared(&nothing).is_none(), "{nothing}");
    }
    assert_eq!(writes().names().collect::<Vec<_>>(), ["status", "active"]);
    for (given, says) in [
        (bson!(["status"]), "an object of columns and values"),
        (bson!("status"), "an object of columns and values"),
        (bson!({ "": 1 }), "is no name of a column"),
        (bson!({ "$set": { "status": "OPEN" } }), "is no name of a column"),
    ] {
        let problem = declared(&doc! { "serverWrites": given.clone() }).expect("something").expect_err("a problem");
        assert!(problem.contains(says), "{given} : {problem}");
    }
}

/// A row somebody saves has the values of the server, whatever they send, and when they send nothing : a required column is
/// there by the time the row is checked.
#[test]
fn a_new_row_gets_the_values_of_the_server() {
    for api in ["SCHEMA_POST_BULK_INSERT", "GEN_POST_BULK_INSERT", "SCHEMA_MASTER_SAVE", "GEN_MASTER_SAVE"] {
        let open = doc! { "title": "a", "status": "OPEN", "active": true };
        for row in [
            doc! { "title": "a" },
            doc! { "title": "a", "status": "CLOSED" },
            doc! { "title": "a", "status": { "$ne": Bson::Null }, "active": "no" },
            doc! { "title": "a", "status.x": 1 },
        ] {
            assert_eq!(sent(api, Bson::Document(row.clone())), Ok(Bson::Document(open.clone())), "{api} {row}");
            assert_eq!(sent(api, bson!([row.clone(), row])), Ok(bson!([open.clone(), open.clone()])), "{api}");
        }
        assert_eq!(sent(api, Bson::Null), Ok(bson!({ "status": "OPEN", "active": true })), "{api}");
    }
    // The time of the save, and a part of a column.
    let said =
        declared(&doc! { "serverWrites": { "made.at": "NOW", "made.by": "web" } }).expect("something").expect("right");
    let mut request = ApiRequest { body: bson!({ "made": { "at": 5, "of": "x" } }), ..ApiRequest::default() };
    let before = DateTime::now();
    said.on(&mut request, "GEN_POST_BULK_INSERT", &Query::Sent).expect("done");
    let made = request.body.as_document().and_then(|row| row.get_document("made").ok()).expect("made").clone();
    assert!(made.get_datetime("at").is_ok_and(|at| *at >= before), "{made}");
    assert_eq!((made.get_str("by").ok(), made.get_str("of").ok()), (Some("web"), Some("x")));
}

/// A row which is there keeps them : a change of somebody leaves them alone, also in a master save, which changes the rows
/// that carry their key.
#[test]
fn a_change_leaves_the_columns_as_they_are() {
    for api in ["SCHEMA_PUT_UPDATE_BY_ID", "GEN_PUT_UPDATE_BY_ID"] {
        assert_eq!(sent(api, bson!({ "title": "b", "status": "CLOSED" })), Ok(bson!({ "title": "b" })));
        assert_eq!(
            sent(api, bson!({ "$set": { "title": "b", "status": "CLOSED" }, "$unset": { "active": "" } })),
            Ok(bson!({ "$set": { "title": "b" } }))
        );
        for (body, says) in [
            (bson!({ "status": "CLOSED" }), "nothing else was sent to change"),
            (bson!({ "$set": { "status": "CLOSED" } }), "nothing else was sent to change"),
            (bson!({ "$rename": { "title": "status" } }), "renamed to them"),
            (bson!([{ "$set": { "status": "CLOSED" } }]), "a pipeline can not leave them alone"),
        ] {
            let refused = sent(api, body.clone()).expect_err("refused");
            assert!(refused.contains("written by the server") && refused.contains(says), "{body} : {refused}");
        }
        // Nothing sent, nothing said : the API itself answers.
        assert_eq!(sent(api, bson!({})), Ok(bson!({})));
    }
    let many =
        |changes: Bson| sent("SCHEMA_UPDATE_MANY", bson!({ "find": { "status": "OPEN" }, "updateData": changes }));
    assert_eq!(
        many(bson!({ "title": "b", "status": "CLOSED" })),
        Ok(bson!({ "find": { "status": "OPEN" }, "updateData": { "title": "b" } })),
        "it can be asked for"
    );
    assert_eq!(
        sent("SCHEMA_MASTER_SAVE", bson!({ "id": 5, "status": "CLOSED", "title": "b" })),
        Ok(bson!({ "id": 5, "title": "b" }))
    );
    assert!(
        sent("GEN_PUT_REPLACE_BY_ID", bson!({ "title": "b" })).is_err_and(|said| said.contains("replaced as a whole"))
    );
    let pushes = |path: &str| {
        sent(
            "GEN_ARRAY_OPERATIONS",
            bson!({ "find": {}, "operations": [{ "operation": "push", "path": path, "dataToSet": 1 }] }),
        )
    };
    assert!(pushes("tags").is_ok() && pushes("status").is_err());
    // What reads and removes rows has nothing to do with it.
    for api in ["SCHEMA_POST_QUERY", "SCHEMA_GET_ALL", "SCHEMA_DEL_DELETE_BY_ID"] {
        assert_eq!(sent(api, bson!({ "find": { "status": "OPEN" } })), Ok(bson!({ "find": { "status": "OPEN" } })));
    }
}

/// A part of a column which is written over as a whole would be gone.
#[test]
fn a_part_of_a_column_is_not_written_over() {
    let said = declared(&doc! { "serverWrites": { "address.checked": false } }).expect("something").expect("right");
    let change = |body: Bson| {
        let mut request = ApiRequest { body, ..ApiRequest::default() };
        said.on(&mut request, "GEN_PUT_UPDATE_BY_ID", &Query::Sent).map(|()| request.body)
    };
    assert!(change(bson!({ "address": { "zip": 5 } })).is_err());
    assert_eq!(change(bson!({ "address.zip": 5, "address.checked": true })).ok(), Some(bson!({ "address.zip": 5 })));
}
