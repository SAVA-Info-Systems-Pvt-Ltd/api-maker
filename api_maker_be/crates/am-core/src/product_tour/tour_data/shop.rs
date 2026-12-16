//! The shop of the tour data : six tables and their rows, the same on every kind of database. What differs between the
//! kinds (names, types, keys, the code of the schemas) is [`super::kinds`]'s.
//!
//! Each table is there for steps of the tour : a tree of categories for a deep read on one table, customers with an
//! encrypted phone, products with a unique code, a status of fixed values and JSON details, orders with a number the
//! server counts and lines saved with them, reviews with stars the database checks. The rows are enough to filter, sort
//! and page through, and few enough to read : the same rows on every computer, their dates in the last 120 days.
//!
//! A row names a row of another table by its number in that table (from 1) : the key it gets once it is saved takes the
//! place of the number then.

use bson::{Bson, Document, doc};

/// What a column holds, whatever the database.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Holds {
    /// The key of the row : numbered by the database (SQL), an ObjectId the server makes (MongoDB).
    Key,
    /// The key of a row of another table of the shop.
    Link(&'static str),
    /// A text, this long at most.
    Text(u16),
    /// A whole number.
    Whole,
    /// True or false.
    Flag,
    /// A day and a time.
    Moment,
    /// A JSON document : embedded in the row on MongoDB, with these fields.
    Json(&'static [(&'static str, Nested)]),
}

/// A field of a document embedded in a row of MongoDB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Nested {
    /// A text.
    Text,
    /// A whole number.
    Whole,
    /// A list of texts.
    Texts,
}

/// A column of a table.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Column {
    /// Its name : the same on every kind of database.
    pub(crate) name: &'static str,
    pub(crate) holds: Holds,
    /// A row has a value for it : `NOT NULL`, and `required` in the schema.
    pub(crate) required: bool,
    /// No two rows have the same value.
    pub(crate) unique: bool,
    /// The validations of the schema besides `required` and `unique`, as TypeScript writes them.
    pub(crate) validations: &'static str,
    /// The conversions of the schema, as TypeScript writes them. A default which is a flag is written by the kind of
    /// database ([`Column::defaults_to`]).
    pub(crate) conversions: &'static str,
    /// The value it gets when a row has none.
    pub(crate) defaults_to: Option<Default>,
    /// The server counts its values from this number (`isAutoIncrementByAM`).
    pub(crate) counts_from: Option<u32>,
    /// What it is, in a line of the schema.
    pub(crate) about: &'static str,
}

/// The value a column gets when a row has none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Default {
    /// A text.
    Text(&'static str),
    /// A whole number.
    Whole(i32),
    /// A flag : a number on a database without true and false.
    Flag(bool),
}

/// A column with nothing said of it but its name and what it holds.
const PLAIN: Column = Column {
    name: "",
    holds: Holds::Whole,
    required: false,
    unique: false,
    validations: "",
    conversions: "",
    defaults_to: None,
    counts_from: None,
    about: "",
};

/// The key of a table.
const KEY: Column = Column { name: "id", holds: Holds::Key, about: "The key of the row.", ..PLAIN };

/// Rows of another table which point at a row of this one : a virtual field of the schema.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Many {
    /// The name of the field.
    pub(crate) name: &'static str,
    /// The table the rows are in, and the column of theirs which holds the key of this row.
    pub(crate) table: &'static str,
    pub(crate) column: &'static str,
    pub(crate) about: &'static str,
}

/// A table of the shop.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Table {
    /// Its name, without the schema of a database which keeps tables in schemas.
    pub(crate) name: &'static str,
    /// What it holds, in a line : for the card of the panel and the schema.
    pub(crate) about: &'static str,
    pub(crate) columns: &'static [Column],
    pub(crate) many: &'static [Many],
    /// The column which tells its rows apart besides the key : a saved row is found again by it.
    pub(crate) natural: Option<&'static str>,
    /// A column whose values stay between two numbers, which the database checks too.
    pub(crate) range: Option<(&'static str, i32, i32)>,
    /// The indexes of columns which are no key : the ones of the columns other tables point with.
    pub(crate) indexed: &'static [&'static str],
}

impl Table {
    /// The tables of the shop this one points at, without itself.
    pub(crate) fn points_at(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.columns.iter().filter_map(|column| match column.holds {
            Holds::Link(table) if table != self.name => Some(table),
            _ => None,
        })
    }
}

/// `categories`
pub(crate) const CATEGORIES: Table = Table {
    name: "categories",
    about: "A tree of categories : a category can sit under another one.",
    columns: &[
        KEY,
        Column {
            name: "name",
            holds: Holds::Text(60),
            required: true,
            validations: "minLength: 2, maxLength: 60",
            conversions: "trim: true",
            about: "What the shop calls it.",
            ..PLAIN
        },
        Column {
            name: "slug",
            holds: Holds::Text(60),
            required: true,
            unique: true,
            validations: "maxLength: 60",
            conversions: "trim: true, toLowerCase: true",
            about: "Its name in addresses : unique, in small letters.",
            ..PLAIN
        },
        Column {
            name: "parent_id",
            holds: Holds::Link("categories"),
            about: "The category above it, in the same table. Read it with deep.",
            ..PLAIN
        },
    ],
    many: &[
        Many { name: "children", table: "categories", column: "parent_id", about: "The categories under it." },
        Many { name: "products", table: "products", column: "category_id", about: "Its products." },
    ],
    natural: Some("slug"),
    range: None,
    indexed: &["parent_id"],
};

/// `customers`
pub(crate) const CUSTOMERS: Table = Table {
    name: "customers",
    about: "Who buys : a unique email, a phone kept encrypted.",
    columns: &[
        KEY,
        Column {
            name: "name",
            holds: Holds::Text(80),
            required: true,
            validations: "minLength: 2, maxLength: 80",
            conversions: "trim: true",
            about: "The full name.",
            ..PLAIN
        },
        Column {
            name: "email",
            holds: Holds::Text(120),
            required: true,
            unique: true,
            validations: "email: true, maxLength: 120",
            conversions: "trim: true, toLowerCase: true",
            about: "Unique, and kept in small letters.",
            ..PLAIN
        },
        Column {
            name: "phone",
            holds: Holds::Text(255),
            conversions: "encryption: true",
            about: "Kept encrypted : the APIs answer what is kept, g.sys.system.decrypt reads it.",
            ..PLAIN
        },
        Column {
            name: "password",
            holds: Holds::Text(255),
            conversions: "hashing: true",
            about: "Kept hashed. None in tour data : the demo customers of the Database Installer have one.",
            ..PLAIN
        },
        Column {
            name: "city",
            holds: Holds::Text(60),
            validations: "maxLength: 60",
            conversions: "trim: true",
            ..PLAIN
        },
        Column {
            name: "country",
            holds: Holds::Text(2),
            validations: "minLength: 2, maxLength: 2",
            conversions: "trim: true, toUpperCase: true",
            about: "A code of two letters : IN, US, DE ...",
            ..PLAIN
        },
        Column {
            name: "is_vip",
            holds: Holds::Flag,
            defaults_to: Some(Default::Flag(false)),
            about: "A flag : false when a row has none.",
            ..PLAIN
        },
        Column { name: "joined_at", holds: Holds::Moment, about: "When the customer joined.", ..PLAIN },
    ],
    many: &[
        Many { name: "orders", table: "orders", column: "customer_id", about: "The orders of the customer." },
        Many { name: "reviews", table: "reviews", column: "customer_id", about: "What the customer wrote." },
    ],
    natural: Some("email"),
    range: None,
    indexed: &[],
};

/// The fields of the JSON details of a product.
const DETAILS: &[(&str, Nested)] = &[
    ("color", Nested::Text),
    ("weight_g", Nested::Whole),
    ("author", Nested::Text),
    ("pages", Nested::Whole),
    ("tags", Nested::Texts),
];

/// `products`
pub(crate) const PRODUCTS: Table = Table {
    name: "products",
    about: "What the shop sells : a unique code, a price in cents, a status, JSON details.",
    columns: &[
        KEY,
        Column {
            name: "sku",
            holds: Holds::Text(20),
            required: true,
            unique: true,
            validations: "maxLength: 20",
            conversions: "trim: true, toUpperCase: true",
            about: "The code people use : unique, in capitals.",
            ..PLAIN
        },
        Column {
            name: "name",
            holds: Holds::Text(120),
            required: true,
            validations: "minLength: 2, maxLength: 120",
            conversions: "trim: true",
            ..PLAIN
        },
        Column {
            name: "category_id",
            holds: Holds::Link("categories"),
            required: true,
            about: "Its category. Read it with deep, and the category above it too.",
            ..PLAIN
        },
        Column {
            name: "price_cents",
            holds: Holds::Whole,
            required: true,
            validations: "min: 0",
            about: "The price in cents : money is never kept as a float.",
            ..PLAIN
        },
        Column {
            name: "stock",
            holds: Holds::Whole,
            validations: "min: 0",
            defaults_to: Some(Default::Whole(0)),
            about: "How many are left. Some are at 0.",
            ..PLAIN
        },
        Column {
            name: "status",
            holds: Holds::Text(10),
            validations: "enum: ['ACTIVE', 'DRAFT', 'ARCHIVED']",
            conversions: "trim: true, toUpperCase: true",
            defaults_to: Some(Default::Text("ACTIVE")),
            about: "One of three values : ACTIVE when a row has none.",
            ..PLAIN
        },
        Column {
            name: "details",
            holds: Holds::Json(DETAILS),
            about: "JSON : color, weight, author, pages, tags.",
            ..PLAIN
        },
        Column { name: "created_at", holds: Holds::Moment, ..PLAIN },
    ],
    many: &[Many { name: "reviews", table: "reviews", column: "product_id", about: "What customers wrote of it." }],
    natural: Some("sku"),
    range: None,
    indexed: &["category_id"],
};

/// The fields of the JSON shipping of an order.
const SHIPPING: &[(&str, Nested)] = &[("city", Nested::Text), ("country", Nested::Text), ("method", Nested::Text)];

/// The first number the server gives an order.
pub(crate) const FIRST_ORDER_NO: u32 = 1001;

/// `orders`
pub(crate) const ORDERS: Table = Table {
    name: "orders",
    about: "What customers bought : a number the server counts, a status, JSON shipping, lines.",
    columns: &[
        KEY,
        Column {
            name: "order_no",
            holds: Holds::Whole,
            counts_from: Some(FIRST_ORDER_NO),
            about: "A number for people, counted by the server : see Auto Increments.",
            ..PLAIN
        },
        Column {
            name: "customer_id",
            holds: Holds::Link("customers"),
            required: true,
            about: "Who bought. Filter orders by a field of the customer, or read it with deep.",
            ..PLAIN
        },
        Column {
            name: "status",
            holds: Holds::Text(12),
            validations: "enum: ['PENDING', 'PAID', 'SHIPPED', 'DELIVERED', 'CANCELLED']",
            conversions: "trim: true, toUpperCase: true",
            defaults_to: Some(Default::Text("PENDING")),
            about: "PENDING when a row has none.",
            ..PLAIN
        },
        Column { name: "total_cents", holds: Holds::Whole, validations: "min: 0", ..PLAIN },
        Column { name: "placed_at", holds: Holds::Moment, about: "When it was placed : sort on it.", ..PLAIN },
        Column { name: "shipping", holds: Holds::Json(SHIPPING), about: "JSON : where it goes, and how.", ..PLAIN },
        Column {
            name: "created_by",
            holds: Holds::Text(60),
            validations: "maxLength: 60",
            about: "The API user who made it, default or demo : a rule can show each user only its own rows.",
            ..PLAIN
        },
    ],
    many: &[Many {
        name: "items",
        table: "order_items",
        column: "order_id",
        about: "Its lines : save them with the order by master save.",
    }],
    natural: None,
    range: None,
    indexed: &["customer_id"],
};

/// `order_items`
pub(crate) const ORDER_ITEMS: Table = Table {
    name: "order_items",
    about: "The lines of the orders : a product, a quantity, the price paid.",
    columns: &[
        KEY,
        Column {
            name: "order_id",
            holds: Holds::Link("orders"),
            required: true,
            about: "The order of the line.",
            ..PLAIN
        },
        Column {
            name: "product_id",
            holds: Holds::Link("products"),
            required: true,
            about: "What was bought. deep goes on to its category.",
            ..PLAIN
        },
        Column { name: "quantity", holds: Holds::Whole, required: true, validations: "min: 1, max: 99", ..PLAIN },
        Column {
            name: "unit_price_cents",
            holds: Holds::Whole,
            required: true,
            validations: "min: 0",
            about: "The price when it was bought, in cents.",
            ..PLAIN
        },
    ],
    many: &[],
    natural: None,
    range: None,
    indexed: &["order_id", "product_id"],
};

/// `reviews`
pub(crate) const REVIEWS: Table = Table {
    name: "reviews",
    about: "What customers wrote of products : stars from 1 to 5.",
    columns: &[
        KEY,
        Column { name: "product_id", holds: Holds::Link("products"), required: true, ..PLAIN },
        Column { name: "customer_id", holds: Holds::Link("customers"), required: true, ..PLAIN },
        Column {
            name: "stars",
            holds: Holds::Whole,
            required: true,
            validations: "min: 1, max: 5",
            about: "From 1 to 5 : the database checks it too.",
            ..PLAIN
        },
        Column {
            name: "title",
            holds: Holds::Text(120),
            validations: "maxLength: 120",
            conversions: "trim: true",
            ..PLAIN
        },
        Column { name: "body", holds: Holds::Text(1000), validations: "maxLength: 1000", ..PLAIN },
        Column { name: "created_at", holds: Holds::Moment, ..PLAIN },
    ],
    many: &[],
    natural: None,
    range: Some(("stars", 1, 5)),
    indexed: &["product_id", "customer_id"],
};

/// The tables, each after the ones it points at.
pub(crate) const TABLES: [Table; 6] = [CATEGORIES, CUSTOMERS, PRODUCTS, ORDERS, ORDER_ITEMS, REVIEWS];

/// The table the steps use when the person has none of its own : rows of it can be saved and removed with nothing to
/// point at.
pub(crate) const FIRST_PICK: &str = "customers";

/// The table the steps about relations use : a customer, lines, products and their categories, one step away each.
pub(crate) const RELATION_PICK: &str = "orders";

/// A table of the shop by its name.
#[cfg(test)]
pub(crate) fn table(name: &str) -> Option<&'static Table> {
    TABLES.iter().find(|table| table.name == name)
}

// ── The rows ─────────────────────────────────────────────────────────────────────────────────────────────────────────

const DAY_MILLIS: i64 = 86_400_000;
const HOUR_MILLIS: i64 = 3_600_000;

/// A moment `days` before the day of `now`, at an hour of that day (UTC).
fn days_ago(now: i64, days: i64, hour: i64) -> Bson {
    let today = now - now.rem_euclid(DAY_MILLIS);
    Bson::DateTime(bson::DateTime::from_millis(today - days * DAY_MILLIS + hour * HOUR_MILLIS))
}

/// The number of a row of a table, as a row which points at it holds it until the key of that row is known.
fn row(number: usize) -> Bson {
    Bson::Int64(i64::try_from(number).unwrap_or(i64::MAX))
}

/// `(name, slug, number of the parent)`
const CATEGORY_ROWS: [(&str, &str, usize); 8] = [
    ("Electronics", "electronics", 0),
    ("Phones", "phones", 1),
    ("Laptops", "laptops", 1),
    ("Audio", "audio", 1),
    ("Home & Kitchen", "home-kitchen", 0),
    ("Coffee", "coffee", 5),
    ("Books", "books", 0),
    ("Outdoors", "outdoors", 0),
];

/// `(name, email, phone, city, country, a VIP, days since they joined)`
const CUSTOMER_ROWS: [(&str, &str, &str, &str, &str, bool, i64); 12] = [
    ("Aarav Mehta", "aarav.mehta@example.com", "+91 98200 55501", "Pune", "IN", true, 300),
    ("Maya Brooks", "maya.brooks@example.com", "+1 512 555 0102", "Austin", "US", false, 284),
    ("Liam Walsh", "liam.walsh@example.com", "+353 1 555 0103", "Dublin", "IE", false, 261),
    ("Sofia Rossi", "sofia.rossi@example.com", "+39 02 555 0104", "Milan", "IT", true, 247),
    ("Kenji Sato", "kenji.sato@example.com", "+81 6 5550 0105", "Osaka", "JP", false, 230),
    ("Amara Okafor", "amara.okafor@example.com", "+234 1 555 0106", "Lagos", "NG", false, 212),
    ("Lucas Martin", "lucas.martin@example.com", "+33 4 5550 0107", "Lyon", "FR", false, 190),
    ("Priya Nair", "priya.nair@example.com", "+91 48400 55508", "Kochi", "IN", true, 171),
    ("Emma Schmidt", "emma.schmidt@example.com", "+49 89 5550 0109", "Munich", "DE", false, 155),
    ("Diego Alvarez", "diego.alvarez@example.com", "+34 95 555 0110", "Seville", "ES", false, 139),
    ("Chloe Dubois", "chloe.dubois@example.com", "+1 514 555 0111", "Montreal", "CA", false, 126),
    ("Noah Williams", "noah.williams@example.com", "+61 2 5550 0112", "Sydney", "AU", false, 118),
];

/// A product : `(sku, name, number of its category, price in cents, stock, status, details)`. The details are
/// `(color, weight in grams, author, pages, tags)`, empty texts and zeros left out.
type ProductRow = (&'static str, &'static str, usize, i32, i32, &'static str, Details);
type Details = (&'static str, i32, &'static str, i32, &'static [&'static str]);

const PRODUCT_ROWS: [ProductRow; 24] = [
    ("PH-AUR6", "Aurora 6 Phone", 2, 49_900, 34, "ACTIVE", ("Graphite", 182, "", 0, &["phone", "5g"])),
    ("PH-AUR6P", "Aurora 6 Pro Phone", 2, 79_900, 12, "ACTIVE", ("Silver", 204, "", 0, &["phone", "5g", "pro"])),
    ("PH-PEBBLE", "Pebble Mini Phone", 2, 22_900, 0, "ACTIVE", ("Mint", 141, "", 0, &["phone", "compact"])),
    ("PH-CASE", "Clear Phone Case", 2, 1_200, 140, "ACTIVE", ("Clear", 28, "", 0, &["case", "accessory"])),
    ("LT-NIM14", "Nimbus 14 Laptop", 3, 89_900, 9, "ACTIVE", ("Space Grey", 1290, "", 0, &["laptop", "ultrabook"])),
    ("LT-NIM16", "Nimbus 16 Laptop", 3, 129_900, 4, "ACTIVE", ("Space Grey", 2050, "", 0, &["laptop", "creator"])),
    ("LT-SLATE13", "Slate 13 Laptop", 3, 64_900, 0, "ARCHIVED", ("Blue", 1180, "", 0, &["laptop", "student"])),
    ("LT-DOCK", "USB-C Dock", 3, 8_900, 25, "ACTIVE", ("Black", 260, "", 0, &["dock", "accessory"])),
    ("AU-HARBOR", "Harbor Wireless Headphones", 4, 14_900, 18, "ACTIVE", ("Black", 250, "", 0, &["audio", "wireless"])),
    ("AU-BUDS", "Harbor Earbuds", 4, 7_900, 40, "ACTIVE", ("White", 48, "", 0, &["audio", "wireless"])),
    ("AU-POCKET", "Pocket Speaker", 4, 3_900, 55, "ACTIVE", ("Red", 310, "", 0, &["audio", "travel"])),
    ("AU-MIC", "Studio USB Microphone", 4, 8_900, 7, "DRAFT", ("Black", 410, "", 0, &["audio", "recording"])),
    ("CF-POUR", "Pour-Over Coffee Set", 6, 2_900, 30, "ACTIVE", ("Glass", 640, "", 0, &["coffee", "brewing"])),
    ("CF-GRIND", "Burr Coffee Grinder", 6, 9_900, 11, "ACTIVE", ("Steel", 1450, "", 0, &["coffee", "grinder"])),
    ("CF-CUPS", "Espresso Cups, Set of Four", 6, 2_400, 26, "ACTIVE", ("White", 520, "", 0, &["coffee", "cups"])),
    ("CF-BEANS", "Single Origin Beans, 1 kg", 6, 2_600, 60, "ACTIVE", ("", 1000, "", 0, &["coffee", "beans"])),
    ("BK-API", "The API Handbook", 7, 3_400, 22, "ACTIVE", ("", 520, "R. Kaur", 312, &["book", "api"])),
    ("BK-SQL30", "Learning SQL in 30 Days", 7, 2_900, 15, "ACTIVE", ("", 470, "M. Okoro", 280, &["book", "database"])),
    (
        "BK-DIST",
        "Distributed Systems Explained",
        7,
        4_400,
        0,
        "DRAFT",
        ("", 690, "T. Lindqvist", 436, &["book", "systems"]),
    ),
    ("OD-TRAIL", "Trail Running Shoes", 8, 12_900, 14, "ACTIVE", ("Orange", 560, "", 0, &["shoes", "running"])),
    ("OD-TENT", "Camping Tent, Two People", 8, 13_900, 6, "ACTIVE", ("Green", 2300, "", 0, &["camping", "tent"])),
    ("OD-BOTTLE", "Insulated Water Bottle", 8, 2_200, 80, "ACTIVE", ("Teal", 390, "", 0, &["bottle", "travel"])),
    ("OD-RAIN", "Waterproof Rain Jacket", 8, 11_900, 0, "ARCHIVED", ("Yellow", 420, "", 0, &["jacket", "rain"])),
    ("OD-LAMP", "Rechargeable Headlamp", 8, 3_500, 33, "ACTIVE", ("Black", 95, "", 0, &["light", "camping"])),
];

/// The customer of each order, by number : some customers order more than others, every one at least once.
const ORDER_CUSTOMERS: [usize; 30] =
    [1, 2, 3, 1, 4, 5, 6, 8, 7, 9, 1, 10, 4, 11, 12, 2, 8, 3, 9, 1, 5, 4, 6, 8, 10, 2, 7, 11, 4, 9];

/// How many lines each order has : 72 in all.
const LINES: [usize; 10] = [2, 3, 2, 1, 3, 2, 4, 2, 3, 2];

/// The orders which were cancelled, by number.
const CANCELLED: [usize; 2] = [7, 20];

/// A review : `(number of the product, number of the customer, stars, title, text, days ago)`.
type ReviewRow = (usize, usize, i32, &'static str, &'static str, i64);

const REVIEW_ROWS: [ReviewRow; 20] = [
    (1, 2, 5, "Fast and light", "The battery lasts two days. The camera is better than I expected.", 90),
    (1, 7, 4, "Great value", "Does everything I need. The case could be sturdier.", 70),
    (2, 1, 5, "Worth the upgrade", "The screen is bright outdoors and it charges quickly.", 85),
    (5, 4, 5, "My new travel laptop", "Light enough for daily trips, and silent under load.", 75),
    (6, 9, 4, "Fast, a little heavy", "Exports video in half the time. Heavier than I hoped.", 60),
    (9, 5, 5, "Quiet trains at last", "The noise cancelling works well. Comfortable on long trips.", 66),
    (10, 8, 3, "Good sound, loose fit", "The sound is clear, but they slip out when I run.", 50),
    (11, 12, 4, "Small but loud", "Fills a room. The strap is handy at the beach.", 30),
    (14, 3, 5, "An even grind", "Every setting is consistent. My morning coffee got better.", 58),
    (13, 10, 4, "A nice ritual", "Easy to use and to clean. The filter holder feels light.", 44),
    (16, 11, 5, "Fruity and fresh", "Roasted a week before it arrived. Lovely as a pour-over.", 25),
    (15, 6, 2, "One arrived chipped", "Pretty cups, but one was chipped in the box.", 40),
    (17, 9, 5, "Clear and practical", "Short chapters with real examples. I use it at work.", 52),
    (18, 2, 4, "Good for beginners", "The first two weeks are excellent. The last chapters rush.", 38),
    (20, 4, 5, "Grippy on wet rocks", "Light, and my feet stay dry on short runs.", 33),
    (21, 7, 3, "Fine for summer", "Easy to pitch. Some condensation on cold nights.", 47),
    (22, 1, 4, "Cold all day", "Keeps water cold for hours. The lid is a bit stiff.", 20),
    (24, 10, 5, "Bright and light", "Charges over USB and lasts a weekend of camping.", 15),
    (8, 8, 1, "Stopped working", "It worked for a week, then the screen output failed.", 12),
    (4, 5, 4, "Does the job", "Thin and clear. It turned a little yellow after a month.", 8),
];

/// A small generator of numbers : the same rows on every computer.
struct Seed(u32);

impl Seed {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        usize::try_from(self.0 >> 8).unwrap_or(0) % limit.max(1)
    }
}

/// The rows of every table, each table after the ones it points at, `now` in milliseconds. A row of `order_items`
/// points at its order by number : the orders and their lines are saved together.
#[must_use]
pub(crate) fn rows(now: i64) -> Vec<(&'static str, Vec<Document>)> {
    let categories: Vec<Document> = CATEGORY_ROWS
        .iter()
        .map(|(name, slug, parent)| {
            let parent = if *parent == 0 { Bson::Null } else { row(*parent) };
            doc! { "name": *name, "slug": *slug, "parent_id": parent }
        })
        .collect();
    let customers: Vec<Document> = CUSTOMER_ROWS
        .iter()
        .enumerate()
        .map(|(at, (name, email, phone, city, country, vip, joined))| {
            let hour = i64::try_from(at % 9).unwrap_or(0) + 8;
            doc! {
                "name": *name, "email": *email, "phone": *phone, "city": *city, "country": *country,
                "is_vip": *vip, "joined_at": days_ago(now, *joined, hour),
            }
        })
        .collect();
    let products: Vec<Document> = PRODUCT_ROWS
        .iter()
        .enumerate()
        .map(|(at, (sku, name, category, price, stock, status, details))| {
            let (color, weight, author, pages, tags) = details;
            let mut written = Document::new();
            if !color.is_empty() {
                written.insert("color", *color);
            }
            written.insert("weight_g", *weight);
            if !author.is_empty() {
                written.insert("author", *author);
                written.insert("pages", *pages);
            }
            written.insert("tags", tags.iter().map(|tag| Bson::String((*tag).to_owned())).collect::<Vec<_>>());
            let days = 200 - i64::try_from(at).unwrap_or(0) * 3;
            doc! {
                "sku": *sku, "name": *name, "category_id": row(*category), "price_cents": *price, "stock": *stock,
                "status": *status, "details": written, "created_at": days_ago(now, days, 10),
            }
        })
        .collect();
    let (orders, items) = orders_and_lines(now);
    let reviews: Vec<Document> = REVIEW_ROWS
        .iter()
        .map(|(product, customer, stars, title, body, days)| {
            doc! {
                "product_id": row(*product), "customer_id": row(*customer), "stars": *stars, "title": *title,
                "body": *body, "created_at": days_ago(now, *days, 19),
            }
        })
        .collect();
    vec![
        (CATEGORIES.name, categories),
        (CUSTOMERS.name, customers),
        (PRODUCTS.name, products),
        (ORDERS.name, orders),
        (ORDER_ITEMS.name, items),
        (REVIEWS.name, reviews),
    ]
}

/// The orders, oldest first, and their lines : each line a product which was for sale, at most once in an order. The
/// status follows the age of the order. A third of the orders were made by the API user `demo`.
fn orders_and_lines(now: i64) -> (Vec<Document>, Vec<Document>) {
    let mut seed = Seed(20_261_109);
    let sold: Vec<usize> =
        PRODUCT_ROWS.iter().enumerate().filter(|(_, product)| product.5 != "DRAFT").map(|(at, _)| at + 1).collect();
    let (mut orders, mut items) = (Vec::new(), Vec::new());
    for (at, customer) in ORDER_CUSTOMERS.iter().enumerate() {
        let number = at + 1;
        let days = 118 - i64::try_from(at).unwrap_or(0) * 4;
        let status = if CANCELLED.contains(&number) {
            "CANCELLED"
        } else if days > 30 {
            "DELIVERED"
        } else if days > 10 {
            "SHIPPED"
        } else if days > 3 {
            "PAID"
        } else {
            "PENDING"
        };
        let mut chosen: Vec<usize> = Vec::new();
        while chosen.len() < LINES[at % LINES.len()] {
            let product = sold[seed.below(sold.len())];
            if !chosen.contains(&product) {
                chosen.push(product);
            }
        }
        let mut total = 0;
        for product in chosen {
            let price = PRODUCT_ROWS[product - 1].3;
            let quantity = i32::try_from(1 + seed.below(3)).unwrap_or(1);
            total += price * quantity;
            items.push(doc! {
                "order_id": row(number), "product_id": row(product), "quantity": quantity, "unit_price_cents": price,
            });
        }
        let (_, _, _, city, country, _, _) = CUSTOMER_ROWS[customer - 1];
        let method = if total > 50_000 { "express" } else { "standard" };
        orders.push(doc! {
            "customer_id": row(*customer), "status": status, "total_cents": total,
            "placed_at": days_ago(now, days, 9 + i64::try_from(at % 10).unwrap_or(0)),
            "shipping": { "city": city, "country": country, "method": method },
            "created_by": if at % 3 == 2 { "demo" } else { "default" },
        });
    }
    (orders, items)
}

/// How many rows each table gets.
#[must_use]
pub(crate) fn counts() -> Vec<(&'static str, usize)> {
    rows(0).into_iter().map(|(table, rows)| (table, rows.len())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shop_has_its_six_tables_and_its_rows() {
        let counts = counts();
        assert_eq!(
            counts,
            [
                ("categories", 8),
                ("customers", 12),
                ("products", 24),
                ("orders", 30),
                ("order_items", 72),
                ("reviews", 20)
            ]
        );
        assert_eq!(counts.iter().map(|(_, count)| count).sum::<usize>(), 166);
    }

    #[test]
    fn the_rows_are_the_same_every_time() {
        assert_eq!(rows(1_700_000_000_000), rows(1_700_000_000_000));
        // Only the dates follow the day.
        let strip = |rows: Vec<(&str, Vec<Document>)>| -> Vec<Vec<Document>> {
            rows.into_iter()
                .map(|(_, rows)| {
                    rows.into_iter()
                        .map(|mut row| {
                            for date in ["joined_at", "created_at", "placed_at"] {
                                row.remove(date);
                            }
                            row
                        })
                        .collect()
                })
                .collect()
        };
        assert_eq!(strip(rows(0)), strip(rows(1_800_000_000_000)));
    }

    /// Every number of a row a row points at is a row of that table, and every table points only at tables before it.
    #[test]
    fn every_row_points_at_a_row_which_is_there() {
        let all = rows(0);
        for (at, (name, table_rows)) in all.iter().enumerate() {
            let table = table(name).expect("a table of the shop");
            for linked in table.points_at() {
                let before = all[..at].iter().any(|(earlier, _)| *earlier == linked);
                assert!(before, "{name} points at {linked}, which comes later");
            }
            for row in table_rows {
                for column in table.columns {
                    let Holds::Link(target) = column.holds else { continue };
                    let count = all.iter().find(|(other, _)| *other == target).map_or(0, |(_, rows)| rows.len());
                    match row.get(column.name) {
                        Some(Bson::Int64(number)) => {
                            let number = usize::try_from(*number).expect("a number");
                            assert!((1..=count).contains(&number), "{name}.{} : {number} of {count}", column.name);
                            if target == *name {
                                let own = table_rows.iter().position(|other| other == row).expect("the row") + 1;
                                assert!(number < own, "a category sits under one made before it");
                            }
                        }
                        Some(Bson::Null) | None => assert!(!column.required, "{name}.{} is required", column.name),
                        Some(other) => panic!("{name}.{} : {other}", column.name),
                    }
                }
            }
        }
    }

    #[test]
    fn a_column_which_tells_rows_apart_does() {
        for (name, table_rows) in rows(0) {
            let table = table(name).expect("a table");
            for column in table.columns.iter().filter(|column| column.unique) {
                let mut seen: Vec<String> =
                    table_rows.iter().map(|row| row.get_str(column.name).expect("a text").to_owned()).collect();
                let all = seen.len();
                seen.sort();
                seen.dedup();
                assert_eq!(seen.len(), all, "{name}.{} is unique", column.name);
            }
            if let Some(natural) = table.natural {
                assert!(table.columns.iter().any(|column| column.name == natural && column.unique), "{name}.{natural}");
            }
        }
    }

    #[test]
    fn every_row_holds_only_columns_of_its_table() {
        for (name, table_rows) in rows(0) {
            let table = table(name).expect("a table");
            for row in &table_rows {
                for key in row.keys() {
                    assert!(table.columns.iter().any(|column| column.name == key), "{name} has no column {key}");
                }
                for column in table.columns.iter().filter(|column| column.required) {
                    assert!(row.contains_key(column.name), "{name} : {} is required", column.name);
                }
            }
        }
    }

    /// The total of an order is what its lines cost, a product is once at most in an order, and nothing was sold that
    /// is not for sale.
    #[test]
    fn orders_add_up() {
        let (orders, items) = orders_and_lines(0);
        assert_eq!(orders.len(), ORDER_CUSTOMERS.len());
        for (at, order) in orders.iter().enumerate() {
            let number = i64::try_from(at + 1).expect("a number");
            let lines: Vec<&Document> =
                items.iter().filter(|item| item.get_i64("order_id").ok() == Some(number)).collect();
            assert!((1..=4).contains(&lines.len()));
            let mut products: Vec<i64> =
                lines.iter().map(|line| line.get_i64("product_id").expect("a product")).collect();
            products.sort_unstable();
            products.dedup();
            assert_eq!(products.len(), lines.len(), "a product once in an order");
            let total: i32 = lines
                .iter()
                .map(|line| {
                    line.get_i32("quantity").expect("a quantity") * line.get_i32("unit_price_cents").expect("a price")
                })
                .sum();
            assert_eq!(order.get_i32("total_cents").ok(), Some(total));
            for product in products {
                let status = PRODUCT_ROWS[usize::try_from(product).expect("a number") - 1].5;
                assert_ne!(status, "DRAFT");
            }
        }
        let statuses: Vec<&str> = orders.iter().map(|order| order.get_str("status").expect("a status")).collect();
        for status in ["PENDING", "PAID", "SHIPPED", "DELIVERED", "CANCELLED"] {
            assert!(statuses.contains(&status), "an order is {status}");
        }
        let by_demo = orders.iter().filter(|order| order.get_str("created_by").ok() == Some("demo")).count();
        assert_eq!(by_demo, 10);
    }

    #[test]
    fn every_customer_ordered_and_stars_stay_in_their_range() {
        for customer in 1..=CUSTOMER_ROWS.len() {
            assert!(ORDER_CUSTOMERS.contains(&customer), "customer {customer} ordered");
        }
        let (column, low, high) = REVIEWS.range.expect("a range");
        for (_, rows) in rows(0).into_iter().filter(|(name, _)| *name == "reviews") {
            for row in rows {
                let stars = row.get_i32(column).expect("stars");
                assert!((low..=high).contains(&stars));
            }
        }
    }

    #[test]
    fn the_tables_the_steps_pick_are_tables_of_the_shop() {
        assert!(table(FIRST_PICK).is_some_and(|table| table.points_at().next().is_none()));
        assert!(table(RELATION_PICK).is_some_and(|table| table.points_at().next().is_some() && !table.many.is_empty()));
    }
}
