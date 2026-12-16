//! Who a page of the admin panel works for : the root user, or an admin. A developer is refused by the pages which
//! use it.

use bson::{Bson, Document, doc};

use crate::app::App;
use crate::error::Thrown;

/// The id the root user is known by.
pub const ROOT: &str = "root";

/// Who settings and calls belong to : the root user, or an admin.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Owner {
    /// [`ROOT`], or the id of the account of the admin.
    pub id: String,
    /// Whether it is the root user.
    pub root: bool,
    /// Its email, for the log.
    pub email: String,
    /// Its name.
    pub name: String,
}

impl Owner {
    /// The root user.
    #[must_use]
    pub fn root(email: &str, name: &str) -> Self {
        Self { id: ROOT.to_owned(), root: true, email: email.to_owned(), name: name.to_owned() }
    }

    /// An admin : the id of its account.
    #[must_use]
    pub fn admin(id: &str, email: &str, name: &str) -> Self {
        Self { id: id.to_owned(), root: false, email: email.to_owned(), name: name.to_owned() }
    }

    /// The account the owner works in : every account for the root user (`None`), else its own.
    #[must_use]
    pub fn account(&self) -> Option<String> {
        if self.root { None } else { Some(self.id.clone()) }
    }
}

/// Who a person of the panel is : the root user or an admin, as the database has it now. A developer is refused with
/// `refused`. Without a person (a call of the server itself) : the root user.
///
/// # Errors
///
/// `401` for a person who is not there any more, `403` with `refused` for a developer.
pub async fn owner_with(app: &App, person: Option<&Document>, refused: &str) -> Result<Owner, Thrown> {
    let Some(person) = person else { return Ok(Owner::root("", "API Maker")) };
    let Some(id) = crate::sites::id_of(person.get("_id")) else {
        return Err(Thrown::unauthorized("Invalid JWT token provided."));
    };
    let kept = app
        .find_one(crate::app::collection::USERS, doc! { "_id": id })
        .await?
        .ok_or_else(|| Thrown::unauthorized("Invalid JWT token provided."))?;
    let field = |name: &str| kept.get_str(name).unwrap_or_default().to_owned();
    match kept.get_str("userType").unwrap_or_default() {
        "ROOT" => Ok(Owner::root(&field("email"), &field("name"))),
        "ADMIN" => Ok(Owner::admin(&id.to_hex(), &field("email"), &field("name"))),
        _ => Err(Thrown::forbidden(refused)),
    }
}

/// An answer of a page, from JSON.
pub(crate) fn answer(value: serde_json::Value) -> Bson {
    am_value::json5::from_json(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_root_user_works_in_every_account_and_an_admin_in_its_own() {
        let root = Owner::root("root@example.com", "Root");
        assert!(root.root);
        assert_eq!((root.id.as_str(), root.account()), (ROOT, None));
        let admin = Owner::admin("608ea15e890e0c4d20101a4d", "a@example.com", "Admin");
        assert!(!admin.root);
        assert_eq!(admin.account().as_deref(), Some("608ea15e890e0c4d20101a4d"));
        assert_eq!(answer(serde_json::json!({ "a": 1 })), Bson::Document(doc! { "a": 1 }));
    }
}
