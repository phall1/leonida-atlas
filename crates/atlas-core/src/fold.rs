//! Folding text to plain ASCII letters and digits, as `NFKD` plus dropping
//! combining marks does for the Latin text players type.
//!
//! Covered: Latin-1, Latin Extended-A, the `ﬁ`-style ligatures, fullwidth
//! ASCII and super/subscript digits. Anything else has no ASCII form and
//! acts as a word break, which is what the TypeScript tokenizer did for
//! every other script too.

const LATIN1: &[u8; 64] = b"aaaaaa?ceeeeiiii?nooooo??uuuuy??aaaaaa?ceeeeiiii?nooooo??uuuuy?y";
const LATIN_EXT_A: &[u8; 128] = b"aaaaaaccccccccdd??eeeeeeeeeegggggggghh??iiiiiiiii?##jjkk?llllllll??nnnnnnn??oooooo??rrrrrrsssssssstttt??uuuuuuuuuuuuwwyyyzzzzzzs";

/// The ASCII form of one character, if it has one. `None` means a word break.
pub fn ascii_form(c: char) -> Option<&'static str> {
    let code = c as u32;
    if code < 0x80 {
        return None;
    }
    match code {
        0xAA => Some("a"),
        0xBA => Some("o"),
        0xB2 => Some("2"),
        0xB3 => Some("3"),
        0xB9 => Some("1"),
        0xC0..=0xFF => table(LATIN1, (code - 0xC0) as usize),
        0x100..=0x17F => latin_ext_a(code),
        0x2070 => Some("0"),
        0x2074..=0x2079 => digit(code - 0x2070),
        0x2080..=0x2089 => digit(code - 0x2080),
        0xFB00 => Some("ff"),
        0xFB01 => Some("fi"),
        0xFB02 => Some("fl"),
        0xFB03 => Some("ffi"),
        0xFB04 => Some("ffl"),
        0xFB05 | 0xFB06 => Some("st"),
        0xFF10..=0xFF19 => digit(code - 0xFF10),
        0xFF21..=0xFF3A => letter(code - 0xFF21),
        0xFF41..=0xFF5A => letter(code - 0xFF41),
        _ => None,
    }
}

fn latin_ext_a(code: u32) -> Option<&'static str> {
    match code {
        0x132 | 0x133 => Some("ij"),
        0x13F | 0x140 => Some("l"),
        _ => table(LATIN_EXT_A, (code - 0x100) as usize),
    }
}

const LETTERS: &str = "abcdefghijklmnopqrstuvwxyz";
const DIGITS: &str = "0123456789";

fn letter(i: u32) -> Option<&'static str> {
    let i = i as usize;
    LETTERS.get(i..i + 1)
}

fn digit(i: u32) -> Option<&'static str> {
    let i = i as usize;
    DIGITS.get(i..i + 1)
}

fn table(bytes: &'static [u8], i: usize) -> Option<&'static str> {
    let b = *bytes.get(i)?;
    if b == b'?' || b == b'#' {
        return None;
    }
    LETTERS.get((b - b'a') as usize..(b - b'a') as usize + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_latin_letters() {
        assert_eq!(ascii_form('é'), Some("e"));
        assert_eq!(ascii_form('Ü'), Some("u"));
        assert_eq!(ascii_form('ñ'), Some("n"));
        assert_eq!(ascii_form('İ'), Some("i"));
        assert_eq!(ascii_form('ž'), Some("z"));
        assert_eq!(ascii_form('ſ'), Some("s"));
        assert_eq!(ascii_form('ĳ'), Some("ij"));
        assert_eq!(ascii_form('æ'), None);
        assert_eq!(ascii_form('ø'), None);
        assert_eq!(ascii_form('Ａ'), Some("a"));
        assert_eq!(ascii_form('²'), Some("2"));
    }
}
