//! `String.prototype.localeCompare` for the strings this data sorts on.
//!
//! The TypeScript engine ran on an ICU runtime, whose root collation orders
//! punctuation before digits before letters, ignores case and accents at
//! first, then puts lower case before upper case. This reproduces that for
//! ASCII and Latin text; other scripts fall back to code point order.

use crate::fold::ascii_form;
use std::cmp::Ordering;

/// ASCII punctuation and symbols in ICU root order (space first).
const SYMBOLS: &str = " _-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";

fn primary(c: char) -> u32 {
    if let Some(i) = SYMBOLS.find(c) {
        return 1 + i as u32;
    }
    if c.is_ascii_digit() {
        return 100 + (c as u32 - '0' as u32);
    }
    if c.is_ascii_alphabetic() {
        return 200 + (c.to_ascii_lowercase() as u32 - 'a' as u32);
    }
    if c.is_control() {
        return 0;
    }
    1000 + c as u32
}

/// Primary weights: case and accents folded away.
fn primaries(s: &str) -> Vec<u32> {
    let mut out = Vec::with_capacity(s.len());
    for c in s.chars() {
        match c.to_lowercase().next().and_then(ascii_form) {
            Some(form) => out.extend(form.chars().map(primary)),
            None => out.push(primary(c)),
        }
    }
    out
}

/// Case: lower before upper at the first difference.
fn tertiary(a: &str, b: &str) -> Ordering {
    for (x, y) in a.chars().zip(b.chars()) {
        if x == y {
            continue;
        }
        if x.to_lowercase().eq(y.to_lowercase()) {
            return x.is_uppercase().cmp(&y.is_uppercase());
        }
    }
    Ordering::Equal
}

/// Orders two strings as `a.localeCompare(b)` does.
pub fn locale_compare(a: &str, b: &str) -> Ordering {
    primaries(a)
        .cmp(&primaries(b))
        .then_with(|| tertiary(a, b))
        .then_with(|| a.cmp(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn punctuation_digits_then_letters_ignoring_case() {
        assert_eq!(locale_compare("a", "B"), Ordering::Less);
        assert_eq!(locale_compare("a", "A"), Ordering::Less);
        assert_eq!(
            locale_compare("vehicle:a-b", "vehicle:a_b"),
            Ordering::Greater
        );
        assert_eq!(locale_compare("x9", "xa"), Ordering::Less);
        assert_eq!(locale_compare("é", "f"), Ordering::Less);
        assert_eq!(locale_compare("abc", "ab"), Ordering::Greater);
    }
}
