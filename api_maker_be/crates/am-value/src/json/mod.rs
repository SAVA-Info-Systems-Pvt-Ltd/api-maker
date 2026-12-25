//! JSON, read and written the way JavaScript does it.

pub mod raw;
mod read;
mod write;

pub use read::{MAX_DEPTH, ParseError, ParseOptions, message_like_node, parse, parse_with};
pub use write::{
    array_index, document_to_string, object_id_digits, to_string, to_string_pretty, write_array, write_binary,
    write_bson, write_date, write_document, write_f64, write_i64, write_integer, write_object_id, write_string,
};
