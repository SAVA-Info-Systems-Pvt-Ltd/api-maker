//! Numbers picked by chance, the way JavaScript picks them : the names and keys the Node.js backend makes with
//! `Math.random()` look the same here.

/// `Math.random()` : a number from 0 up to 1, with the 53 bits of a double.
#[must_use]
pub fn math_random() -> f64 {
    let mut bytes = [0_u8; 8];
    if getrandom::fill(&mut bytes).is_err() {
        bytes.copy_from_slice(&bson::oid::ObjectId::new().bytes()[4..]);
    }
    #[expect(clippy::cast_precision_loss, reason = "53 bits, as Math.random gives")]
    let chance = (u64::from_le_bytes(bytes) >> 11) as f64 / (1_u64 << 53) as f64;
    chance
}

/// `Math.random().toString().substring(from)` : `2` gives the digits after `0.`, `3` all of them but the first.
#[must_use]
pub fn math_random_digits(from: usize) -> String {
    let text = am_value::js::number::number_to_string(math_random());
    text.get(from..).unwrap_or_default().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_digits_are_the_ones_of_a_number_between_zero_and_one() {
        for _ in 0..100 {
            let chance = math_random();
            assert!((0.0..1.0).contains(&chance));
        }
        let digits = math_random_digits(2);
        assert!(!digits.is_empty() && digits.len() <= 18, "{digits}");
    }
}
