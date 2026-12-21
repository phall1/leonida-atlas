//! The Porter stemmer exactly as SQLite's FTS5 `porter` tokenizer applies it
//! (`fts5_tokenize.c`), so the search index stems the way the old store did.
//! It works on bytes; tokens shorter than 3 or longer than 64 bytes pass through.

const MAX_TOKEN: usize = 64;

fn is_vowel(c: u8, y_is_vowel: bool) -> bool {
    matches!(c, b'a' | b'e' | b'i' | b'o' | b'u') || (y_is_vowel && c == b'y')
}

/// Length of the first vowel-consonant run, plus one; 0 when there is none.
fn gobble_vc(stem: &[u8], prev_cons: bool) -> usize {
    let mut cons = prev_cons;
    let mut i = 0;
    while i < stem.len() {
        cons = !is_vowel(stem[i], cons);
        if !cons {
            break;
        }
        i += 1;
    }
    i += 1;
    while i < stem.len() {
        cons = !is_vowel(stem[i], cons);
        if cons {
            return i + 1;
        }
        i += 1;
    }
    0
}

fn m_gt0(stem: &[u8]) -> bool {
    gobble_vc(stem, false) != 0
}

fn m_gt1(stem: &[u8]) -> bool {
    let n = gobble_vc(stem, false);
    n != 0 && gobble_vc(&stem[n..], true) != 0
}

fn m_eq1(stem: &[u8]) -> bool {
    let n = gobble_vc(stem, false);
    n != 0 && gobble_vc(&stem[n..], true) == 0
}

/// `*o`: ends consonant-vowel-consonant, the last not w, x or y.
fn o_star(stem: &[u8]) -> bool {
    let last = stem[stem.len() - 1];
    if matches!(last, b'w' | b'x' | b'y') {
        return false;
    }
    let mut mask = 0u8;
    let mut cons = false;
    for &c in stem {
        cons = !is_vowel(c, cons);
        mask = ((mask << 1) + u8::from(cons)) & 0x07;
    }
    mask == 0x05
}

fn m_gt1_and_s_or_t(stem: &[u8]) -> bool {
    let last = stem[stem.len() - 1];
    (last == b's' || last == b't') && m_gt1(stem)
}

fn has_vowel(stem: &[u8]) -> bool {
    stem.iter().enumerate().any(|(i, &c)| is_vowel(c, i > 0))
}

type Cond = fn(&[u8]) -> bool;

/// One suffix rule: when the word ends in `suffix` and the stem passes `cond`, swap in `to`.
struct Rule {
    suffix: &'static [u8],
    cond: Cond,
    to: &'static [u8],
}

const fn r(suffix: &'static [u8], cond: Cond, to: &'static [u8]) -> Rule {
    Rule { suffix, cond, to }
}

/// Tries the rules for the word's penultimate letter in order. The first
/// suffix that matches decides, whether or not its condition holds.
/// Returns whether a rule fired.
fn apply(buf: &mut Vec<u8>, rules: &[(u8, &[Rule])]) -> bool {
    let n = buf.len();
    if n < 2 {
        return false;
    }
    let Some(&(_, group)) = rules.iter().find(|(c, _)| *c == buf[n - 2]) else {
        return false;
    };
    for rule in group {
        let len = rule.suffix.len();
        if n <= len || &buf[n - len..] != rule.suffix {
            continue;
        }
        if !(rule.cond)(&buf[..n - len]) {
            return false;
        }
        buf.truncate(n - len);
        buf.extend_from_slice(rule.to);
        return true;
    }
    false
}

const STEP2: &[(u8, &[Rule])] = &[
    (
        b'a',
        &[r(b"ational", m_gt0, b"ate"), r(b"tional", m_gt0, b"tion")],
    ),
    (
        b'c',
        &[r(b"enci", m_gt0, b"ence"), r(b"anci", m_gt0, b"ance")],
    ),
    (b'e', &[r(b"izer", m_gt0, b"ize")]),
    (b'g', &[r(b"logi", m_gt0, b"log")]),
    (
        b'l',
        &[
            r(b"bli", m_gt0, b"ble"),
            r(b"alli", m_gt0, b"al"),
            r(b"entli", m_gt0, b"ent"),
            r(b"eli", m_gt0, b"e"),
            r(b"ousli", m_gt0, b"ous"),
        ],
    ),
    (
        b'o',
        &[
            r(b"ization", m_gt0, b"ize"),
            r(b"ation", m_gt0, b"ate"),
            r(b"ator", m_gt0, b"ate"),
        ],
    ),
    (
        b's',
        &[
            r(b"alism", m_gt0, b"al"),
            r(b"iveness", m_gt0, b"ive"),
            r(b"fulness", m_gt0, b"ful"),
            r(b"ousness", m_gt0, b"ous"),
        ],
    ),
    (
        b't',
        &[
            r(b"aliti", m_gt0, b"al"),
            r(b"iviti", m_gt0, b"ive"),
            r(b"biliti", m_gt0, b"ble"),
        ],
    ),
];

const STEP3: &[(u8, &[Rule])] = &[
    (b'a', &[r(b"ical", m_gt0, b"ic")]),
    (b's', &[r(b"ness", m_gt0, b"")]),
    (
        b't',
        &[r(b"icate", m_gt0, b"ic"), r(b"iciti", m_gt0, b"ic")],
    ),
    (b'u', &[r(b"ful", m_gt0, b"")]),
    (b'v', &[r(b"ative", m_gt0, b"")]),
    (b'z', &[r(b"alize", m_gt0, b"al")]),
];

const STEP4: &[(u8, &[Rule])] = &[
    (b'a', &[r(b"al", m_gt1, b"")]),
    (b'c', &[r(b"ance", m_gt1, b""), r(b"ence", m_gt1, b"")]),
    (b'e', &[r(b"er", m_gt1, b"")]),
    (b'i', &[r(b"ic", m_gt1, b"")]),
    (b'l', &[r(b"able", m_gt1, b""), r(b"ible", m_gt1, b"")]),
    (
        b'n',
        &[
            r(b"ant", m_gt1, b""),
            r(b"ement", m_gt1, b""),
            r(b"ment", m_gt1, b""),
            r(b"ent", m_gt1, b""),
        ],
    ),
    (
        b'o',
        &[r(b"ion", m_gt1_and_s_or_t, b""), r(b"ou", m_gt1, b"")],
    ),
    (b's', &[r(b"ism", m_gt1, b"")]),
    (b't', &[r(b"ate", m_gt1, b""), r(b"iti", m_gt1, b"")]),
    (b'u', &[r(b"ous", m_gt1, b"")]),
    (b'v', &[r(b"ive", m_gt1, b"")]),
    (b'z', &[r(b"ize", m_gt1, b"")]),
];

const STEP1B2: &[(u8, &[Rule])] = &[
    (b'a', &[r(b"at", always, b"ate")]),
    (b'b', &[r(b"bl", always, b"ble")]),
    (b'i', &[r(b"iz", always, b"ize")]),
];

fn always(_: &[u8]) -> bool {
    true
}

fn step1a(buf: &mut Vec<u8>) {
    let n = buf.len();
    if buf[n - 1] != b's' {
        return;
    }
    if buf[n - 2] == b'e' {
        let sses = n > 4 && buf[n - 4] == b's' && buf[n - 3] == b's';
        let ies = n > 3 && buf[n - 3] == b'i';
        buf.truncate(if sses || ies { n - 2 } else { n - 1 });
    } else if buf[n - 2] != b's' {
        buf.truncate(n - 1);
    }
}

/// Step 1b: `eed`, `ed`, `ing`. Returns whether `ed` or `ing` was removed.
fn step1b(buf: &mut Vec<u8>) -> bool {
    let n = buf.len();
    match buf[n - 2] {
        b'e' if n > 3 && buf.ends_with(b"eed") => {
            if m_gt0(&buf[..n - 3]) {
                buf.truncate(n - 1);
            }
            false
        }
        b'e' if n > 2 && buf.ends_with(b"ed") => drop_if_vowel(buf, 2),
        b'n' if n > 3 && buf.ends_with(b"ing") => drop_if_vowel(buf, 3),
        _ => false,
    }
}

fn drop_if_vowel(buf: &mut Vec<u8>, len: usize) -> bool {
    let n = buf.len();
    if !has_vowel(&buf[..n - len]) {
        return false;
    }
    buf.truncate(n - len);
    true
}

fn step1b_tidy(buf: &mut Vec<u8>) {
    if apply(buf, STEP1B2) {
        return;
    }
    let n = buf.len();
    let c = buf[n - 1];
    if n >= 2 && !is_vowel(c, false) && c != b'l' && c != b's' && c != b'z' && c == buf[n - 2] {
        buf.truncate(n - 1);
    } else if m_eq1(buf) && o_star(buf) {
        buf.push(b'e');
    }
}

fn step1c(buf: &mut [u8]) {
    let n = buf.len();
    if buf[n - 1] == b'y' && has_vowel(&buf[..n - 1]) {
        buf[n - 1] = b'i';
    }
}

fn step5(buf: &mut Vec<u8>) {
    let n = buf.len();
    if buf[n - 1] == b'e' {
        let stem = &buf[..n - 1];
        if m_gt1(stem) || (m_eq1(stem) && !o_star(stem)) {
            buf.truncate(n - 1);
        }
    }
    let n = buf.len();
    if n > 1 && buf[n - 1] == b'l' && buf[n - 2] == b'l' && m_gt1(&buf[..n - 1]) {
        buf.truncate(n - 1);
    }
}

/// Stems one lower-case token.
pub fn stem(token: &str) -> String {
    let bytes = token.as_bytes();
    if bytes.len() > MAX_TOKEN || bytes.len() < 3 {
        return token.to_owned();
    }
    let mut buf = bytes.to_vec();
    step1a(&mut buf);
    if step1b(&mut buf) {
        step1b_tidy(&mut buf);
    }
    step1c(&mut buf);
    apply(&mut buf, STEP2);
    apply(&mut buf, STEP3);
    apply(&mut buf, STEP4);
    step5(&mut buf);
    String::from_utf8(buf).unwrap_or_else(|_| token.to_owned())
}

#[cfg(test)]
mod tests {
    use super::stem;

    #[test]
    fn stems_like_sqlite() {
        // Checked against bun:sqlite's FTS5 `porter unicode61` vocabulary.
        for (word, want) in [
            ("running", "run"),
            ("runner", "runner"),
            ("stores", "store"),
            ("jewelry", "jewelri"),
            ("generalities", "gener"),
            ("universities", "univers"),
            ("cafe", "cafe"),
            ("caresses", "caress"),
            ("ponies", "poni"),
            ("agreed", "agre"),
            ("hopping", "hop"),
            ("filing", "file"),
            ("relational", "relat"),
            ("electricity", "electr"),
            ("adjustment", "adjust"),
            ("controll", "control"),
            ("ab", "ab"),
            ("sensational", "sensat"),
            ("hopefulness", "hope"),
            ("formaliti", "formal"),
        ] {
            assert_eq!(stem(word), want, "{word}");
        }
    }
}
