//! Numbers as MongoDB has them : Int32, Int64, Double and Decimal128, compared across their types, and the
//! arithmetic of the update operators (`$inc`, `$mul`) and of the expressions (`$add`, `$subtract`, `$multiply`,
//! `$divide`, `$mod`).
//!
//! - **Comparisons** are exact. An Int64 and a Double are compared as MongoDB compares them (`compareLongToDouble`) ;
//!   a Decimal128 and a Double by the Double rounded to 34 digits, as MongoDB does. NaN is below every number, and
//!   equal to NaN.
//! - **The arithmetic of updates** widens as MongoDB's `SafeNum` : two Int32 which overflow give an Int64, two Int64
//!   which overflow are an error.
//! - **The arithmetic of expressions** widens as the expressions of the aggregation framework : an Int64 which
//!   overflows becomes a Double.
//! - **Decimal128** values are added, subtracted, multiplied and divided exactly, then rounded to 34 digits (half to
//!   even), with the exponent IEEE 754 prefers, as MongoDB's decimal library gives them.

use std::cmp::Ordering;

use bson::{Bson, Decimal128};

use crate::{Error, Result};

/// The largest coefficient of a Decimal128 : 34 nines.
const MAX_COEFFICIENT: u128 = 9_999_999_999_999_999_999_999_999_999_999_999;
/// The bias of the exponent of a Decimal128.
const EXPONENT_BIAS: i32 = 6176;
/// The smallest exponent of a Decimal128.
const MIN_EXPONENT: i32 = -6176;
/// The largest exponent of a Decimal128.
const MAX_EXPONENT: i32 = 6111;
/// The digits of a Decimal128.
const DECIMAL_DIGITS: usize = 34;

/// A number of any of MongoDB's types.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Number {
    /// Int32.
    Int(i32),
    /// Int64.
    Long(i64),
    /// Double.
    Double(f64),
    /// Decimal128.
    Decimal(Dec),
}

/// A Decimal128, read : its sign and what it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dec {
    /// Below zero (also for a zero with its sign, `-0`).
    pub negative: bool,
    /// What the value is.
    pub kind: DecKind,
}

/// What a Decimal128 is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecKind {
    /// Not a number.
    NaN,
    /// Infinity, with the sign of [`Dec::negative`].
    Infinity,
    /// `coefficient × 10^exponent`.
    Finite {
        /// At most 34 digits.
        coefficient: u128,
        /// From -6176 to 6111.
        exponent: i32,
    },
}

impl Number {
    /// The number a value is ; `None` for a value which is no number.
    #[must_use]
    pub fn of(value: &Bson) -> Option<Self> {
        match value {
            Bson::Int32(number) => Some(Self::Int(*number)),
            Bson::Int64(number) => Some(Self::Long(*number)),
            Bson::Double(number) => Some(Self::Double(*number)),
            Bson::Decimal128(number) => Some(Self::Decimal(Dec::of(number))),
            _ => None,
        }
    }

    /// The value of the number.
    #[must_use]
    pub fn to_bson(self) -> Bson {
        match self {
            Self::Int(number) => Bson::Int32(number),
            Self::Long(number) => Bson::Int64(number),
            Self::Double(number) => Bson::Double(number),
            Self::Decimal(number) => Bson::Decimal128(number.to_decimal128()),
        }
    }

    /// The number as a Double (a Decimal128 rounded to the nearest Double).
    #[must_use]
    pub fn to_f64(self) -> f64 {
        match self {
            Self::Int(number) => f64::from(number),
            #[allow(clippy::cast_precision_loss)]
            Self::Long(number) => number as f64,
            Self::Double(number) => number,
            Self::Decimal(number) => number.to_f64(),
        }
    }

    /// The number as a Decimal128 : exact for Int32 and Int64, a Double rounded to 34 digits (or to 15, as
    /// MongoDB's `coerceToDecimal` does for the arithmetic of expressions, see [`Dec::of_f64_15`]).
    #[must_use]
    pub fn to_dec(self) -> Dec {
        match self {
            Self::Int(number) => Dec::of_i64(i64::from(number)),
            Self::Long(number) => Dec::of_i64(number),
            Self::Double(number) => Dec::of_f64_34(number),
            Self::Decimal(number) => number,
        }
    }

    /// Whether the number is NaN.
    #[must_use]
    pub fn is_nan(self) -> bool {
        match self {
            Self::Double(number) => number.is_nan(),
            Self::Decimal(number) => number.kind == DecKind::NaN,
            _ => false,
        }
    }

    /// Whether the number is zero (`0`, `0.0`, `-0.0`, a Decimal128 zero).
    #[must_use]
    pub fn is_zero(self) -> bool {
        match self {
            Self::Int(number) => number == 0,
            Self::Long(number) => number == 0,
            Self::Double(number) => number == 0.0,
            Self::Decimal(number) => matches!(number.kind, DecKind::Finite { coefficient: 0, .. }),
        }
    }

    /// The number cut to a whole Int64 toward zero, as MongoDB's `coerceToLong` : `None` for NaN, an infinity, or
    /// what does not fit.
    #[must_use]
    pub fn truncated_long(self) -> Option<i64> {
        match self {
            Self::Int(number) => Some(i64::from(number)),
            Self::Long(number) => Some(number),
            Self::Double(number) => f64_to_i64(number.trunc()),
            Self::Decimal(number) => number.truncated_i64(),
        }
    }

    /// Whether the number has no fractional part.
    #[must_use]
    pub fn is_integral(self) -> bool {
        match self {
            Self::Int(_) | Self::Long(_) => true,
            Self::Double(number) => number.is_finite() && number.fract() == 0.0,
            Self::Decimal(number) => number.is_integral(),
        }
    }

    /// The rank of the type, from the narrowest : Int32, Int64, Double, Decimal128.
    pub(crate) fn rank(self) -> u8 {
        match self {
            Self::Int(_) => 0,
            Self::Long(_) => 1,
            Self::Double(_) => 2,
            Self::Decimal(_) => 3,
        }
    }
}

/// A Double as an Int64 when it is whole and fits.
#[must_use]
pub fn f64_to_i64(value: f64) -> Option<i64> {
    // 2^63 is the first Double above every Int64.
    const BOUND: f64 = 9_223_372_036_854_775_808.0;
    if value.is_nan() || !(-BOUND..BOUND).contains(&value) || value.fract() != 0.0 {
        return None;
    }
    #[allow(clippy::cast_possible_truncation)]
    Some(value as i64)
}

// ───────────────────────────────────────────── comparisons ─────────────────────────────────────────────

/// MongoDB's order of two numbers, whatever their types.
#[must_use]
pub fn compare(left: Number, right: Number) -> Ordering {
    match (left, right) {
        (Number::Int(left), Number::Int(right)) => left.cmp(&right),
        (Number::Int(left), Number::Long(right)) => i64::from(left).cmp(&right),
        (Number::Long(left), Number::Int(right)) => left.cmp(&i64::from(right)),
        (Number::Long(left), Number::Long(right)) => left.cmp(&right),
        (Number::Double(left), Number::Double(right)) => compare_doubles(left, right),
        (Number::Int(left), Number::Double(right)) => compare_long_to_double(i64::from(left), right),
        (Number::Long(left), Number::Double(right)) => compare_long_to_double(left, right),
        (Number::Double(left), Number::Int(right)) => compare_long_to_double(i64::from(right), left).reverse(),
        (Number::Double(left), Number::Long(right)) => compare_long_to_double(right, left).reverse(),
        (left, right) => compare_decimals(left.to_dec(), right.to_dec()),
    }
}

/// MongoDB's `compareDoubles` : NaN below every number and equal to NaN, `-0.0` equal to `0.0`.
#[must_use]
pub fn compare_doubles(left: f64, right: f64) -> Ordering {
    if left < right {
        Ordering::Less
    } else if left > right {
        Ordering::Greater
    } else if left == right {
        Ordering::Equal
    } else if left.is_nan() {
        if right.is_nan() { Ordering::Equal } else { Ordering::Less }
    } else {
        Ordering::Greater
    }
}

/// MongoDB's `compareLongToDouble`.
#[must_use]
pub fn compare_long_to_double(left: i64, right: f64) -> Ordering {
    // Every Int64 is above NaN.
    if right.is_nan() {
        return Ordering::Greater;
    }
    // Whole numbers of a magnitude up to 2^53 are exact as Doubles.
    const PRECISE: i64 = 1 << 53;
    if (-PRECISE..=PRECISE).contains(&left) {
        #[allow(clippy::cast_precision_loss)]
        return compare_doubles(left as f64, right);
    }
    // 2^63 : Doubles of a larger magnitude (infinities too) are beyond every Int64.
    const BOUND: f64 = 9_223_372_036_854_775_808.0;
    if right >= BOUND {
        return Ordering::Less;
    }
    if right < -BOUND {
        return Ordering::Greater;
    }
    // What is left has a whole part which an Int64 holds ; a fractional part keeps it apart from `left`, whose
    // magnitude is above 2^53.
    #[allow(clippy::cast_possible_truncation)]
    left.cmp(&(right as i64))
}

/// The order of two Decimal128 : NaN below everything and equal to NaN.
#[must_use]
pub fn compare_decimals(left: Dec, right: Dec) -> Ordering {
    let class = |dec: &Dec| -> i8 {
        match dec.kind {
            DecKind::NaN => -3,
            DecKind::Infinity => {
                if dec.negative {
                    -2
                } else {
                    3
                }
            }
            DecKind::Finite { coefficient: 0, .. } => 0,
            DecKind::Finite { .. } => {
                if dec.negative {
                    -1
                } else {
                    1
                }
            }
        }
    };
    let (left_class, right_class) = (class(&left), class(&right));
    if left_class != right_class {
        return left_class.cmp(&right_class);
    }
    match (left.kind, right.kind) {
        (
            DecKind::Finite { coefficient: left_coefficient, exponent: left_exponent },
            DecKind::Finite { coefficient: right_coefficient, exponent: right_exponent },
        ) => {
            let magnitude = compare_magnitudes(left_coefficient, left_exponent, right_coefficient, right_exponent);
            if left.negative { magnitude.reverse() } else { magnitude }
        }
        _ => Ordering::Equal,
    }
}

/// The order of `a × 10^ea` and `b × 10^eb`, both not zero.
fn compare_magnitudes(a: u128, ea: i32, b: u128, eb: i32) -> Ordering {
    let (a_digits, b_digits) = (digit_count(a), digit_count(b));
    // The place of the first digit : a number with a higher one is larger.
    let (a_top, b_top) = (ea + a_digits, eb + b_digits);
    if a_top != b_top {
        return a_top.cmp(&b_top);
    }
    // Same place of the first digit : the digits, made the same length, decide.
    let width = a_digits.max(b_digits);
    let a_scaled = scale_up(a, width - a_digits);
    let b_scaled = scale_up(b, width - b_digits);
    a_scaled.cmp(&b_scaled)
}

/// `value × 10^places`, for a value of at most 34 digits widened to at most 34 digits : fits a u128.
fn scale_up(value: u128, places: i32) -> u128 {
    let mut scaled = value;
    for _ in 0..places {
        scaled = scaled.saturating_mul(10);
    }
    scaled
}

/// How many digits a number has (1 for zero).
fn digit_count(value: u128) -> i32 {
    let mut count = 1;
    let mut rest = value / 10;
    while rest > 0 {
        count += 1;
        rest /= 10;
    }
    count
}

// ───────────────────────────────────────────── Decimal128 ─────────────────────────────────────────────

impl Dec {
    /// Reads a Decimal128.
    #[must_use]
    pub fn of(decimal: &Decimal128) -> Self {
        let bits = u128::from_le_bytes(decimal.bytes());
        let negative = bits >> 127 == 1;
        let combination = (bits >> 122) & 0x1f;
        if combination == 0x1f {
            return Self { negative, kind: DecKind::NaN };
        }
        if combination == 0x1e {
            return Self { negative, kind: DecKind::Infinity };
        }
        let (biased, coefficient) = if (bits >> 125) & 0b11 == 0b11 {
            // The coefficient would start with the bits 100 : above 34 digits, read as zero.
            (((bits >> 111) & 0x3fff) as i32, 0)
        } else {
            (((bits >> 113) & 0x3fff) as i32, bits & ((1_u128 << 113) - 1))
        };
        let coefficient = if coefficient > MAX_COEFFICIENT { 0 } else { coefficient };
        Self { negative, kind: DecKind::Finite { coefficient, exponent: biased - EXPONENT_BIAS } }
    }

    /// The Decimal128 of this value.
    #[must_use]
    pub fn to_decimal128(self) -> Decimal128 {
        let sign = if self.negative { 1_u128 << 127 } else { 0 };
        let bits = match self.kind {
            DecKind::NaN => sign | (0x1f_u128 << 122),
            DecKind::Infinity => sign | (0x1e_u128 << 122),
            DecKind::Finite { coefficient, exponent } => {
                // The value is kept in range by whoever made it ([`Dec::finite`]).
                let biased = u128::try_from((exponent + EXPONENT_BIAS).clamp(0, 0x3fff)).unwrap_or(0);
                sign | (biased << 113) | (coefficient & ((1_u128 << 113) - 1))
            }
        };
        Decimal128::from_bytes(bits.to_le_bytes())
    }

    /// A finite value, rounded to 34 digits (half to even) and brought into the range of the exponent : what is
    /// too large is an infinity, what is too small rounds toward zero.
    #[must_use]
    pub fn finite(negative: bool, coefficient: &Big, exponent: i64) -> Self {
        let (coefficient, exponent) = round_to_digits(coefficient, exponent, DECIMAL_DIGITS);
        Self::in_range(negative, coefficient, exponent)
    }

    /// `coefficient × 10^exponent`, the exponent brought into range.
    fn in_range(negative: bool, mut coefficient: Big, mut exponent: i64) -> Self {
        // An exponent below the smallest : digits are given up (rounded half to even) until it fits.
        if exponent < i64::from(MIN_EXPONENT) {
            let excess = usize::try_from(i64::from(MIN_EXPONENT) - exponent).unwrap_or(usize::MAX);
            coefficient = coefficient.divide_by_power_of_ten_rounded(excess);
            exponent = i64::from(MIN_EXPONENT);
        }
        // An exponent above the largest : zeros are put on the coefficient while it has room ; else an infinity.
        while exponent > i64::from(MAX_EXPONENT) {
            if coefficient.is_zero() {
                exponent = i64::from(MAX_EXPONENT);
                break;
            }
            let widened = coefficient.times_small(10);
            if widened.digit_count() > DECIMAL_DIGITS {
                return Self { negative, kind: DecKind::Infinity };
            }
            coefficient = widened;
            exponent -= 1;
        }
        let coefficient = coefficient.to_u128().unwrap_or(0);
        let exponent = i32::try_from(exponent).unwrap_or(0);
        Self { negative, kind: DecKind::Finite { coefficient, exponent } }
    }

    /// An Int64, exactly.
    #[must_use]
    pub fn of_i64(value: i64) -> Self {
        Self {
            negative: value < 0,
            kind: DecKind::Finite { coefficient: u128::from(value.unsigned_abs()), exponent: 0 },
        }
    }

    /// A Double rounded to 34 significant digits : how MongoDB compares a Double with a Decimal128.
    #[must_use]
    pub fn of_f64_34(value: f64) -> Self {
        Self::of_f64_digits(value, DECIMAL_DIGITS)
    }

    /// A Double rounded to 15 significant digits : how MongoDB's arithmetic of decimals takes a Double
    /// (`Decimal128(double)` rounds to 15 digits by default).
    #[must_use]
    pub fn of_f64_15(value: f64) -> Self {
        Self::of_f64_digits(value, 15)
    }

    fn of_f64_digits(value: f64, digits: usize) -> Self {
        let negative = value.is_sign_negative();
        if value.is_nan() {
            return Self { negative: false, kind: DecKind::NaN };
        }
        if value.is_infinite() {
            return Self { negative, kind: DecKind::Infinity };
        }
        if value == 0.0 {
            return Self { negative, kind: DecKind::Finite { coefficient: 0, exponent: 0 } };
        }
        // `{:.Ne}` rounds correctly to N+1 significant digits.
        let written = format!("{:.*e}", digits - 1, value.abs());
        let (mantissa, exponent) = written.split_once('e').unwrap_or((&written, "0"));
        let exponent: i64 = exponent.parse().unwrap_or(0);
        let digits_text: String = mantissa.chars().filter(char::is_ascii_digit).collect();
        let places = i64::try_from(digits_text.len()).unwrap_or(0) - 1;
        let mut coefficient: u128 = digits_text.parse().unwrap_or(0);
        let mut exponent = exponent - places;
        // The trailing zeros are not digits of the Double.
        while coefficient != 0 && coefficient % 10 == 0 {
            coefficient /= 10;
            exponent += 1;
        }
        Self::in_range(negative, Big::of(coefficient), exponent)
    }

    /// The nearest Double.
    #[must_use]
    pub fn to_f64(self) -> f64 {
        match self.kind {
            DecKind::NaN => f64::NAN,
            DecKind::Infinity => {
                if self.negative {
                    f64::NEG_INFINITY
                } else {
                    f64::INFINITY
                }
            }
            DecKind::Finite { coefficient, exponent } => {
                let text = format!("{}{coefficient}e{exponent}", if self.negative { "-" } else { "" });
                text.parse().unwrap_or(0.0)
            }
        }
    }

    /// Whether the value has no fractional part.
    #[must_use]
    pub fn is_integral(self) -> bool {
        match self.kind {
            DecKind::Finite { coefficient, exponent } => {
                if exponent >= 0 || coefficient == 0 {
                    return true;
                }
                let mut rest = coefficient;
                for _ in 0..(-exponent) {
                    if rest % 10 != 0 {
                        return false;
                    }
                    rest /= 10;
                    if rest == 0 {
                        return true;
                    }
                }
                true
            }
            _ => false,
        }
    }

    /// The value cut toward zero to an Int64 ; `None` for NaN, an infinity, or what does not fit.
    #[must_use]
    pub fn truncated_i64(self) -> Option<i64> {
        let DecKind::Finite { coefficient, exponent } = self.kind else { return None };
        let mut whole = coefficient;
        if exponent < 0 {
            for _ in 0..(-exponent) {
                whole /= 10;
                if whole == 0 {
                    break;
                }
            }
        } else {
            for _ in 0..exponent {
                whole = whole.checked_mul(10)?;
                if whole > u128::from(u64::MAX) {
                    return None;
                }
            }
        }
        let magnitude = i128::try_from(whole).ok()?;
        let signed = if self.negative { -magnitude } else { magnitude };
        i64::try_from(signed).ok()
    }

    /// The coefficient as a [`Big`] and the exponent, for a finite value.
    fn parts(self) -> Option<(Big, i64)> {
        match self.kind {
            DecKind::Finite { coefficient, exponent } => Some((Big::of(coefficient), i64::from(exponent))),
            _ => None,
        }
    }

    fn nan() -> Self {
        Self { negative: false, kind: DecKind::NaN }
    }

    fn infinity(negative: bool) -> Self {
        Self { negative, kind: DecKind::Infinity }
    }

    /// `self + other`, exact then rounded to 34 digits.
    #[must_use]
    pub fn plus(self, other: Self) -> Self {
        match (self.kind, other.kind) {
            (DecKind::NaN, _) | (_, DecKind::NaN) => Self::nan(),
            (DecKind::Infinity, DecKind::Infinity) => {
                if self.negative == other.negative {
                    self
                } else {
                    Self::nan()
                }
            }
            (DecKind::Infinity, _) => self,
            (_, DecKind::Infinity) => other,
            _ => {
                let (Some((a, ea)), Some((b, eb))) = (self.parts(), other.parts()) else { return Self::nan() };
                let exponent = ea.min(eb);
                let a = a.times_power_of_ten(usize::try_from(ea - exponent).unwrap_or(0));
                let b = b.times_power_of_ten(usize::try_from(eb - exponent).unwrap_or(0));
                if self.negative == other.negative {
                    return Self::finite(self.negative, &a.plus(&b), exponent);
                }
                match a.compare(&b) {
                    // The sign of an exact zero of a sum of opposite signs is positive (rounding to nearest).
                    Ordering::Equal => Self::finite(false, &Big::zero(), exponent),
                    Ordering::Greater => Self::finite(self.negative, &a.minus(&b), exponent),
                    Ordering::Less => Self::finite(other.negative, &b.minus(&a), exponent),
                }
            }
        }
    }

    /// `self - other`.
    #[must_use]
    pub fn subtract(self, other: Self) -> Self {
        let negated = Self { negative: !other.negative, ..other };
        self.plus(if other.kind == DecKind::NaN { other } else { negated })
    }

    /// `self × other`, exact then rounded to 34 digits.
    #[must_use]
    pub fn multiply(self, other: Self) -> Self {
        let negative = self.negative != other.negative;
        match (self.kind, other.kind) {
            (DecKind::NaN, _) | (_, DecKind::NaN) => Self::nan(),
            (DecKind::Infinity, DecKind::Finite { coefficient: 0, .. })
            | (DecKind::Finite { coefficient: 0, .. }, DecKind::Infinity) => Self::nan(),
            (DecKind::Infinity, _) | (_, DecKind::Infinity) => Self::infinity(negative),
            _ => {
                let (Some((a, ea)), Some((b, eb))) = (self.parts(), other.parts()) else { return Self::nan() };
                Self::finite(negative, &a.times(&b), ea + eb)
            }
        }
    }

    /// `self ÷ other` ; `None` for a division by zero (which MongoDB refuses before it divides).
    #[must_use]
    pub fn divide(self, other: Self) -> Option<Self> {
        let negative = self.negative != other.negative;
        Some(match (self.kind, other.kind) {
            (DecKind::NaN, _) | (_, DecKind::NaN) => Self::nan(),
            (DecKind::Infinity, DecKind::Infinity) => Self::nan(),
            (DecKind::Infinity, _) => Self::infinity(negative),
            (_, DecKind::Infinity) => Self::finite(negative, &Big::zero(), 0),
            (_, DecKind::Finite { coefficient: 0, .. }) => return None,
            _ => {
                let (Some((a, ea)), Some((b, eb))) = (self.parts(), other.parts()) else { return Some(Self::nan()) };
                let preferred = ea - eb;
                if a.is_zero() {
                    return Some(Self::finite(negative, &Big::zero(), preferred));
                }
                // Enough digits for 34 of them and a rounding digit, whatever the coefficients are.
                let shift = DECIMAL_DIGITS + 2 + b.digit_count();
                let scaled = a.times_power_of_ten(shift);
                let (mut quotient, remainder) = scaled.divide(&b);
                let mut exponent = preferred - i64::try_from(shift).unwrap_or(0);
                if remainder.is_zero() {
                    // Exact : the zeros at the end go, down to the exponent IEEE 754 prefers.
                    while exponent < preferred && !quotient.is_zero() && quotient.last_digit() == 0 {
                        quotient = quotient.divide_small(10).0;
                        exponent += 1;
                    }
                    Self::finite(negative, &quotient, exponent)
                } else {
                    // Inexact : a digit 1 past the end stands for the remainder, so rounding never sees a tie
                    // which is not one.
                    quotient = quotient.times_small(10).plus(&Big::of(1));
                    exponent -= 1;
                    Self::finite(negative, &quotient, exponent)
                }
            }
        })
    }
}

/// `coefficient × 10^exponent` rounded half to even to at most `digits` significant digits.
fn round_to_digits(coefficient: &Big, exponent: i64, digits: usize) -> (Big, i64) {
    let count = coefficient.digit_count();
    if count <= digits {
        return (coefficient.clone(), exponent);
    }
    let excess = count - digits;
    let rounded = coefficient.divide_by_power_of_ten_rounded(excess);
    let exponent = exponent + i64::try_from(excess).unwrap_or(0);
    // A carry may give one digit more (999… rounded up).
    if rounded.digit_count() > digits {
        return (rounded.divide_small(10).0, exponent + 1);
    }
    (rounded, exponent)
}

// ───────────────────────────────────────────── whole numbers of any size ─────────────────────────────────────────────

/// A whole number of any size, in limbs of base 10^9 from the lowest : the coefficients of the arithmetic of
/// Decimal128, which do not fit a u128 before they are rounded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Big {
    limbs: Vec<u32>,
}

const LIMB: u64 = 1_000_000_000;

impl Big {
    /// Zero.
    #[must_use]
    pub fn zero() -> Self {
        Self { limbs: Vec::new() }
    }

    /// A u128.
    #[must_use]
    pub fn of(value: u128) -> Self {
        let mut limbs = Vec::new();
        let mut rest = value;
        while rest > 0 {
            limbs.push(u32::try_from(rest % u128::from(LIMB)).unwrap_or(0));
            rest /= u128::from(LIMB);
        }
        Self { limbs }
    }

    fn trimmed(mut self) -> Self {
        while self.limbs.last() == Some(&0) {
            self.limbs.pop();
        }
        self
    }

    /// Whether it is zero.
    #[must_use]
    pub fn is_zero(&self) -> bool {
        self.limbs.is_empty()
    }

    /// The value as a u128, when it fits.
    #[must_use]
    pub fn to_u128(&self) -> Option<u128> {
        let mut value: u128 = 0;
        for limb in self.limbs.iter().rev() {
            value = value.checked_mul(u128::from(LIMB))?.checked_add(u128::from(*limb))?;
        }
        Some(value)
    }

    /// How many digits it has (1 for zero).
    #[must_use]
    pub fn digit_count(&self) -> usize {
        let Some(top) = self.limbs.last() else { return 1 };
        let mut count = (self.limbs.len() - 1) * 9;
        let mut rest = *top;
        while rest > 0 {
            count += 1;
            rest /= 10;
        }
        count
    }

    /// The last digit.
    #[must_use]
    pub fn last_digit(&self) -> u32 {
        self.limbs.first().map_or(0, |limb| limb % 10)
    }

    /// The order of two numbers.
    #[must_use]
    pub fn compare(&self, other: &Self) -> Ordering {
        self.limbs.len().cmp(&other.limbs.len()).then_with(|| self.limbs.iter().rev().cmp(other.limbs.iter().rev()))
    }

    /// `self + other`.
    #[must_use]
    pub fn plus(&self, other: &Self) -> Self {
        let mut limbs = Vec::with_capacity(self.limbs.len().max(other.limbs.len()) + 1);
        let mut carry = 0_u64;
        for at in 0..self.limbs.len().max(other.limbs.len()) {
            let sum =
                u64::from(*self.limbs.get(at).unwrap_or(&0)) + u64::from(*other.limbs.get(at).unwrap_or(&0)) + carry;
            limbs.push(u32::try_from(sum % LIMB).unwrap_or(0));
            carry = sum / LIMB;
        }
        if carry > 0 {
            limbs.push(u32::try_from(carry).unwrap_or(0));
        }
        Self { limbs }.trimmed()
    }

    /// `self - other`, for `self >= other`.
    #[must_use]
    pub fn minus(&self, other: &Self) -> Self {
        let mut limbs = Vec::with_capacity(self.limbs.len());
        let mut borrow = 0_i64;
        for (at, limb) in self.limbs.iter().enumerate() {
            let mut difference = i64::from(*limb) - i64::from(*other.limbs.get(at).unwrap_or(&0)) - borrow;
            borrow = 0;
            if difference < 0 {
                difference += i64::try_from(LIMB).unwrap_or(0);
                borrow = 1;
            }
            limbs.push(u32::try_from(difference).unwrap_or(0));
        }
        Self { limbs }.trimmed()
    }

    /// `self × small`.
    #[must_use]
    pub fn times_small(&self, small: u32) -> Self {
        let mut limbs = Vec::with_capacity(self.limbs.len() + 1);
        let mut carry = 0_u64;
        for limb in &self.limbs {
            let product = u64::from(*limb) * u64::from(small) + carry;
            limbs.push(u32::try_from(product % LIMB).unwrap_or(0));
            carry = product / LIMB;
        }
        while carry > 0 {
            limbs.push(u32::try_from(carry % LIMB).unwrap_or(0));
            carry /= LIMB;
        }
        Self { limbs }.trimmed()
    }

    /// `self × other`.
    #[must_use]
    pub fn times(&self, other: &Self) -> Self {
        if self.is_zero() || other.is_zero() {
            return Self::zero();
        }
        let mut wide = vec![0_u64; self.limbs.len() + other.limbs.len() + 1];
        for (i, left) in self.limbs.iter().enumerate() {
            let mut carry = 0_u64;
            for (j, right) in other.limbs.iter().enumerate() {
                let current = wide[i + j] + u64::from(*left) * u64::from(*right) + carry;
                wide[i + j] = current % LIMB;
                carry = current / LIMB;
            }
            let mut at = i + other.limbs.len();
            while carry > 0 {
                let current = wide[at] + carry;
                wide[at] = current % LIMB;
                carry = current / LIMB;
                at += 1;
            }
        }
        Self { limbs: wide.into_iter().map(|limb| u32::try_from(limb).unwrap_or(0)).collect() }.trimmed()
    }

    /// `self × 10^places`.
    #[must_use]
    pub fn times_power_of_ten(&self, places: usize) -> Self {
        let mut result = self.clone();
        // Whole limbs first, then what is left.
        let whole = places / 9;
        if !result.is_zero() && whole > 0 {
            let mut limbs = vec![0_u32; whole];
            limbs.extend_from_slice(&result.limbs);
            result = Self { limbs };
        }
        for _ in 0..(places % 9) {
            result = result.times_small(10);
        }
        result
    }

    /// `self ÷ small` and its remainder.
    #[must_use]
    pub fn divide_small(&self, small: u32) -> (Self, u32) {
        let mut limbs = vec![0_u32; self.limbs.len()];
        let mut remainder = 0_u64;
        for at in (0..self.limbs.len()).rev() {
            let current = remainder * LIMB + u64::from(self.limbs[at]);
            limbs[at] = u32::try_from(current / u64::from(small)).unwrap_or(0);
            remainder = current % u64::from(small);
        }
        (Self { limbs }.trimmed(), u32::try_from(remainder).unwrap_or(0))
    }

    /// `self ÷ other` and its remainder (long division in base 10, digit by digit : the numbers here are small).
    #[must_use]
    pub fn divide(&self, other: &Self) -> (Self, Self) {
        let mut quotient = Self::zero();
        let mut remainder = Self::zero();
        for digit in self.digits() {
            remainder = remainder.times_small(10).plus(&Self::of(u128::from(digit)));
            let mut count = 0_u32;
            while remainder.compare(other) != Ordering::Less {
                remainder = remainder.minus(other);
                count += 1;
            }
            quotient = quotient.times_small(10).plus(&Self::of(u128::from(count)));
        }
        (quotient, remainder)
    }

    /// The digits, from the first.
    #[must_use]
    pub fn digits(&self) -> Vec<u8> {
        if self.is_zero() {
            return vec![0];
        }
        let mut text = String::new();
        for (at, limb) in self.limbs.iter().rev().enumerate() {
            if at == 0 {
                text.push_str(&limb.to_string());
            } else {
                text.push_str(&format!("{limb:09}"));
            }
        }
        text.bytes().map(|byte| byte - b'0').collect()
    }

    /// `self ÷ 10^places`, rounded half to even.
    #[must_use]
    pub fn divide_by_power_of_ten_rounded(&self, places: usize) -> Self {
        if places == 0 {
            return self.clone();
        }
        let digits = self.digits();
        if places > digits.len() {
            return Self::zero();
        }
        let keep = digits.len() - places;
        let mut kept = Self::zero();
        for digit in &digits[..keep] {
            kept = kept.times_small(10).plus(&Self::of(u128::from(*digit)));
        }
        let first_dropped = digits[keep];
        let rest_dropped = digits[keep + 1..].iter().any(|digit| *digit != 0);
        let up = match first_dropped.cmp(&5) {
            Ordering::Greater => true,
            Ordering::Less => false,
            Ordering::Equal => rest_dropped || kept.last_digit() % 2 == 1,
        };
        if up { kept.plus(&Self::of(1)) } else { kept }
    }
}

// ───────────────────────────────────────────── arithmetic ─────────────────────────────────────────────

/// How a sum of two Int64 which overflows ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overflow {
    /// As the update operators (`SafeNum`) : an error.
    Fails,
    /// As the expressions : the sum is made of Doubles.
    Widens,
}

/// `left + right` with the types MongoDB gives the sum ; `None` when it overflows and `overflow` says it fails.
#[must_use]
pub fn add(left: Number, right: Number, overflow: Overflow) -> Option<Number> {
    combine(left, right, overflow, i32::checked_add, i64::checked_add, |a, b| a + b, Dec::plus)
}

/// `left - right`.
#[must_use]
pub fn subtract(left: Number, right: Number, overflow: Overflow) -> Option<Number> {
    combine(left, right, overflow, i32::checked_sub, i64::checked_sub, |a, b| a - b, Dec::subtract)
}

/// `left × right`.
#[must_use]
pub fn multiply(left: Number, right: Number, overflow: Overflow) -> Option<Number> {
    combine(left, right, overflow, i32::checked_mul, i64::checked_mul, |a, b| a * b, Dec::multiply)
}

#[allow(clippy::too_many_arguments)]
fn combine(
    left: Number,
    right: Number,
    overflow: Overflow,
    int: fn(i32, i32) -> Option<i32>,
    long: fn(i64, i64) -> Option<i64>,
    double: fn(f64, f64) -> f64,
    decimal: fn(Dec, Dec) -> Dec,
) -> Option<Number> {
    let rank = left.rank().max(right.rank());
    match rank {
        0 => {
            let (Number::Int(a), Number::Int(b)) = (left, right) else { return None };
            Some(match int(a, b) {
                Some(result) => Number::Int(result),
                // Two Int32 always fit an Int64.
                None => Number::Long(long(i64::from(a), i64::from(b))?),
            })
        }
        1 => {
            let (a, b) = (left.truncated_long()?, right.truncated_long()?);
            match long(a, b) {
                Some(result) => Some(Number::Long(result)),
                None => match overflow {
                    Overflow::Fails => None,
                    Overflow::Widens => Some(Number::Double(double(left.to_f64(), right.to_f64()))),
                },
            }
        }
        2 => Some(Number::Double(double(left.to_f64(), right.to_f64()))),
        _ => Some(Number::Decimal(decimal(decimal_operand(left), decimal_operand(right)))),
    }
}

/// A number taken into the arithmetic of decimals : a Double with 15 digits, as MongoDB's `coerceToDecimal`.
fn decimal_operand(number: Number) -> Dec {
    match number {
        Number::Double(value) => Dec::of_f64_15(value),
        other => other.to_dec(),
    }
}

/// `left ÷ right` as the expression `$divide` : a Double, or a Decimal128 when one of them is one. MongoDB refuses a
/// division by zero.
///
/// # Errors
///
/// A division by zero (2, BadValue).
pub fn divide(left: Number, right: Number) -> Result<Number> {
    if right.is_zero() {
        return Err(Error::bad_value("can't $divide by zero"));
    }
    if matches!(left, Number::Decimal(_)) || matches!(right, Number::Decimal(_)) {
        let quotient = decimal_operand(left)
            .divide(decimal_operand(right))
            .ok_or_else(|| Error::bad_value("can't $divide by zero"))?;
        return Ok(Number::Decimal(quotient));
    }
    Ok(Number::Double(left.to_f64() / right.to_f64()))
}

/// `left mod right` as the expression `$mod`.
///
/// # Errors
///
/// A modulo by zero (16610).
pub fn modulo(left: Number, right: Number) -> Result<Number> {
    if right.is_zero() {
        return Err(Error::location(16610, "can't $mod by zero"));
    }
    if matches!(left, Number::Decimal(_)) || matches!(right, Number::Decimal(_)) {
        let (a, b) = (decimal_operand(left), decimal_operand(right));
        // a - b × trunc(a ÷ b)
        let quotient = a.divide(b).ok_or_else(|| Error::location(16610, "can't $mod by zero"))?;
        let whole = truncate_dec(quotient);
        return Ok(Number::Decimal(a.subtract(b.multiply(whole))));
    }
    let right_whole = right.is_integral();
    if matches!(left, Number::Double(_)) || (matches!(right, Number::Double(_)) && !right_whole) {
        let (a, b) = (left.to_f64(), right.to_f64());
        return Ok(Number::Double(a % b));
    }
    if matches!(left, Number::Long(_)) || matches!(right, Number::Long(_)) {
        let (a, b) = (left.truncated_long().unwrap_or(0), right.truncated_long().unwrap_or(1));
        // i64::MIN % -1 overflows : its remainder is 0.
        return Ok(Number::Long(if b == -1 { 0 } else { a % b }));
    }
    let a = i32::try_from(left.truncated_long().unwrap_or(0)).unwrap_or(0);
    let b = i32::try_from(right.truncated_long().unwrap_or(1)).unwrap_or(1);
    Ok(Number::Int(if b == -1 { 0 } else { a % b }))
}

/// A decimal cut toward zero.
fn truncate_dec(value: Dec) -> Dec {
    match value.kind {
        DecKind::Finite { coefficient, exponent } if exponent < 0 => {
            let mut whole = coefficient;
            for _ in 0..(-exponent) {
                whole /= 10;
                if whole == 0 {
                    break;
                }
            }
            Dec { negative: value.negative, kind: DecKind::Finite { coefficient: whole, exponent: 0 } }
        }
        _ => value,
    }
}

/// The narrowest of Int32 and Int64 a whole number fits : `Value::createIntOrLong`.
#[must_use]
pub fn int_or_long(value: i64) -> Number {
    match i32::try_from(value) {
        Ok(narrow) => Number::Int(narrow),
        Err(_) => Number::Long(value),
    }
}

// ───────────────────────────────────────────── sums ─────────────────────────────────────────────

/// MongoDB's `DoubleDoubleSummation` : a sum of Doubles kept as a pair (the sum and its rounding error, TwoSum),
/// and of Int64 values split in two exact Doubles, so that a sum of many values is the exact sum rounded once.
/// `$sum`, `$avg` and `$add` add this way.
#[derive(Debug, Clone, Copy, Default)]
pub struct DoubleDouble {
    sum: f64,
    addend: f64,
    /// The sum of the values which are NaN or infinite.
    special: f64,
}

impl DoubleDouble {
    /// Adds a Double.
    pub fn add_double(&mut self, value: f64) {
        if !value.is_finite() {
            self.special += value;
            return;
        }
        let sum = self.sum + value;
        let value_part = sum - self.sum;
        let sum_part = sum - value_part;
        let error = (self.sum - sum_part) + (value - value_part);
        self.sum = sum;
        self.addend += error;
    }

    /// Adds an Int64, exactly : its high and low 32 bits as two Doubles.
    pub fn add_long(&mut self, value: i64) {
        let high = value / (1_i64 << 32) * (1_i64 << 32);
        let low = value - high;
        #[allow(clippy::cast_precision_loss)]
        {
            self.add_double(low as f64);
            self.add_double(high as f64);
        }
    }

    /// The sum as a Double.
    #[must_use]
    pub fn double(&self) -> f64 {
        if self.special.is_nan() || self.special.is_infinite() {
            return self.special;
        }
        self.sum + self.addend
    }

    /// The sum as an Int64, when it is a whole number which fits.
    #[must_use]
    pub fn long(&self) -> Option<i64> {
        if self.special.is_nan() || self.special.is_infinite() || !self.sum.is_finite() {
            return None;
        }
        // Both parts are whole when only whole numbers were added ; their exact sum is taken in 128 bits (the sum
        // of `i64::MAX` alone is the Double 2^63 and an addend of -1).
        let (sum, addend) = (self.sum.round(), self.addend.round());
        let bound = 1.7e38_f64;
        if sum.abs() > bound || addend.abs() > bound {
            return None;
        }
        #[allow(clippy::cast_possible_truncation)]
        let total = (sum as i128) + (addend as i128);
        i64::try_from(total).ok()
    }

    /// The sum as a Decimal128 : each part with 34 digits.
    #[must_use]
    pub fn decimal(&self) -> Dec {
        if self.special.is_nan() || self.special.is_infinite() {
            return Dec::of_f64_34(self.special);
        }
        let zero = Dec::of_i64(0);
        if self.sum == 0.0 {
            return zero;
        }
        zero.plus(Dec::of_f64_34(self.sum)).plus(Dec::of_f64_34(self.addend))
    }
}

/// MongoDB's sum of numbers (`$sum`, `$avg`, `$add`) : the widest type seen, Int32 and Int64 and Double values
/// added as a [`DoubleDouble`], Decimal128 values apart.
#[derive(Debug, Clone, Copy)]
pub struct Sum {
    /// The widest type of the values : 0 Int32, 1 Int64, 2 Double, 3 Decimal128.
    widest: u8,
    plain: DoubleDouble,
    decimal: Dec,
    /// How the Doubles join a Decimal128 sum : with 34 digits (`$sum`, `$avg`) or 15 (`$add`, `coerceToDecimal`).
    digits_34: bool,
}

impl Sum {
    /// An empty sum : `$sum` and `$avg` (`digits_34`), or `$add`.
    #[must_use]
    pub fn new(digits_34: bool) -> Self {
        Self { widest: 0, plain: DoubleDouble::default(), decimal: Dec::of_i64(0), digits_34 }
    }

    /// Adds a number.
    pub fn add(&mut self, number: Number) {
        let rank = number.rank();
        let was_decimal = self.widest == 3;
        self.widest = self.widest.max(rank);
        match number {
            Number::Decimal(value) => {
                if !was_decimal && !self.digits_34 {
                    self.decimal = self.plain.decimal();
                }
                self.decimal = self.decimal.plus(value);
            }
            other if self.widest == 3 && !self.digits_34 => {
                // `$add` : once a Decimal128 is seen, every number joins the decimal sum.
                let operand = match other {
                    Number::Double(value) => Dec::of_f64_15(value),
                    _ => other.to_dec(),
                };
                if !was_decimal {
                    self.decimal = self.plain.decimal();
                }
                self.decimal = self.decimal.plus(operand);
            }
            Number::Int(value) => self.plain.add_long(i64::from(value)),
            Number::Long(value) => self.plain.add_long(value),
            Number::Double(value) => self.plain.add_double(value),
        }
    }

    /// The sum, of the narrowest type which holds it.
    #[must_use]
    pub fn total(&self) -> Number {
        match self.widest {
            0 | 1 => match self.plain.long() {
                Some(value) if self.widest == 0 => int_or_long(value),
                Some(value) => Number::Long(value),
                None => Number::Double(self.plain.double()),
            },
            2 => Number::Double(self.plain.double()),
            _ => {
                if self.digits_34 {
                    Number::Decimal(self.plain.decimal().plus(self.decimal))
                } else {
                    Number::Decimal(self.decimal)
                }
            }
        }
    }

    /// Whether a Decimal128 was added.
    #[must_use]
    pub fn has_decimal(&self) -> bool {
        self.widest == 3
    }

    /// The sum as a Decimal128, for an average : the Decimal128 values, then the others with 34 digits
    /// (`AccumulatorAvg::_getDecimalTotal`).
    #[must_use]
    pub fn decimal_total(&self) -> Dec {
        self.decimal.plus(self.plain.decimal())
    }

    /// The sum as a Double (for an average).
    #[must_use]
    pub fn double_total(&self) -> f64 {
        self.plain.double()
    }

    /// The sum of an Int64 sum which did not overflow, as `$add` gives a date.
    #[must_use]
    pub fn long_total(&self) -> Option<i64> {
        if self.widest == 3 {
            return self.decimal.truncated_i64();
        }
        match self.plain.long() {
            Some(value) => Some(value),
            None => {
                let value = self.plain.double();
                if value.is_finite() { f64_to_i64(value.round()) } else { None }
            }
        }
    }
}

// ───────────────────────────────────────────── the digits of a number, for keys ─────────────────────────────────────────────

/// A number as a key of an index sorts : its class, and for a finite number which is no zero the place of its
/// first digit and its significant digits. Two numbers MongoDB holds equal have the same digits, whatever their
/// types.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Digits {
    /// NaN, -∞, below zero, zero, above zero, +∞.
    pub class: DigitsClass,
    /// The value is `0.d1d2… × 10^point`.
    pub point: i64,
    /// The significant digits (no zero first or last), each from 0 to 9.
    pub digits: Vec<u8>,
}

/// The class of a number, in its order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DigitsClass {
    /// Not a number : below every number.
    NaN,
    /// -∞.
    NegativeInfinity,
    /// Below zero.
    Negative,
    /// Zero, of any sign and type.
    Zero,
    /// Above zero.
    Positive,
    /// +∞.
    PositiveInfinity,
}

impl Digits {
    /// The digits of a number. A Double is taken rounded to 34 digits, which keeps it apart from every other
    /// Double and puts it where MongoDB puts it among Int64 and Decimal128 values.
    #[must_use]
    pub fn of(number: Number) -> Self {
        let dec = match number {
            Number::Int(value) => Dec::of_i64(i64::from(value)),
            Number::Long(value) => Dec::of_i64(value),
            Number::Double(value) => Dec::of_f64_34(value),
            Number::Decimal(value) => value,
        };
        let class = match dec.kind {
            DecKind::NaN => DigitsClass::NaN,
            DecKind::Infinity => {
                if dec.negative {
                    DigitsClass::NegativeInfinity
                } else {
                    DigitsClass::PositiveInfinity
                }
            }
            DecKind::Finite { coefficient: 0, .. } => DigitsClass::Zero,
            DecKind::Finite { .. } => {
                if dec.negative {
                    DigitsClass::Negative
                } else {
                    DigitsClass::Positive
                }
            }
        };
        let DecKind::Finite { coefficient, exponent } = dec.kind else {
            return Self { class, point: 0, digits: Vec::new() };
        };
        if coefficient == 0 {
            return Self { class, point: 0, digits: Vec::new() };
        }
        let text = coefficient.to_string();
        let trimmed = text.trim_end_matches('0');
        let digits: Vec<u8> = trimmed.bytes().map(|byte| byte - b'0').collect();
        let point = i64::from(exponent) + i64::try_from(text.len()).unwrap_or(0);
        Self { class, point, digits }
    }
}

#[cfg(test)]
#[allow(clippy::needless_pass_by_value, clippy::redundant_clone)]
mod tests {
    use super::*;

    fn dec(text: &str) -> Dec {
        Dec::of(&text.parse::<Decimal128>().expect("a decimal"))
    }

    fn shown(value: Dec) -> String {
        value.to_decimal128().to_string()
    }

    #[test]
    fn numbers_of_every_type_compare_by_their_value() {
        use Number::{Decimal, Double, Int, Long};
        assert_eq!(compare(Int(1), Double(1.0)), Ordering::Equal);
        assert_eq!(compare(Long(1), Int(1)), Ordering::Equal);
        assert_eq!(compare(Int(1), Double(1.5)), Ordering::Less);
        assert_eq!(compare(Double(f64::NAN), Int(i32::MIN)), Ordering::Less);
        assert_eq!(compare(Double(f64::NAN), Double(f64::NAN)), Ordering::Equal);
        assert_eq!(compare(Double(-0.0), Int(0)), Ordering::Equal);
        assert_eq!(compare(Double(f64::NEG_INFINITY), Long(i64::MIN)), Ordering::Less);
        assert_eq!(compare(Double(f64::INFINITY), Long(i64::MAX)), Ordering::Greater);
        // 2^53 + 1 is no Double : the Int64 is above the Double 2^53.
        assert_eq!(compare(Long((1 << 53) + 1), Double(9_007_199_254_740_992.0)), Ordering::Greater);
        assert_eq!(compare(Long(i64::MAX), Double(9_223_372_036_854_775_807.0)), Ordering::Less);
        assert_eq!(compare(Decimal(dec("1.0")), Int(1)), Ordering::Equal);
        assert_eq!(compare(Decimal(dec("0.1")), Double(0.1)), Ordering::Less, "0.1 as a Double is a bit above 0.1");
        assert_eq!(
            compare(Decimal(dec("0.1000000000000000055511151231257827")), Double(0.1)),
            Ordering::Equal,
            "a Double is compared with a Decimal128 rounded to 34 digits"
        );
        assert_eq!(compare(Decimal(dec("NaN")), Double(f64::NAN)), Ordering::Equal);
        assert_eq!(compare(Decimal(dec("-Infinity")), Double(f64::NEG_INFINITY)), Ordering::Equal);
        assert_eq!(compare(Decimal(dec("1E+400")), Double(f64::MAX)), Ordering::Greater);
        assert_eq!(compare(Decimal(dec("-5")), Decimal(dec("-4.99"))), Ordering::Less);
    }

    #[test]
    fn a_decimal_is_read_and_written_back_as_it_was() {
        for text in [
            "0",
            "-0",
            "1",
            "-1.5",
            "0.001",
            "1E+3",
            "1.23E-100",
            "NaN",
            "Infinity",
            "-Infinity",
            "9999999999999999999999999999999999",
        ] {
            let decimal: Decimal128 = text.parse().expect("a decimal");
            assert_eq!(Dec::of(&decimal).to_decimal128(), decimal, "{text}");
            assert_eq!(shown(Dec::of(&decimal)), decimal.to_string(), "{text}");
        }
    }

    #[test]
    fn decimals_are_added_multiplied_and_divided_as_mongodb_s_library_does() {
        assert_eq!(shown(dec("1.10").plus(dec("2.205"))), "3.305");
        assert_eq!(shown(dec("1").subtract(dec("1"))), "0");
        assert_eq!(shown(dec("1.5").multiply(dec("2"))), "3.0");
        assert_eq!(shown(dec("1").divide(dec("4")).expect("divided")), "0.25");
        assert_eq!(shown(dec("10").divide(dec("2")).expect("divided")), "5");
        assert_eq!(shown(dec("1").divide(dec("3")).expect("divided")), "0.3333333333333333333333333333333333");
        assert_eq!(shown(dec("2").divide(dec("3")).expect("divided")), "0.6666666666666666666666666666666667");
        assert_eq!(dec("1").divide(dec("0")), None);
        assert_eq!(
            shown(dec("9999999999999999999999999999999999").plus(dec("1"))),
            "1.000000000000000000000000000000000E+34"
        );
        assert_eq!(shown(dec("Infinity").plus(dec("-Infinity"))), "NaN");
    }

    #[test]
    fn the_arithmetic_of_updates_and_of_expressions_widens_as_mongodb() {
        use Number::{Double, Int, Long};
        assert_eq!(add(Int(1), Int(2), Overflow::Fails), Some(Int(3)));
        assert_eq!(add(Int(i32::MAX), Int(1), Overflow::Fails), Some(Long(i64::from(i32::MAX) + 1)));
        assert_eq!(add(Long(i64::MAX), Int(1), Overflow::Fails), None);
        assert_eq!(add(Long(i64::MAX), Int(1), Overflow::Widens), Some(Double(9_223_372_036_854_775_808.0)));
        assert_eq!(add(Int(1), Double(0.5), Overflow::Fails), Some(Double(1.5)));
        assert_eq!(multiply(Int(70_000), Int(70_000), Overflow::Fails), Some(Long(4_900_000_000)));
        assert_eq!(subtract(Long(5), Int(7), Overflow::Fails), Some(Long(-2)));
        assert_eq!(divide(Int(1), Int(2)), Ok(Double(0.5)));
        assert_eq!(divide(Int(1), Double(0.0)).map_err(|error| error.code()), Err(Some(2)));
        assert_eq!(modulo(Int(7), Int(3)), Ok(Int(1)));
        assert_eq!(modulo(Int(7), Double(2.0)), Ok(Int(1)), "a whole Double divisor keeps the type of an Int32");
        assert_eq!(modulo(Double(7.5), Int(2)), Ok(Double(1.5)));
        assert_eq!(modulo(Long(-7), Int(3)), Ok(Long(-1)));
        assert_eq!(modulo(Int(1), Int(0)).map_err(|error| error.code()), Err(Some(16610)));
    }

    #[test]
    fn the_digits_of_a_number_are_the_same_for_every_type_of_the_same_value() {
        let one = Digits::of(Number::Int(1));
        assert_eq!(one, Digits::of(Number::Double(1.0)));
        assert_eq!(one, Digits::of(Number::Long(1)));
        assert_eq!(one, Digits::of(Number::Decimal(dec("1.000"))));
        assert_eq!(one.digits, vec![1]);
        assert_eq!(one.point, 1);
        assert_eq!(Digits::of(Number::Int(120)).digits, vec![1, 2]);
        assert_eq!(Digits::of(Number::Int(120)).point, 3);
        assert_eq!(Digits::of(Number::Double(0.05)).point, -1);
        assert_eq!(Digits::of(Number::Double(-0.0)).class, DigitsClass::Zero);
        assert_ne!(Digits::of(Number::Double(0.1)), Digits::of(Number::Decimal(dec("0.1"))));
    }

    #[test]
    fn whole_numbers_of_any_size_are_counted_exactly() {
        let big = Big::of(u128::MAX).times(&Big::of(u128::MAX));
        assert_eq!(big.digit_count(), 78);
        let (quotient, remainder) = big.divide(&Big::of(u128::MAX));
        assert_eq!(quotient.to_u128(), Some(u128::MAX));
        assert!(remainder.is_zero());
        assert_eq!(Big::of(12_345).divide_by_power_of_ten_rounded(1).to_u128(), Some(1_234));
        assert_eq!(Big::of(12_355).divide_by_power_of_ten_rounded(1).to_u128(), Some(1_236));
        assert_eq!(Big::of(12_345).divide_by_power_of_ten_rounded(2).to_u128(), Some(123));
        assert_eq!(Big::of(125).divide_by_power_of_ten_rounded(1).to_u128(), Some(12), "half to even");
        assert_eq!(Big::of(135).divide_by_power_of_ten_rounded(1).to_u128(), Some(14), "half to even");
        assert_eq!(Big::of(7).times_power_of_ten(20).digit_count(), 21);
    }
}
