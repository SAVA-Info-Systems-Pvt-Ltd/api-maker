//! The appearance of the admin panel, for each person : `POST /api/sites/appearance/:apiPath/<name>`.
//!
//! Light, dark or as the system says, the palette of colours, flat colours or gradients, how round the corners are, the
//! font, its weight and the size of the text, the font of the code editors and its weight, and the colours of the logo
//! in each theme. The panel draws them all : the server keeps
//! what the person chose, so it follows the person to any browser.
//!
//! The choice is a field of the person of its own, `appearance`, next to `productTour` : git stores `settings`, and a
//! colour is no change of the account. It is written by [`crate::sites::users::write_user`], which runs none of the
//! steps of a save of a person. The save of a person drops the field ([`crate::sites::hooks`]), so a page which sends
//! back a person it read long ago leaves it as it is.
//!
//! The panel names its palettes, its fonts, its corners and the colours of its logo : the server keeps those names
//! (small letters, digits and dashes) and checks every other value. A name the panel does not know any more shows its
//! default there.

use std::sync::Arc;

use bson::{Bson, Document, doc};

use crate::app::App;
use crate::error::Thrown;
use crate::request::ApiRequest;

/// The field of a person which holds its appearance.
pub(crate) const FIELD: &str = "appearance";

/// The values of `mode` : the panel follows the light or dark setting of the system with `system`.
const MODES: [&str; 3] = ["dark", "light", "system"];

/// The longest name of a palette, a font, the corners or a logo.
const LONGEST_NAME: usize = 40;

/// The sizes of the text the server keeps, in pixels of the text of a page : the panel offers a few of them.
const TEXT_SIZES: std::ops::RangeInclusive<i64> = 10..=20;

/// The weights of a font the server keeps : the hundreds of CSS, from 100 (thin) to 900 (black).
const WEIGHTS: std::ops::RangeInclusive<i64> = 100..=900;

/// A route of the appearance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// `state` : the appearance of the person, `{}` when it has none.
    State,
    /// `save` : the keys the body names, each by its own `$set`.
    Save,
    /// `reset` : the appearance of the panel as it comes, for this person.
    Reset,
}

impl Route {
    /// The route of a request, with its `apiPath`.
    #[must_use]
    pub fn of_path(method: &str, path: &str) -> Option<(Self, String)> {
        if method != "POST" {
            return None;
        }
        let rest = path.strip_prefix("/api/sites/appearance/")?;
        let (api_path, name) = rest.split_once('/')?;
        if api_path.is_empty() || api_path.contains('/') {
            return None;
        }
        let route = match name {
            "state" => Self::State,
            "save" => Self::Save,
            "reset" => Self::Reset,
            _ => return None,
        };
        Some((route, api_path.to_owned()))
    }

    /// The name the requests of the route are counted under.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::State => "POST /api/sites/appearance/:apiPath/state",
            Self::Save => "POST /api/sites/appearance/:apiPath/save",
            Self::Reset => "POST /api/sites/appearance/:apiPath/reset",
        }
    }
}

/// Answers the appearance for a person : the person of the token, else (the token of the process) the account of the
/// path. The root user has no `apiPath` : its panel names `root`, and goes by its token.
///
/// # Errors
///
/// What a save refuses, in words, and what the database says.
pub async fn handle(
    app: &Arc<App>,
    request: &ApiRequest,
    route: Route,
    api_path: &str,
    person: Option<&Document>,
) -> Result<Bson, Thrown> {
    let user = crate::product_tour::person_of(app, person, api_path).await?;
    match route {
        Route::State => Ok(answer(&user)),
        Route::Save => {
            let body = request.body.as_document().cloned().unwrap_or_default();
            save(app, &user, &body).await
        }
        Route::Reset => reset(app, &user).await,
    }
}

/// The appearance kept on a person, `{}` when it has none.
fn appearance_of(user: &Document) -> Document {
    user.get_document(FIELD).cloned().unwrap_or_default()
}

fn answer(user: &Document) -> Bson {
    Bson::Document(doc! { FIELD: appearance_of(user) })
}

/// A name the panel gave a palette, a font, the corners or a logo. It goes into a document as a value only, and stays
/// short.
fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= LONGEST_NAME
        && name.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn name_of(key: &str, value: &Bson) -> Result<Bson, Thrown> {
    match value {
        Bson::String(name) if is_name(name) => Ok(value.clone()),
        _ => Err(Thrown::bad_request(format!(
            "'{key}' is a name of small letters, digits and dashes, of {LONGEST_NAME} characters at most."
        ))),
    }
}

fn mode_of(value: &Bson) -> Result<Bson, Thrown> {
    match value {
        Bson::String(mode) if MODES.contains(&mode.as_str()) => Ok(value.clone()),
        _ => Err(Thrown::bad_request("'mode' is dark, light or system.")),
    }
}

fn yes_or_no(key: &str, value: &Bson) -> Result<Bson, Thrown> {
    match value {
        Bson::Boolean(_) => Ok(value.clone()),
        _ => Err(Thrown::bad_request(format!("'{key}' is true or false."))),
    }
}

/// A colour as `#rrggbb`, kept in small letters.
fn colour_of(key: &str, value: &Bson) -> Result<Bson, Thrown> {
    let refused = || Thrown::bad_request(format!("'{key}' is a colour written #rrggbb."));
    let Bson::String(text) = value else { return Err(refused()) };
    let Some(digits) = text.strip_prefix('#') else { return Err(refused()) };
    if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(refused());
    }
    Ok(Bson::String(format!("#{}", digits.to_ascii_lowercase())))
}

/// The two colours of a palette of the person's own (`primary`, `accent`), or nothing.
fn custom_of(value: &Bson) -> Result<Bson, Thrown> {
    let Bson::Document(sent) = value else {
        return match value {
            Bson::Null => Ok(Bson::Null),
            _ => Err(Thrown::bad_request("'custom' is an object of two colours, or null.")),
        };
    };
    let mut kept = Document::new();
    for (key, colour) in sent {
        if !matches!(key.as_str(), "primary" | "accent") {
            return Err(Thrown::bad_request(format!("'custom' has no key '{key}'.")));
        }
        kept.insert(key, colour_of(&format!("custom.{key}"), colour)?);
    }
    if !kept.contains_key("primary") || !kept.contains_key("accent") {
        return Err(Thrown::bad_request("'custom' names both colours : primary and accent."));
    }
    Ok(Bson::Document(kept))
}

/// The size of the text, a whole number of pixels the server keeps ([`TEXT_SIZES`]).
fn text_size_of(value: &Bson) -> Result<Bson, Thrown> {
    match whole_of(value) {
        Some(size) if TEXT_SIZES.contains(&size) => {
            Ok(Bson::Int32(i32::try_from(size).map_err(|_| Thrown::bad_request("'textSize' is too large."))?))
        }
        _ => Err(Thrown::bad_request(format!(
            "'textSize' is a whole number from {} to {}.",
            TEXT_SIZES.start(),
            TEXT_SIZES.end()
        ))),
    }
}

/// A whole number a JSON number is : `15.0` is the whole number 15, `14.5` is none.
fn whole_of(value: &Bson) -> Option<i64> {
    match value {
        Bson::Int32(number) => Some(i64::from(*number)),
        Bson::Int64(number) => Some(*number),
        Bson::Double(number) if number.fract() == 0.0 && number.abs() < 1e6 => Some(*number as i64),
        _ => None,
    }
}

/// The weight of a font (`fontWeight` of the text, `editorWeight` of the code editors) : a hundred of [`WEIGHTS`].
fn weight_of(key: &str, value: &Bson) -> Result<Bson, Thrown> {
    match whole_of(value) {
        Some(weight) if WEIGHTS.contains(&weight) && weight % 100 == 0 => {
            Ok(Bson::Int32(i32::try_from(weight).map_err(|_| Thrown::bad_request(format!("'{key}' is too large.")))?))
        }
        _ => Err(Thrown::bad_request(format!(
            "'{key}' is a weight of a font : a hundred from {} to {}.",
            WEIGHTS.start(),
            WEIGHTS.end()
        ))),
    }
}

/// What a save writes, as a `$set` of paths of the person : each key on its own, so two tabs of the panel do not take
/// back what the other wrote. Refused in words before anything is written.
fn set_of(body: &Document) -> Result<Document, Thrown> {
    let mut set = Document::new();
    for (key, value) in body {
        let kept = match key.as_str() {
            "mode" => mode_of(value)?,
            "palette" | "font" | "editorFont" | "logoDark" | "logoLight" | "radius" => name_of(key, value)?,
            "fontWeight" | "editorWeight" => weight_of(key, value)?,
            "custom" => custom_of(value)?,
            "flat" => yes_or_no(key, value)?,
            "textSize" => text_size_of(value)?,
            _ => return Err(Thrown::bad_request(format!("The appearance has no key '{key}'."))),
        };
        set.insert(format!("{FIELD}.{key}"), kept);
    }
    Ok(set)
}

async fn save(app: &Arc<App>, user: &Document, body: &Document) -> Result<Bson, Thrown> {
    let mut set = set_of(body)?;
    if set.is_empty() {
        return Ok(answer(user));
    }
    // A path into a value which is no document can not be set : such a value is replaced by what the save names.
    if user.get(FIELD).is_some_and(|stored| !matches!(stored, Bson::Document(_) | Bson::Null)) {
        let whole: Document = set
            .iter()
            .map(|(path, value)| (path.trim_start_matches(&format!("{FIELD}.")).to_owned(), value.clone()))
            .collect();
        set = doc! { FIELD: whole };
    }
    crate::sites::users::write_user(app, user, set).await?;
    kept(app, user).await
}

async fn reset(app: &Arc<App>, user: &Document) -> Result<Bson, Thrown> {
    crate::sites::users::write_user(app, user, doc! { FIELD: Document::new() }).await?;
    kept(app, user).await
}

/// The appearance as the database keeps it now.
async fn kept(app: &Arc<App>, user: &Document) -> Result<Bson, Thrown> {
    let id = user.get("_id").cloned().unwrap_or(Bson::Null);
    let kept = crate::sites::users::user_by_id_from_database(app, &id, false).await?.unwrap_or_default();
    Ok(answer(&kept))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_route_is_found_by_its_name() {
        assert_eq!(
            Route::of_path("POST", "/api/sites/appearance/admin/state"),
            Some((Route::State, "admin".to_owned()))
        );
        assert_eq!(Route::of_path("POST", "/api/sites/appearance/root/save"), Some((Route::Save, "root".to_owned())));
        assert_eq!(Route::of_path("POST", "/api/sites/appearance/dev/reset"), Some((Route::Reset, "dev".to_owned())));
        assert_eq!(Route::of_path("GET", "/api/sites/appearance/admin/state"), None);
        assert_eq!(Route::of_path("POST", "/api/sites/appearance//state"), None);
        assert_eq!(Route::of_path("POST", "/api/sites/appearance/admin/nothing"), None);
        assert_eq!(Route::of_path("POST", "/api/sites/appearance/a/b/state"), None);
        assert_eq!(Route::of_path("POST", "/api/sites/appearances/admin/state"), None);
    }

    #[test]
    fn every_route_has_a_name_of_its_own() {
        let ids = [Route::State, Route::Save, Route::Reset].map(Route::id);
        for (at, id) in ids.iter().enumerate() {
            assert!(!ids[at + 1..].contains(id), "{id}");
        }
    }

    #[test]
    fn a_save_writes_each_key_on_its_own() {
        let set = set_of(&doc! {
            "mode": "system",
            "palette": "sunset",
            "custom": { "primary": "#7C3AED", "accent": "#db2777" },
            "flat": true,
            "font": "inter",
            "fontWeight": 300,
            "textSize": 15,
            "editorFont": "fira-code",
            "editorWeight": 500.0,
            "logoDark": "palette",
            "logoLight": "ink",
            "radius": "round",
        })
        .expect("a good save");
        assert_eq!(
            set,
            doc! {
                "appearance.mode": "system",
                "appearance.palette": "sunset",
                "appearance.custom": { "primary": "#7c3aed", "accent": "#db2777" },
                "appearance.flat": true,
                "appearance.font": "inter",
                "appearance.fontWeight": 300,
                "appearance.textSize": 15,
                "appearance.editorFont": "fira-code",
                "appearance.editorWeight": 500,
                "appearance.logoDark": "palette",
                "appearance.logoLight": "ink",
                "appearance.radius": "round",
            }
        );
    }

    #[test]
    fn a_number_of_json_is_a_size_when_it_is_whole() {
        assert_eq!(set_of(&doc! { "textSize": 16.0 }).expect("a save"), doc! { "appearance.textSize": 16 });
        assert_eq!(set_of(&doc! { "textSize": 12_i64 }).expect("a save"), doc! { "appearance.textSize": 12 });
        assert!(set_of(&doc! { "textSize": 14.5 }).is_err());
    }

    #[test]
    fn the_colours_of_its_own_can_be_cleared() {
        assert_eq!(set_of(&doc! { "custom": Bson::Null }).expect("a save"), doc! { "appearance.custom": Bson::Null });
    }

    #[test]
    fn a_save_refuses_what_it_does_not_know() {
        let refused = |body: Document| set_of(&body).is_err();
        assert!(refused(doc! { "password": "x" }));
        assert!(refused(doc! { "appearance.mode": "dark" }), "a path is no key");
        assert!(refused(doc! { "mode": "dim" }));
        assert!(refused(doc! { "mode": "DARK" }));
        assert!(refused(doc! { "mode": Bson::Null }));
        assert!(refused(doc! { "palette": "Sunset" }));
        assert!(refused(doc! { "palette": "a.b" }), "a dot would make another path of the $set");
        assert!(refused(doc! { "palette": "$set" }));
        assert!(refused(doc! { "palette": "" }));
        assert!(refused(doc! { "palette": "p".repeat(41) }));
        assert!(refused(doc! { "font": 3 }));
        assert!(refused(doc! { "editorFont": "Fira Code" }));
        assert!(refused(doc! { "editorFont": "a.b" }));
        assert!(refused(doc! { "fontWeight": 0 }));
        assert!(refused(doc! { "fontWeight": 1000 }));
        assert!(refused(doc! { "fontWeight": 450 }), "a weight is a hundred");
        assert!(refused(doc! { "fontWeight": 400.5 }));
        assert!(refused(doc! { "fontWeight": "400" }));
        assert!(refused(doc! { "editorWeight": "bold" }));
        assert!(refused(doc! { "editorWeight": 50 }));
        assert!(refused(doc! { "logoDark": "Gold" }));
        assert!(refused(doc! { "logoLight": "a.b" }));
        assert!(refused(doc! { "logo": "gold" }), "a logo is chosen for each theme");
        assert!(refused(doc! { "radius": "Round" }));
        assert!(refused(doc! { "radius": 2 }), "the corners are a name the panel gave them");
        assert!(refused(doc! { "radius": "a.b" }));
        assert!(refused(doc! { "corners": "round" }));
        assert!(refused(doc! { "flat": "yes" }));
        assert!(refused(doc! { "flat": 1 }));
        assert!(refused(doc! { "textSize": 9 }));
        assert!(refused(doc! { "textSize": 21 }));
        assert!(refused(doc! { "textSize": "14" }));
        assert!(refused(doc! { "textSize": f64::NAN }));
        assert!(refused(doc! { "custom": "#123456" }));
        assert!(refused(doc! { "custom": { "primary": "#123456" } }), "both colours");
        assert!(refused(doc! { "custom": { "primary": "#123456", "accent": "#12345" } }));
        assert!(refused(doc! { "custom": { "primary": "#123456", "accent": "123456" } }));
        assert!(refused(doc! { "custom": { "primary": "#123456", "accent": "#12345g" } }));
        assert!(refused(doc! { "custom": { "primary": "#123456", "accent": "#abc" } }));
        assert!(refused(doc! { "custom": { "primary": "#123456", "accent": "#abcdef", "text": "#000000" } }));
        assert!(refused(doc! { "custom": { "primary": "#123456", "accent": "#abcdef", "url": "x" } }));
    }

    #[test]
    fn a_name_is_small_letters_digits_and_dashes() {
        assert!(is_name("ocean"));
        assert!(is_name("system-ui"));
        assert!(is_name("inter2"));
        assert!(!is_name(""));
        assert!(!is_name("Inter"));
        assert!(!is_name("a b"));
        assert!(!is_name(&"a".repeat(LONGEST_NAME + 1)));
    }
}
