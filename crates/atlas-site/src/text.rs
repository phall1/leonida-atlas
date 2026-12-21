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

/// Keys whose numbers are names, not quantities: no thousands separators
/// ("Model year 2019", "Chapter 3"). The app's `browse::PLAIN_NUMBERS`.
const PLAIN_NUMBERS: &[&str] = &["year", "order", "number", "chapter", "code"];

/// Whether `key` (camelCase) names a plain number: it is one of
/// [`PLAIN_NUMBERS`] or ends with one ("availableFromChapter").
pub fn plain_number(key: &str) -> bool {
    PLAIN_NUMBERS.iter().any(|p| {
        key == *p
            || key.len() > p.len()
                && key.is_char_boundary(key.len() - p.len())
                && key[key.len() - p.len()..].eq_ignore_ascii_case(p)
                && key.as_bytes()[key.len() - p.len()].is_ascii_uppercase()
    })
}

/// First letter up ("car" → "Car"), as the data keeps some values lower case.
/// Links and identifiers with a scheme stay as they are.
pub fn capitalise(s: &str) -> String {
    if s.contains("://") {
        return s.to_owned();
    }
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// A camelCase key as words ("vehicleClass" → "Vehicle class").
pub fn humanise_key(key: &str) -> String {
    let mut out = String::with_capacity(key.len() + 4);
    for (i, c) in key.chars().enumerate() {
        if i == 0 {
            out.extend(c.to_uppercase());
        } else if c.is_ascii_uppercase() {
            out.push(' ');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// A verification status for people ("community-reported" → "Community reported").
pub fn status_text(status: &str) -> String {
    capitalise(&status.replace('-', " "))
}

/// A number for a key: plain for years, chapters and codes, grouped otherwise.
pub fn number_text(key: &str, n: f64) -> String {
    if plain_number(key) {
        js_number_string(n)
    } else {
        locale_number(n)
    }
}

/// A fact's value for people: `unknown`, Yes or No, a list joined with `; `,
/// or the value with its unit ("$1,200,000", "8/10", "2019").
pub fn format_value(fact: &Fact) -> String {
    let value = match &fact.value {
        FactValue::Null => return "unknown".into(),
        FactValue::Bool(b) => return (if *b { "Yes" } else { "No" }).into(),
        FactValue::List(items) => items
            .iter()
            .map(|i| capitalise(i))
            .collect::<Vec<_>>()
            .join("; "),
        FactValue::Num(n) => number_text(&fact.key, *n),
        FactValue::Str(s) => capitalise(s),
    };
    match fact.unit.as_deref() {
        None | Some("") => value,
        Some("$") => format!("${value}"),
        Some(unit) if unit.starts_with('/') => format!("{value}{unit}"),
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
    fn values_read_like_the_app() {
        let fact = |key: &str, value: FactValue, unit: Option<&str>| Fact {
            key: key.into(),
            label: key.into(),
            value,
            unit: unit.map(Into::into),
            status: "confirmed".into(),
            source: None,
            note: None,
            corroborated_by: None,
            alternatives: None,
        };
        assert_eq!(
            format_value(&fact("year", FactValue::Num(2019.0), None)),
            "2019"
        );
        assert_eq!(
            format_value(&fact("availableFromChapter", FactValue::Num(3.0), None)),
            "3"
        );
        assert_eq!(
            format_value(&fact("price", FactValue::Num(1_250_000.0), Some("$"))),
            "$1,250,000"
        );
        assert_eq!(
            format_value(&fact("speedRating", FactValue::Num(8.7), Some("/10"))),
            "8.7/10"
        );
        assert_eq!(
            format_value(&fact("magazineSize", FactValue::Num(30.0), Some("rounds"))),
            "30 rounds"
        );
        assert_eq!(
            format_value(&fact("storyDependent", FactValue::Bool(true), None)),
            "Yes"
        );
        assert_eq!(
            format_value(&fact("type", FactValue::Str("car".into()), None)),
            "Car"
        );
        assert!(!plain_number("encoder"));
        assert!(!plain_number("yearly"));
        assert_eq!(humanise_key("vehicleClass"), "Vehicle class");
        assert_eq!(status_text("community-reported"), "Community reported");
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
