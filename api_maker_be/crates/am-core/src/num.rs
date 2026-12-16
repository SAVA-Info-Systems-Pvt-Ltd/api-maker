//! Numbers which change their kind, by name.
//!
//! `as` between two kinds of numbers does whatever fits the two : it cuts bits off, turns a number which is no
//! number into 0, or takes the nearest number there is, and the line says none of it. Where a number changes its
//! kind and could lose something on the way, it goes through one of these, whose name says what becomes of it.

/// The whole part of a number of JavaScript (a time in milliseconds, a count a caller sent), as far as an `i64`
/// holds it : the nearest `i64` for a number beyond them, 0 for what is no number.
#[must_use]
pub fn whole_i64(number: f64) -> i64 {
    #[expect(clippy::cast_possible_truncation, reason = "the whole part is what is asked for, the nearest one beyond")]
    {
        number as i64
    }
}

/// A count a caller sent as a number of JavaScript : its whole part, `most` at the most, and none at all for what is
/// no number, is below 1 or has no end.
#[must_use]
pub fn count_up_to(number: f64, most: usize) -> usize {
    if !number.is_finite() || number < 1.0 {
        return 0;
    }
    #[expect(clippy::cast_precision_loss, reason = "a limit of a count, far below what a double tells apart")]
    let most_as_number = most as f64;
    if number >= most_as_number {
        return most;
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "from 1 up to `most` : the whole part is what is asked for"
    )]
    {
        number as usize
    }
}

/// A count as an `i64` (what BSON and JSON hold) : the largest `i64` for a count beyond them.
#[must_use]
pub fn saturating_i64(count: usize) -> i64 {
    i64::try_from(count).unwrap_or(i64::MAX)
}

/// A number as a `u32` : the largest `u32` for a number beyond them.
#[must_use]
pub fn saturating_u32(number: u64) -> u32 {
    u32::try_from(number).unwrap_or(u32::MAX)
}

/// A number as a `u64` : the largest `u64` for a number beyond them.
#[must_use]
pub fn saturating_u64(number: u128) -> u64 {
    u64::try_from(number).unwrap_or(u64::MAX)
}

/// A number as JavaScript hands it to the driver : 32 bits when it is a whole number which fits, else a double.
#[must_use]
pub(crate) fn js_number(number: f64) -> bson::Bson {
    #[expect(clippy::cast_possible_truncation, reason = "checked to be a whole number of 32 bits")]
    let whole = number as i32;
    if number.fract() == 0.0 && f64::from(whole) == number && !(number == 0.0 && number.is_sign_negative()) {
        bson::Bson::Int32(whole)
    } else {
        bson::Bson::Double(number)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_an_int32_when_it_is_a_whole_one_which_fits() {
        assert_eq!(js_number(5.0), bson::Bson::Int32(5));
        assert_eq!(js_number(5.5), bson::Bson::Double(5.5));
        assert_eq!(js_number(-0.0), bson::Bson::Double(-0.0));
        assert_eq!(js_number(4_294_967_296.0), bson::Bson::Double(4_294_967_296.0));
    }

    #[test]
    fn a_number_of_javascript_is_its_whole_part_as_far_as_it_goes() {
        assert_eq!(whole_i64(0.0), 0);
        assert_eq!(whole_i64(-0.0), 0);
        assert_eq!(whole_i64(1_700_000_000_123.9), 1_700_000_000_123);
        assert_eq!(whole_i64(-1.9), -1);
        assert_eq!(whole_i64(9_007_199_254_740_991.0), 9_007_199_254_740_991);
        // Beyond what an `i64` holds : the nearest one. No number at all : 0.
        assert_eq!(whole_i64(1e300), i64::MAX);
        assert_eq!(whole_i64(-1e300), i64::MIN);
        assert_eq!(whole_i64(f64::INFINITY), i64::MAX);
        assert_eq!(whole_i64(f64::NEG_INFINITY), i64::MIN);
        assert_eq!(whole_i64(f64::NAN), 0);
    }

    #[test]
    fn a_count_a_caller_sent_is_a_count_up_to_its_limit() {
        assert_eq!(count_up_to(3.0, 1024), 3);
        assert_eq!(count_up_to(3.99, 1024), 3);
        assert_eq!(count_up_to(1.0, 1024), 1);
        assert_eq!(count_up_to(1024.0, 1024), 1024);
        assert_eq!(count_up_to(1023.5, 1024), 1023);
        assert_eq!(count_up_to(1025.0, 1024), 1024);
        assert_eq!(count_up_to(1e300, 1024), 1024);
        // What is no count is none.
        for none in [0.0, 0.99, -0.0, -1.0, -1e300, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(count_up_to(none, 1024), 0, "{none}");
        }
        assert_eq!(count_up_to(5.0, 0), 0);
        assert_eq!(count_up_to(1e30, usize::MAX), usize::MAX);
    }

    #[test]
    fn a_number_which_does_not_fit_is_the_largest_there_is() {
        assert_eq!(saturating_i64(0), 0);
        assert_eq!(saturating_i64(12), 12);
        assert_eq!(saturating_i64(usize::MAX), i64::MAX);
        assert_eq!(saturating_u32(0), 0);
        assert_eq!(saturating_u32(u64::from(u32::MAX)), u32::MAX);
        assert_eq!(saturating_u32(u64::from(u32::MAX) + 1), u32::MAX);
        assert_eq!(saturating_u32(u64::MAX), u32::MAX);
        assert_eq!(saturating_u64(60_000), 60_000);
        assert_eq!(saturating_u64(u128::from(u64::MAX)), u64::MAX);
        assert_eq!(saturating_u64(u128::MAX), u64::MAX);
    }
}
