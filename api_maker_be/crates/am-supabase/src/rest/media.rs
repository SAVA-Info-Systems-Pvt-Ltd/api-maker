//! What an answer is asked to be (`Accept`), and what this server makes of it : JSON, one row, CSV, GeoJSON, the plan of a
//! statement, or a type of the project's own, which a function or an aggregate writes (PostgREST's custom media types : a domain
//! whose name is a media type).

use super::schema::SchemaCache;

/// What an answer is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Media {
    /// `application/json` : a list of rows.
    #[default]
    Json,
    /// `application/vnd.pgrst.array+json;nulls=stripped` : a list of rows, without the fields which are null.
    JsonWithoutNulls,
    /// `application/vnd.pgrst.object+json` : one row, an error when there is not exactly one.
    Object,
    /// `application/vnd.pgrst.object+json;nulls=stripped` : one row, without its fields which are null.
    ObjectWithoutNulls,
    /// `text/csv`.
    Csv,
    /// `application/geo+json` : the rows as features of PostGIS.
    GeoJson,
    /// A type a function or an aggregate of the project writes : its place in [`SchemaCache::handlers`].
    Custom(u16),
}

impl Media {
    /// Whether the answer is one row, an error when there is not exactly one.
    #[must_use]
    pub const fn is_object(self) -> bool {
        matches!(self, Self::Object | Self::ObjectWithoutNulls)
    }

    /// The name of its type, without its charset.
    #[must_use]
    pub fn name(self, cache: &SchemaCache) -> String {
        match self {
            Self::Json => "application/json".to_owned(),
            Self::JsonWithoutNulls => "application/vnd.pgrst.array+json;nulls=stripped".to_owned(),
            Self::Object => "application/vnd.pgrst.object+json".to_owned(),
            Self::ObjectWithoutNulls => "application/vnd.pgrst.object+json;nulls=stripped".to_owned(),
            Self::Csv => "text/csv".to_owned(),
            Self::GeoJson => "application/geo+json".to_owned(),
            Self::Custom(at) => cache.handler(at).map(|handler| handler.answers.clone()).unwrap_or_default(),
        }
    }

    /// The `Content-Type` of an answer.
    #[must_use]
    pub fn content_type(self, cache: &SchemaCache) -> String {
        let name = self.name(cache);
        // (A type PostgREST does not know itself is said as it is, bytes too.)
        if !matches!(self, Self::Custom(_)) || KNOWN.contains(&name.as_str()) {
            format!("{name}; charset=utf-8")
        } else {
            name
        }
    }
}

/// The types PostgREST knows by name, whose answers say `charset=utf-8`.
const KNOWN: [&str; 7] = [
    "application/json",
    "application/geo+json",
    "text/csv",
    "text/plain",
    "text/xml",
    "application/openapi+json",
    "application/x-www-form-urlencoded",
];

/// What a plan is asked to say (`Accept: application/vnd.pgrst.plan+json; options=analyze|verbose`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Explain {
    /// As JSON, else as a text.
    pub json: bool,
    /// Which of [`Explain::OPTIONS`], each a bit.
    options: u8,
}

impl Explain {
    /// The options of `EXPLAIN`, in the order PostgREST says them.
    const OPTIONS: [&'static str; 5] = ["analyze", "verbose", "settings", "buffers", "wal"];

    fn chosen(self) -> impl Iterator<Item = &'static str> {
        Self::OPTIONS.into_iter().enumerate().filter(move |(at, _)| self.options & (1 << at) != 0).map(|(_, name)| name)
    }

    /// What stands before the statement.
    #[must_use]
    pub fn sql(self) -> String {
        let format = if self.json { "FORMAT JSON" } else { "FORMAT TEXT" };
        let options: Vec<String> =
            std::iter::once(format.to_owned()).chain(self.chosen().map(str::to_ascii_uppercase)).collect();
        format!("EXPLAIN ({}) ", options.join(", "))
    }

    /// The `Content-Type` of the plan of an answer of a type.
    #[must_use]
    pub fn content_type(self, of: &str) -> String {
        format!("{}; charset=utf-8", self.name(of))
    }

    /// The name of its type.
    fn name(self, of: &str) -> String {
        let format = if self.json { "json" } else { "text" };
        let options: Vec<&str> = self.chosen().collect();
        let options = if options.is_empty() { String::new() } else { format!("; options={}", options.join("|")) };
        format!("application/vnd.pgrst.plan+{format}; for=\"{of}\"{options}")
    }
}

/// A type a request accepts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Accept {
    /// `*/*`, or nothing said.
    Any,
    /// One whose parameters say what it is : no function of the project writes it instead.
    Own(Media),
    /// Another one, by its name in small letters.
    Named(String),
    /// The plan of the statement whose answer is of a type.
    Plan(Box<Self>, Explain),
}

impl Accept {
    /// Its name, as PostgREST says the ones it can not make.
    #[must_use]
    pub fn name(&self, cache: &SchemaCache) -> String {
        match self {
            Self::Any => "*/*".to_owned(),
            Self::Own(media) => media.name(cache),
            Self::Named(name) => name.clone(),
            Self::Plan(of, explain) => explain.name(&of.name(cache)),
        }
    }
}

/// The types of an `Accept`, the one it wants most first : what has a higher quality (`q=`), then what says more of itself, then the
/// order they are written in.
#[must_use]
pub fn accepted(header: Option<&str>) -> Vec<Accept> {
    let Some(header) = header.map(str::trim).filter(|header| !header.is_empty()) else { return vec![Accept::Any] };
    let mut asked: Vec<(f64, i64, String)> = split_outside_quotes(header, ',')
        .into_iter()
        .map(|part| {
            let part: String = part.chars().filter(|letter| *letter != ' ').collect();
            let (kind, quality) = match part.split_once(";q=") {
                Some((kind, rest)) => {
                    (kind.to_owned(), rest.split(';').next().unwrap_or_default().parse().unwrap_or(1.0))
                }
                None => (part, 1.0),
            };
            let count = |letter: char| kind.matches(letter).count() as i64;
            (quality, count(';') - count('*'), kind)
        })
        .collect();
    asked.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.cmp(&a.1)));
    asked.iter().map(|(_, _, kind)| accept_of(kind)).collect()
}

fn split_outside_quotes(text: &str, by: char) -> Vec<&str> {
    let mut is_quoted = false;
    text.split(|letter: char| {
        is_quoted ^= letter == '"';
        letter == by && !is_quoted
    })
    .collect()
}

fn accept_of(kind: &str) -> Accept {
    let mut parts = split_outside_quotes(kind, ';').into_iter();
    let name = parts.next().unwrap_or_default().trim().to_ascii_lowercase();
    let parameters: Vec<(String, &str)> = parts
        .filter_map(|part| part.split_once('='))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().trim_matches('"')))
        .collect();
    let parameter = |name: &str| parameters.iter().find(|(found, _)| found == name).map(|(_, value)| *value);
    let stripped = parameter("nulls") == Some("stripped");
    match name.as_str() {
        // (`application/*` is nothing to PostgREST ; it is JSON here.)
        "*/*" => Accept::Any,
        "application/*" => Accept::Named("application/json".to_owned()),
        "application/vnd.pgrst.array+json" | "application/vnd.pgrst.array" if stripped => {
            Accept::Own(Media::JsonWithoutNulls)
        }
        "application/vnd.pgrst.array+json" | "application/vnd.pgrst.array" => {
            Accept::Named("application/json".to_owned())
        }
        "application/vnd.pgrst.object+json" | "application/vnd.pgrst.object" => {
            Accept::Own(if stripped { Media::ObjectWithoutNulls } else { Media::Object })
        }
        "application/vnd.pgrst.plan" | "application/vnd.pgrst.plan+text" | "application/vnd.pgrst.plan+json" => {
            let asked: Vec<&str> = parameter("options").unwrap_or_default().split('|').collect();
            let chosen = Explain::OPTIONS.iter().enumerate().filter(|(_, name)| asked.contains(name));
            let options = chosen.fold(0, |options, (at, _)| options | 1 << at);
            let of = accept_of(parameter("for").unwrap_or("application/json"));
            Accept::Plan(Box::new(of), Explain { json: name.ends_with("+json"), options })
        }
        _ => Accept::Named(name),
    }
}

/// The type of an answer this server makes by itself.
fn kind_of(name: &str) -> Option<Media> {
    match name {
        "application/json" => Some(Media::Json),
        "text/csv" => Some(Media::Csv),
        "application/geo+json" => Some(Media::GeoJson),
        _ => None,
    }
}

/// A function of the project which writes rows, or a value, as a media type : an aggregate over the rows of a table (or of any), or
/// a function which gives a domain named like one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Handler {
    /// What writes it : the aggregate, or the domain the value becomes.
    pub function: (String, String),
    /// The table or the function whose answers it writes. None : the rows of any.
    pub of: Option<(String, String)>,
    /// The type a request asks for (`*/*` for any), in small letters.
    pub media: String,
    /// The type the answer says.
    pub answers: String,
    /// It writes bytes, not a text.
    pub bytes: bool,
}

impl SchemaCache {
    /// A handler by its place.
    #[must_use]
    pub fn handler(&self, at: u16) -> Option<&Handler> {
        self.handlers.get(usize::from(at))
    }

    /// What the answer of a table or a function is, of the types a request accepts : the first one which can be made, as PostgREST
    /// negotiates it. `of` : the table, the table whose rows a function gives, or the function. `whole` : its rows are asked whole
    /// (`select=*`), which a handler of its own needs. `plans` : plans may be asked for. None : none of them can be made.
    #[must_use]
    pub fn negotiate(
        &self,
        accepts: &[Accept],
        of: (&str, &str),
        whole: bool,
        plans: bool,
    ) -> Option<(Media, Option<Explain>)> {
        let handler = |own: bool, name: &str| {
            let is_of = |handler: &Handler| match &handler.of {
                Some((schema, table)) => own && (schema.as_str(), table.as_str()) == of,
                None => !own,
            };
            let at = self.handlers.iter().rposition(|handler| handler.media == name && is_of(handler))?;
            u16::try_from(at).ok().map(Media::Custom)
        };
        let find = |name: &str| {
            let own = || handler(true, "*/*").or_else(|| handler(true, name));
            let built_in = || if name == "*/*" { Some(Media::Json) } else { kind_of(name) };
            whole.then(own).flatten().or_else(|| handler(false, name)).or_else(built_in)
        };
        let media_of = |accept: &Accept| match accept {
            Accept::Any => find("*/*"),
            Accept::Own(media) => Some(*media),
            Accept::Named(name) => find(name),
            Accept::Plan(..) => None,
        };
        accepts.iter().find_map(|accept| match accept {
            Accept::Plan(of, explain) => media_of(of).filter(|_| plans).map(|media| (media, Some(*explain))),
            accept => media_of(accept).map(|media| (media, None)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cache(handlers: Vec<Handler>) -> SchemaCache {
        SchemaCache { handlers, ..SchemaCache::default() }
    }

    fn chosen(cache: &SchemaCache, accept: &str, whole: bool) -> Option<String> {
        let (media, plan) = cache.negotiate(&accepted(Some(accept)), ("public", "shops"), whole, true)?;
        Some(plan.map_or_else(|| media.content_type(cache), |plan| plan.content_type(&media.name(cache))))
    }

    #[test]
    fn the_first_type_which_can_be_made_is_the_answer() {
        let cache = cache(Vec::new());
        let chosen = |accept: &str| chosen(&cache, accept, true);
        let json = Some("application/json; charset=utf-8".to_owned());
        for accept in ["", "*/*", "application/json", "APPLICATION/JSON", "application/*", "image/png, */*;q=0.1"] {
            assert_eq!(chosen(accept), json, "{accept}");
        }
        assert_eq!(chosen("text/csv;q=0.5, application/json"), json);
        assert_eq!(chosen("*/*, text/csv").as_deref(), Some("text/csv; charset=utf-8"));
        let stripped = "application/vnd.pgrst.object+json;nulls=stripped; charset=utf-8";
        assert_eq!(chosen("application/vnd.pgrst.object; nulls=\"stripped\"").as_deref(), Some(stripped));
        assert_eq!(chosen("image/png"), None);
    }

    #[test]
    fn a_plan_says_what_it_is_the_plan_of() {
        let cache = cache(Vec::new());
        let accept = "application/vnd.pgrst.plan+json; for=\"text/csv\"; options=wal|verbose|;";
        let said = "application/vnd.pgrst.plan+json; for=\"text/csv\"; options=verbose|wal; charset=utf-8";
        assert_eq!(chosen(&cache, accept, true).as_deref(), Some(said));
        let Accept::Plan(_, explain) = &accepted(Some(accept))[0] else { panic!("a plan") };
        assert_eq!(explain.sql(), "EXPLAIN (FORMAT JSON, VERBOSE, WAL) ");
        assert_eq!(
            cache.negotiate(&accepted(Some(accept)), ("public", "shops"), true, false),
            None,
            "where they are off"
        );
    }

    #[test]
    fn a_function_of_the_project_writes_a_type_of_its_own() {
        let handler = |function: &str, of: Option<&str>, media: &str, answers: &str| Handler {
            function: ("public".to_owned(), function.to_owned()),
            of: of.map(|of| ("public".to_owned(), of.to_owned())),
            media: media.to_owned(),
            answers: answers.to_owned(),
            bytes: false,
        };
        let cache = cache(vec![
            handler("twkb_agg", Some("shops"), "application/vnd.twkb", "application/vnd.twkb"),
            handler("any_xml", None, "text/xml", "text/xml"),
            handler("other", Some("lines"), "text/plain", "text/plain"),
        ]);
        assert_eq!(chosen(&cache, "application/vnd.twkb", true).as_deref(), Some("application/vnd.twkb"));
        assert_eq!(chosen(&cache, "application/vnd.twkb", false), None, "its rows are not asked whole");
        assert_eq!(chosen(&cache, "text/xml", false).as_deref(), Some("text/xml; charset=utf-8"));
        assert_eq!(chosen(&cache, "text/plain", true), None, "it writes the rows of another table");
    }
}
