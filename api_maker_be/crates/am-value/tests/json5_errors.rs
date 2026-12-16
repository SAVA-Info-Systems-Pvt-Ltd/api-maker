//! What `json5::parse` says about texts it can not read, against what the `json5` package of the Node.js backend
//! says (`tests/data/json5_errors.json`, recorded with `json5` 2.2.3) : an error of a query string reads the same on
//! both backends.

#[test]
fn errors_are_worded_as_the_json5_package_words_them() {
    let vectors: Vec<(String, Option<String>)> =
        serde_json::from_str(include_str!("data/json5_errors.json")).expect("the vectors are JSON");
    let mut differ = Vec::new();
    for (text, wanted) in &vectors {
        let made = am_value::json5::parse(text).err().map(|error| error.to_string());
        if &made != wanted {
            differ.push(format!("{text:?}\n    wanted {wanted:?}\n    made   {made:?}"));
        }
    }
    assert!(differ.is_empty(), "{} of {} differ :\n{}", differ.len(), vectors.len(), differ.join("\n"));
}
