//! Amounts are kept in the smallest currency unit; these two functions turn what a person types into that
//! and back. No floating point anywhere.

/// "123.45" or "123,45" or "123" → 12345. At most two decimals, no sign, no thousands separators.
pub fn parse_amount(text: &str) -> Option<i64> {
    let t = text.trim().replace(',', ".");
    if t.is_empty() {
        return None;
    }
    let (whole, frac) = match t.split_once('.') {
        Some((w, f)) => (w, f),
        None => (t.as_str(), ""),
    };
    if whole.is_empty() && frac.is_empty() {
        return None;
    }
    if !whole.chars().all(|c| c.is_ascii_digit()) || !frac.chars().all(|c| c.is_ascii_digit()) || frac.len() > 2 {
        return None;
    }
    let whole: i64 = if whole.is_empty() { 0 } else { whole.parse().ok()? };
    let frac: i64 = match frac.len() {
        0 => 0,
        1 => frac.parse::<i64>().ok()? * 10,
        _ => frac.parse().ok()?,
    };
    whole.checked_mul(100)?.checked_add(frac)
}

/// 12345 → "123.45".
pub fn format_amount(minor: i64) -> String {
    let sign = if minor < 0 { "-" } else { "" };
    format!("{sign}{}.{:02}", minor.abs() / 100, minor.abs() % 100)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_are_read_in_minor_units() {
        assert_eq!(parse_amount("123.45"), Some(12345));
        assert_eq!(parse_amount("123,45"), Some(12345));
        assert_eq!(parse_amount("120"), Some(12000));
        assert_eq!(parse_amount("0.5"), Some(50));
        assert_eq!(parse_amount(".5"), Some(50));
        assert_eq!(parse_amount(" 7 "), Some(700));
        for bad in ["", "abc", "1.234", "-5", "1.2.3", "12e3", "."] {
            assert_eq!(parse_amount(bad), None, "{bad}");
        }
        assert_eq!(parse_amount("99999999999999999999"), None);
    }

    #[test]
    fn amounts_are_shown_with_two_decimals() {
        assert_eq!(format_amount(12345), "123.45");
        assert_eq!(format_amount(5), "0.05");
        assert_eq!(format_amount(12000), "120.00");
        assert_eq!(format_amount(-250), "-2.50");
    }
}
