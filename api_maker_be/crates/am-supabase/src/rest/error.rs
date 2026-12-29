//! The errors of `/rest/v1`, as PostgREST answers them : `{ code, details, hint, message }` and a status. supabase-js
//! reads `code` and `message` of this body, so the error handling of an app keeps working.

use serde_json::{Value, json};

/// The words beside the status of an answer (`402 no payment`), among its headers when they are not the usual ones. No name of a
/// header begins with `:`, so it can not be taken for one.
pub const REASON: &str = ":reason";

/// An error of `/rest/v1` : its status and its body.
#[derive(Debug, Clone, PartialEq)]
pub struct ApiError {
    /// The HTTP status.
    pub status: u16,
    /// `PGRST116`, or the SQLSTATE of an error of the database (`23505`).
    pub code: String,
    /// What went wrong.
    pub message: String,
    /// More of it : a text, or a list (the relationships of `PGRST201`). `null` when there is nothing more. Boxed, as
    /// the hint : an error stays small, for every `Result` which carries one.
    pub details: Box<Value>,
    /// What to do.
    pub hint: Box<Value>,
    /// The headers of the answer which are the error's own : those a function of the database gives its error
    /// (`RAISE SQLSTATE 'PGRST'`), PostgREST's challenge when it refuses a token or a right (`WWW-Authenticate`).
    pub headers: Vec<(String, String)>,
}

impl ApiError {
    /// An error of PostgREST itself.
    #[must_use]
    pub fn new(status: u16, code: &str, message: impl Into<String>) -> Self {
        Self {
            status,
            code: code.to_owned(),
            message: message.into(),
            details: Box::new(Value::Null),
            hint: Box::new(Value::Null),
            headers: Vec::new(),
        }
    }

    /// With details.
    #[must_use]
    pub fn details(mut self, details: impl Into<Value>) -> Self {
        self.details = Box::new(details.into());
        self
    }

    /// With a hint.
    #[must_use]
    pub fn hint(mut self, hint: impl Into<Value>) -> Self {
        self.hint = Box::new(hint.into());
        self
    }

    /// The body of the answer.
    #[must_use]
    pub fn body(&self) -> Value {
        json!({ "code": self.code, "details": self.details, "hint": self.hint, "message": self.message })
    }

    /// `PGRST100` : the query string can not be read. `what` names the part (`filter`, `select`, `order`), `text` is the
    /// part as it was written, `place` the line and the column in it.
    #[must_use]
    pub fn parse(what: &str, text: &str, place: (usize, usize), details: impl Into<String>) -> Self {
        let (line, column) = place;
        Self::new(400, "PGRST100", format!("\"failed to parse {what} ({text})\" (line {line}, column {column})"))
            .details(details.into())
    }

    /// `PGRST102` : the body is no JSON this request takes.
    #[must_use]
    pub fn invalid_body(message: impl Into<String>) -> Self {
        Self::new(400, "PGRST102", message)
    }

    /// `PGRST106` : a schema which is not exposed (`asked`, as the profile header names it), as PostgREST 16.7 says it.
    #[must_use]
    pub fn invalid_schema(schemas: &[String], asked: &str) -> Self {
        Self::new(406, "PGRST106", format!("Invalid schema: {asked}"))
            .hint(format!("Only the following schemas are exposed: {}", schemas.join(", ")))
    }

    /// `PGRST103` : a range which can not be (`416`).
    #[must_use]
    pub fn invalid_range(why: &str) -> Self {
        Self::new(416, "PGRST103", "Requested range not satisfiable").details(why)
    }

    /// `PGRST103` : a range past the rows, which a count found (`416`). PostgREST answers it with the headers of rows.
    #[must_use]
    pub fn range_not_satisfiable(offset: u64, total: i64) -> Self {
        Self::new(416, "PGRST103", "Requested range not satisfiable")
            .details(format!("An offset of {offset} was requested, but there are only {total} rows."))
    }

    /// `PGRST116` : one object was asked for, and the result has another number of rows.
    #[must_use]
    pub fn singular(rows: i64) -> Self {
        Self::new(406, "PGRST116", "Cannot coerce the result to a single JSON object")
            .details(format!("The result contains {rows} rows"))
    }

    /// `PGRST204` : a column of the body which the table does not have.
    #[must_use]
    pub fn unknown_column(column: &str, table: &str) -> Self {
        Self::new(400, "PGRST204", format!("Could not find the '{column}' column of '{table}' in the schema cache"))
    }

    /// `PGRST205` : a table which is not in the schema cache.
    #[must_use]
    pub fn unknown_table(schema: &str, table: &str) -> Self {
        Self::new(404, "PGRST205", format!("Could not find the table '{schema}.{table}' in the schema cache"))
    }

    /// `PGRST200` : no relationship joins two tables (by the `hint` of the request, when it gives one).
    #[must_use]
    pub fn no_relationship(parent: &str, child: &str, schema: &str, hint: Option<&str>) -> Self {
        let by_hint = hint.map(|hint| format!(" using the hint '{hint}'")).unwrap_or_default();
        Self::new(
            400,
            "PGRST200",
            format!("Could not find a relationship between '{parent}' and '{child}' in the schema cache"),
        )
        .details(format!(
            "Searched for a foreign key relationship between '{parent}' and '{child}'{by_hint} in the schema '{schema}', but no matches were found."
        ))
    }

    /// `PGRST108` : a filter, an order or a range names an embedded table the `select` does not have.
    #[must_use]
    pub fn not_embedded(name: &str) -> Self {
        Self::new(400, "PGRST108", format!("'{name}' is not an embedded resource in this request"))
            .hint(format!("Verify that '{name}' is included in the 'select' query parameter."))
    }

    /// `PGRST108` where a table is named by its name although it has an alias, and older names are not taken
    /// (`url_use_legacy_target_names = false`).
    #[must_use]
    pub fn named_behind_an_alias(name: &str, alias: &str) -> Self {
        Self::new(400, "PGRST108", format!("'{name}' is not an embedded resource in this request"))
            .details("Target names are not allowed in filters if they have an alias")
            .hint(format!("Change '{name}' to '{alias}' in filters, orders or limits."))
    }

    /// The body of the answer which says the least (`client_error_verbosity = minimal`).
    #[must_use]
    pub fn short_body(&self) -> Value {
        json!({ "code": self.code, "message": self.message })
    }

    /// `PGRST118` : an order by a column of an embedded table which may have several rows.
    #[must_use]
    pub fn order_not_to_one(origin: &str, name: &str) -> Self {
        Self::new(400, "PGRST118", format!("A related order on '{name}' is not possible"))
            .details(format!("'{origin}' and '{name}' do not form a many-to-one or one-to-one relationship"))
    }

    /// `PGRST123` : an aggregate function where they are not allowed (`pgrst.db_aggregates_enabled`).
    #[must_use]
    pub fn aggregates_not_allowed() -> Self {
        Self::new(400, "PGRST123", "Use of aggregate functions is not allowed")
    }

    /// A `DELETE` or an `UPDATE` of every row (`21000`) : Supabase's `safeupdate` refuses it.
    #[must_use]
    pub fn needs_a_filter(statement: &str) -> Self {
        Self::new(400, "21000", format!("{statement} requires a WHERE clause"))
    }

    /// `PGRST105` : a `PUT` whose filters are not its primary key.
    #[must_use]
    pub fn put_filters() -> Self {
        Self::new(405, "PGRST105", "Filters must include all and only primary key columns with 'eq' operators")
    }

    /// `PGRST114` : a `PUT` with a range.
    #[must_use]
    pub fn put_range() -> Self {
        Self::new(400, "PGRST114", "limit/offset querystring parameters are not allowed for PUT")
    }

    /// `PGRST115` : a `PUT` whose body has another primary key than its URL.
    #[must_use]
    pub fn put_other_key() -> Self {
        Self::new(400, "PGRST115", "Payload values do not match URL in primary key column(s)")
    }

    /// `PGRST122` : `handling=strict` with preferences which are not known.
    #[must_use]
    pub fn unknown_preferences(listed: &[String]) -> Self {
        Self::new(400, "PGRST122", "Invalid preferences given with handling=strict")
            .details(format!("Invalid preferences: {}", listed.join(", ")))
    }

    /// `PGRST129` : a time zone the database may not be given ([`super::schema::SchemaCache::takes_zone`]).
    #[must_use]
    pub fn long_time_zone(zone: &str) -> Self {
        Self::new(400, "PGRST129", format!("Invalid timezone value given in 'Prefer: timezone={zone}'"))
            .details("'Prefer: timezone' header value is not allowed to exceed 24 characters")
    }

    /// `PGRST301` : a JWT which can not be used.
    #[must_use]
    pub fn jwt(message: impl Into<String>) -> Self {
        Self::new(401, "PGRST301", message).token_refused()
    }

    /// `PGRST303` : a JWT whose claims can not be used (it expired).
    #[must_use]
    pub fn jwt_claims(message: impl Into<String>) -> Self {
        Self::new(401, "PGRST303", message).token_refused()
    }

    /// With the challenge PostgREST answers a token it refuses with : `WWW-Authenticate: Bearer error="invalid_token",
    /// error_description="<message>"`. The message is in quotes, a quote or a backslash in it escaped, as Haskell's
    /// `show` writes a text. The details are not in it.
    fn token_refused(mut self) -> Self {
        let mut described = String::with_capacity(self.message.len() + 2);
        described.push('"');
        for character in self.message.chars() {
            if matches!(character, '"' | '\\') {
                described.push('\\');
            }
            described.push(character);
        }
        described.push('"');
        self.headers.push((
            "www-authenticate".to_owned(),
            format!("Bearer error=\"invalid_token\", error_description={described}"),
        ));
        self
    }

    /// `PGRST127` : a feature which is not done.
    #[must_use]
    pub fn not_implemented(what: impl Into<String>) -> Self {
        Self::new(400, "PGRST127", "Feature not implemented").details(what.into())
    }
}

/// An error PostgreSQL answered a statement with, by its fields.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DatabaseError {
    /// The SQLSTATE : `23505`.
    pub code: String,
    /// `M`.
    pub message: String,
    /// `D`.
    pub detail: Option<String>,
    /// `H`.
    pub hint: Option<String>,
}

impl DatabaseError {
    /// The error of `/rest/v1` for it, as PostgREST answers it. `authenticated` : the caller is not the anonymous role
    /// (a refused right is then 403, else 401).
    #[must_use]
    pub fn to_api(&self, authenticated: bool) -> ApiError {
        if self.code == "PGRST" {
            return self.raised().unwrap_or_else(|refused| refused);
        }
        // `RAISE … USING ERRCODE = 'PT404'` names the status itself.
        if let Some(status) = self.code.strip_prefix("PT").and_then(|status| status.parse::<u16>().ok())
            && (100..600).contains(&status)
        {
            // (Its message stands beside the status too, in the place of the usual words.)
            let mut headers = challenge_of(status);
            headers.push((REASON.to_owned(), self.message.clone()));
            return ApiError {
                status,
                code: self.code.clone(),
                message: self.message.clone(),
                details: Box::new(self.detail.clone().map_or(Value::Null, Value::String)),
                hint: Box::new(self.hint.clone().map_or(Value::Null, Value::String)),
                headers,
            };
        }
        let status = status_of(&self.code, &self.message, authenticated);
        ApiError {
            status,
            code: self.code.clone(),
            message: self.message.clone(),
            details: Box::new(self.detail.clone().map_or(Value::Null, Value::String)),
            hint: Box::new(self.hint.clone().map_or(Value::Null, Value::String)),
            headers: challenge_of(status),
        }
    }

    /// `RAISE SQLSTATE 'PGRST'` : the whole error is the function's. Its message is the body as JSON (`code`, `message`,
    /// and maybe `details`, `hint`), its detail the status and the headers (`status`, `headers`). What is none of that
    /// is said as PostgREST says it (`PGRST121`).
    fn raised(&self) -> Result<ApiError, ApiError> {
        const MESSAGE: &str = "MESSAGE must be a JSON object with obligatory keys: 'code', 'message' and optional keys: 'details', 'hint'.";
        const DETAIL: &str =
            "DETAIL must be a JSON object with obligatory keys: 'status', 'headers' and optional key: 'status_text'.";
        let refused = |details: String, hint: &str| {
            ApiError::new(500, "PGRST121", "Could not parse JSON in the \"RAISE SQLSTATE 'PGRST'\" error")
                .details(details)
                .hint(hint)
        };
        let bad_message = || refused(format!("Invalid JSON value for MESSAGE: '{}'", self.message), MESSAGE);
        let body: Value = serde_json::from_str(&self.message).map_err(|_| bad_message())?;
        let text = |name: &str| body.get(name).and_then(Value::as_str);
        let (Some(code), Some(message)) = (text("code"), text("message")) else { return Err(bad_message()) };
        let Some(detail) = &self.detail else {
            return Err(refused("DETAIL is missing in the RAISE statement".to_owned(), DETAIL));
        };
        let bad_detail = || refused(format!("Invalid JSON value for DETAIL: '{detail}'"), DETAIL);
        let answer: Value = serde_json::from_str(detail).map_err(|_| bad_detail())?;
        let status = answer.get("status").and_then(Value::as_u64).and_then(|status| u16::try_from(status).ok());
        let (Some(status), Some(Value::Object(headers))) =
            (status.filter(|status| (100..600).contains(status)), answer.get("headers"))
        else {
            return Err(bad_detail());
        };
        let words = match answer.get("status_text") {
            None | Some(Value::Null) => None,
            Some(Value::String(words)) => Some((REASON.to_owned(), words.clone())),
            Some(_) => return Err(bad_detail()),
        };
        let mut error = ApiError::new(status, code, message);
        error.details = Box::new(body.get("details").cloned().unwrap_or(Value::Null));
        error.hint = Box::new(body.get("hint").cloned().unwrap_or(Value::Null));
        error.headers = headers
            .iter()
            .filter_map(|(name, value)| value.as_str().map(|value| (name.to_ascii_lowercase(), value.to_owned())))
            .chain(words)
            .collect();
        Ok(error)
    }
}

/// PostgREST's challenge on an error of the database it answers with 401 (a right the anonymous role lacks,
/// `RAISE … USING ERRCODE = 'PT401'`) : `WWW-Authenticate: Bearer`. A function's `RAISE SQLSTATE 'PGRST'` with 401 has
/// none.
fn challenge_of(status: u16) -> Vec<(String, String)> {
    if status == 401 { vec![("www-authenticate".to_owned(), "Bearer".to_owned())] } else { Vec::new() }
}

/// The status PostgREST answers an error of the database with, by its SQLSTATE.
#[must_use]
pub fn status_of(code: &str, message: &str, authenticated: bool) -> u16 {
    let starts = |prefix: &str| code.starts_with(prefix);
    match code {
        "23503" | "23505" => 409,
        "25006" => 405,
        "21000" if message.ends_with("requires a WHERE clause") => 400,
        "21000" => 500,
        "53400" => 500,
        "57P01" => 503,
        "P0001" => 400,
        // A role of a token which is not there.
        "22023" if message.starts_with("role") && message.ends_with("does not exist") => 401,
        "42883" if message.starts_with("function xmlagg(") => 406,
        "42883" => 404,
        "42P01" => 404,
        "42P17" => 500,
        "42501" => {
            if authenticated {
                403
            } else {
                401
            }
        }
        _ if starts("08") => 503,
        _ if starts("09") => 500,
        _ if starts("0L") || starts("0P") => 403,
        _ if starts("25") => 500,
        _ if starts("28") => 403,
        _ if starts("2D") || starts("38") || starts("39") || starts("3B") || starts("40") => 500,
        _ if starts("53") => 503,
        _ if starts("54") || starts("55") || starts("57") || starts("58") => 500,
        _ if starts("F0") || starts("HV") || starts("P0") || starts("XX") => 500,
        _ => 400,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn database(code: &str, message: &str, detail: Option<&str>) -> DatabaseError {
        DatabaseError {
            code: code.to_owned(),
            message: message.to_owned(),
            detail: detail.map(str::to_owned),
            hint: None,
        }
    }

    /// The answers the suite recorded on Supabase (`tests/golden/rest`, `rls`, `rpc`).
    #[test]
    fn errors_of_the_database_get_the_status_postgrest_gives_them() {
        let unique = database(
            "23505",
            "duplicate key value violates unique constraint \"labels_name_key\"",
            Some("Key (name)=(bug) already exists."),
        )
        .to_api(true);
        assert_eq!(unique.status, 409);
        assert_eq!(
            unique.body(),
            json!({ "code": "23505", "details": "Key (name)=(bug) already exists.", "hint": null, "message": "duplicate key value violates unique constraint \"labels_name_key\"" })
        );
        assert_eq!(database("23503", "", None).to_api(true).status, 409);
        assert_eq!(database("23502", "", None).to_api(true).status, 400);
        assert_eq!(database("23514", "", None).to_api(true).status, 400);
        assert_eq!(database("428C9", "", None).to_api(true).status, 400);
        assert_eq!(database("22P02", "", None).to_api(true).status, 400);
        assert_eq!(database("42703", "", None).to_api(true).status, 400);
        assert_eq!(database("P0001", "", None).to_api(true).status, 400);
        // A refused right : 401 for the anonymous role, 403 for a signed-in user or the service role.
        assert_eq!(database("42501", "", None).to_api(false).status, 401);
        assert_eq!(database("42501", "", None).to_api(true).status, 403);
        // `RAISE … USING ERRCODE = 'PT402'`.
        let raised = database("PT402", "pay first", None).to_api(true);
        assert_eq!((raised.status, raised.headers), (402, vec![(REASON.to_owned(), "pay first".to_owned())]));
    }

    /// Recorded on PostgREST 16.7 (16 Dec 2026).
    #[test]
    fn a_function_may_raise_a_whole_error() {
        let raise = |message: &str, detail: Option<&str>| database("PGRST", message, detail).to_api(false);
        let full = raise(
            r#"{"code":"123","message":"Payment Required","details":"Quota exceeded","hint":"Upgrade your plan"}"#,
            Some(r#"{"status":402,"headers":{"X-Powered-By":"Nerd Rage"}}"#),
        );
        assert_eq!(full.status, 402);
        assert_eq!(full.headers, [("x-powered-by".to_owned(), "Nerd Rage".to_owned())]);
        let words = |detail: &str| raise(r#"{"code":"1","message":"m"}"#, Some(detail));
        let named = words(r#"{"status":402,"headers":{},"status_text":"Pay first"}"#);
        assert_eq!((named.status, named.headers), (402, vec![(REASON.to_owned(), "Pay first".to_owned())]));
        assert_eq!(words(r#"{"status":402,"headers":{},"status_text":4}"#).code, "PGRST121");
        assert_eq!(
            full.body(),
            json!({ "code": "123", "details": "Quota exceeded", "hint": "Upgrade your plan", "message": "Payment Required" })
        );
        let short = raise(r#"{"code":"9","message":"m"}"#, Some(r#"{"status":418,"headers":{}}"#));
        assert_eq!(
            (short.status, short.body()),
            (418, json!({ "code": "9", "details": null, "hint": null, "message": "m" }))
        );
        // What is missing or no JSON.
        for (message, detail, said) in [
            (r#"{"message":"m"}"#, Some("{}"), "Invalid JSON value for MESSAGE: '{\"message\":\"m\"}'"),
            ("nope", Some(r#"{"status":402,"headers":{}}"#), "Invalid JSON value for MESSAGE: 'nope'"),
            (r#"{"code":"9","message":"m"}"#, Some("nope"), "Invalid JSON value for DETAIL: 'nope'"),
            (
                r#"{"code":"9","message":"m"}"#,
                Some(r#"{"status":402}"#),
                "Invalid JSON value for DETAIL: '{\"status\":402}'",
            ),
            (r#"{"code":"9","message":"m"}"#, None, "DETAIL is missing in the RAISE statement"),
        ] {
            let refused = raise(message, detail);
            assert_eq!((refused.status, refused.code.as_str()), (500, "PGRST121"), "{message}");
            assert_eq!(*refused.details, json!(said));
        }
    }

    /// Recorded on PostgREST 16.7 (17 Dec 2026) : a refused token is challenged with why, a right the anonymous role
    /// lacks (and `PT401`) with a bare `Bearer`, a function's own error of 401 not at all.
    #[test]
    fn refusals_are_challenged_as_postgrest_challenges_them() {
        let challenge = |error: &ApiError| -> Vec<String> {
            error
                .headers
                .iter()
                .filter(|(name, _)| name == "www-authenticate")
                .map(|(_, value)| value.clone())
                .collect()
        };
        assert_eq!(
            challenge(&ApiError::jwt_claims("JWT expired")),
            [r#"Bearer error="invalid_token", error_description="JWT expired""#]
        );
        assert_eq!(
            challenge(
                &ApiError::jwt("Wrong or unsupported encoding algorithm")
                    .details("JWT is unsecured but expected 'alg' was not 'none'")
            ),
            [r#"Bearer error="invalid_token", error_description="Wrong or unsupported encoding algorithm""#],
            "the details are not said"
        );
        assert_eq!(
            challenge(&ApiError::jwt_claims("The JWT 'exp' claim must be a number")),
            [r#"Bearer error="invalid_token", error_description="The JWT 'exp' claim must be a number""#]
        );
        assert_eq!(
            challenge(&ApiError::jwt(r#"a "b" \c"#)),
            [r#"Bearer error="invalid_token", error_description="a \"b\" \\c""#]
        );
        let rls = "new row violates row-level security policy for table \"notes\"";
        assert_eq!(challenge(&database("42501", rls, None).to_api(false)), ["Bearer"]);
        assert!(database("42501", rls, None).to_api(true).headers.is_empty(), "a 403 is not challenged");
        assert_eq!(challenge(&database("PT401", "need login", None).to_api(true)), ["Bearer"]);
        assert!(challenge(&database("PT403", "go away", None).to_api(false)).is_empty());
        assert!(database("23505", "duplicate key value", None).to_api(false).headers.is_empty());
        let raised =
            database("PGRST", r#"{"code":"abc","message":"Who are you"}"#, Some(r#"{"status":401,"headers":{}}"#))
                .to_api(false);
        assert_eq!((raised.status, raised.headers.len()), (401, 0), "a function's own error has its own headers alone");
        assert!(ApiError::singular(5).headers.is_empty(), "the other errors of PostgREST have none");
    }

    #[test]
    fn errors_of_postgrest_say_what_postgrest_says() {
        assert_eq!(
            ApiError::singular(6).body(),
            json!({ "code": "PGRST116", "details": "The result contains 6 rows", "hint": null, "message": "Cannot coerce the result to a single JSON object" })
        );
        assert_eq!(ApiError::singular(6).status, 406);
        assert_eq!(
            ApiError::unknown_table("public", "nope").body()["message"],
            "Could not find the table 'public.nope' in the schema cache"
        );
        assert_eq!(
            ApiError::unknown_column("nope", "labels").body()["message"],
            "Could not find the 'nope' column of 'labels' in the schema cache"
        );
        assert_eq!(
            ApiError::parse("filter", "nope.1", (1, 1), "unexpected \"p\" expecting \"not\" or operator (eq, gt, ...)")
                .body(),
            json!({ "code": "PGRST100", "details": "unexpected \"p\" expecting \"not\" or operator (eq, gt, ...)", "hint": null, "message": "\"failed to parse filter (nope.1)\" (line 1, column 1)" })
        );
    }
}
