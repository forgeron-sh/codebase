//! The texts of a run: durations as the contract writes them.

use crate::types::Millis;

/// A duration as the contract writes it, digits and a unit (`500ms`, `30s`, `5m`, `1h`), in
/// milliseconds; `None` for anything else or a value too large.
#[must_use]
pub fn parse_duration(text: &str) -> Option<Millis> {
    let digits = text.chars().take_while(char::is_ascii_digit).count();
    let (number, unit) = (text.get(..digits)?, text.get(digits..)?);
    if number.is_empty() {
        return None;
    }
    let value: Millis = number.parse().ok()?;
    let factor: Millis = match unit {
        "ms" => 1,
        "s" => 1_000,
        "m" => 60_000,
        "h" => 3_600_000,
        _ => return None,
    };
    value.checked_mul(factor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_are_digits_and_a_unit() {
        assert_eq!(parse_duration("500ms"), Some(500));
        assert_eq!(parse_duration("10s"), Some(10_000));
        assert_eq!(parse_duration("5m"), Some(300_000));
        assert_eq!(parse_duration("1h"), Some(3_600_000));
        for bad in [
            "",
            "s",
            "10",
            "1.5s",
            "-1s",
            "10 s",
            "1d",
            "99999999999999999999h",
        ] {
            assert_eq!(parse_duration(bad), None, "{bad}");
        }
    }
}
