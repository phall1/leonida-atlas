//! Text helpers that reproduce what the JavaScript pages did: number
//! formatting, URL encoding and Markdown links.

use atlas_core::catalogue::SITE;
use atlas_core::model::Fact;
use atlas_core::wire::{FactValue, js_number_string};

/// `encodeURIComponent`.
pub fn encode_uri_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Adds the `en-US` thousands separators to a run of integer digits.
fn group(int: &str) -> String {
    let mut out = String::with_capacity(int.len() + int.len() / 3);
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Rounds decimal digits `int.frac` to at most three fraction digits, half away from zero.
fn round_fraction(int: &str, frac: &str) -> (String, String) {
    if frac.len() <= 3 {
        return (int.to_owned(), frac.to_owned());
    }
    let mut digits: Vec<u8> = format!("{int}{}", &frac[..3]).into_bytes();
    if frac.as_bytes()[3] >= b'5' {
        let mut i = digits.len();
        loop {
            if i == 0 {
                digits.insert(0, b'1');
                break;
            }
            i -= 1;
            if digits[i] == b'9' {
                digits[i] = b'0';
            } else {
                digits[i] += 1;
                break;
            }
        }
    }
    let text = String::from_utf8(digits).unwrap_or_default();
    let (int, frac) = text.split_at(text.len() - 3);
    (int.to_owned(), frac.trim_end_matches('0').to_owned())
}

/// `n.toLocaleString("en-US")`: grouped, at most three fraction digits.
pub fn locale_number(n: f64) -> String {
    let plain = js_number_string(n.abs());
    if plain.contains('e') || !n.is_finite() {
        return js_number_string(n);
    }
    let (int, frac) = plain.split_once('.').unwrap_or((&plain, ""));
    let (int, frac) = round_fraction(int, frac);
    let sign = if n < 0.0 && (!int.trim_matches('0').is_empty() || !frac.is_empty()) {
        "-"
    } else {
        ""
    };
    let int = if int.is_empty() { "0".to_owned() } else { int };
    if frac.is_empty() {
        format!("{sign}{}", group(&int))
    } else {
        format!("{sign}{}.{frac}", group(&int))
    }
}

/// A fact's value for people: `unknown`, a list joined with `; `, or the value with its unit.
pub fn format_value(fact: &Fact) -> String {
    let value = match &fact.value {
        FactValue::Null => return "unknown".into(),
        FactValue::List(items) => items.join("; "),
        FactValue::Num(n) => locale_number(*n),
        other => other.js_string(),
    };
    match fact.unit.as_deref() {
        None | Some("") => value,
        Some("$") => format!("${value}"),
        Some(unit) => format!("{value} {unit}"),
    }
}

/// `[name](path)`, with brackets dropped from the name and the site origin dropped from the URL.
pub fn link(name: &str, url: &str) -> String {
    format!(
        "[{}]({})",
        name.replace(['[', ']'], ""),
        url.replacen(SITE, "", 1)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_read_as_en_us() {
        assert_eq!(locale_number(1234567.0), "1,234,567");
        assert_eq!(locale_number(1234.5678), "1,234.568");
        assert_eq!(locale_number(0.9995), "1");
        assert_eq!(locale_number(-12.5), "-12.5");
        assert_eq!(locale_number(999.9999), "1,000");
        assert_eq!(locale_number(7.0), "7");
    }

    #[test]
    fn uri_components_encode_like_javascript() {
        assert_eq!(encode_uri_component("vehicle:thrax"), "vehicle%3Athrax");
        assert_eq!(encode_uri_component("a b/é"), "a%20b%2F%C3%A9");
    }

    #[test]
    fn links_are_site_relative() {
        assert_eq!(
            link("[A] B", "https://gta.phall.io/vehicles/b"),
            "[A B](/vehicles/b)"
        );
    }
}
