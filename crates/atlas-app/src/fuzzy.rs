//! Forgiving name matching for lists and the command palette: every typed word must land in the
//! name, as a word start, inside a word, with a typo or two in a longer word, or as its letters
//! in order. A match carries a score (higher is better) and the byte ranges of the name it
//! matched, so the view can highlight them. Case and accents are ignored. Pure, so it is tested.

/// How well a name matched, and where.
#[derive(Clone, Debug, PartialEq)]
pub struct Match {
    pub score: i32,
    /// Byte ranges of the name, sorted and merged.
    pub ranges: Vec<(usize, usize)>,
}

/// One folded character and the byte range of the original character it came from.
#[derive(Clone, Copy)]
struct Ch {
    c: char,
    start: usize,
    end: usize,
}

/// Lower case, accents off (`é` → `e`), one entry per folded character.
fn fold(text: &str) -> Vec<Ch> {
    let mut out = Vec::with_capacity(text.len());
    for (start, c) in text.char_indices() {
        let end = start + c.len_utf8();
        if c.is_ascii() {
            out.push(Ch {
                c: c.to_ascii_lowercase(),
                start,
                end,
            });
            continue;
        }
        match atlas_core::fold::ascii_form(c) {
            Some(ascii) => out.extend(ascii.chars().map(|c| Ch {
                c: c.to_ascii_lowercase(),
                start,
                end,
            })),
            None => out.extend(c.to_lowercase().map(|c| Ch { c, start, end })),
        }
    }
    out
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric()
}

/// Where each word of the folded text starts.
fn word_starts(text: &[Ch]) -> Vec<usize> {
    (0..text.len())
        .filter(|&i| is_word_char(text[i].c) && (i == 0 || !is_word_char(text[i - 1].c)))
        .collect()
}

/// Edits allowed in a typed word of this many letters. A query of one word is a name typed
/// whole ("zentrno"), so it gets the budget of a name, not of one word among several.
fn typos_allowed(len: usize, alone: bool) -> usize {
    match (len, alone) {
        (0..=3, _) => 0,
        (4..=6, _) | (7, false) => 1,
        _ => 2,
    }
}

/// Small words a name is built around ("Under the Bridges"): typing "th" means a word that
/// starts so, not "the".
const LINKING: &[&str] = &[
    "a", "an", "and", "at", "de", "del", "el", "for", "in", "la", "of", "on", "the", "to",
];

/// The word of the folded text that starts at `start`, and where it ends.
fn word_end(chars: &[char], start: usize) -> usize {
    (start..chars.len())
        .find(|&j| !is_word_char(chars[j]))
        .unwrap_or(chars.len())
}

/// A linking word starting at `i` that is not the name's first word.
fn is_linking(chars: &[char], i: usize) -> bool {
    let word = &chars[i..word_end(chars, i)];
    i > 0
        && LINKING
            .iter()
            .any(|l| l.len() == word.len() && l.chars().zip(word).all(|(a, b)| a == *b))
}

/// Optimal string alignment distance (Damerau–Levenshtein without repeated edits), stopping
/// early once it passes `max`.
fn edits(a: &[char], b: &[char], max: usize) -> Option<usize> {
    let (n, m) = (a.len(), b.len());
    if n.abs_diff(m) > max {
        return None;
    }
    // Typed words and the name's words are short: three rows on the stack, no allocation.
    const ROW: usize = 32;
    if m < ROW {
        return edits_in::<ROW>(a, b, max);
    }
    let mut prev2 = vec![0usize; m + 1];
    let mut prev: Vec<usize> = (0..=m).collect();
    let mut cur = vec![0usize; m + 1];
    for i in 1..=n {
        cur[0] = i;
        let mut best = cur[0];
        for j in 1..=m {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut v = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                v = v.min(prev2[j - 2] + 1);
            }
            cur[j] = v;
            best = best.min(v);
        }
        if best > max {
            return None;
        }
        std::mem::swap(&mut prev2, &mut prev);
        std::mem::swap(&mut prev, &mut cur);
    }
    (prev[m] <= max).then_some(prev[m])
}

/// [`edits`] with its rows on the stack (`b` shorter than `N`).
fn edits_in<const N: usize>(a: &[char], b: &[char], max: usize) -> Option<usize> {
    let (n, m) = (a.len(), b.len());
    let mut prev2 = [0usize; N];
    let mut prev = [0usize; N];
    let mut cur = [0usize; N];
    for (j, v) in prev.iter_mut().enumerate().take(m + 1) {
        *v = j;
    }
    for i in 1..=n {
        cur[0] = i;
        let mut best = cur[0];
        for j in 1..=m {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut v = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                v = v.min(prev2[j - 2] + 1);
            }
            cur[j] = v;
            best = best.min(v);
        }
        if best > max {
            return None;
        }
        prev2 = prev;
        prev = cur;
    }
    (prev[m] <= max).then_some(prev[m])
}

/// Score and folded ranges of one typed word.
type WordHit = (i32, Vec<(usize, usize)>);

/// One typed word in the folded name, best kind of match first.
fn word_match(word: &[char], chars: &[char], starts: &[usize], alone: bool) -> Option<WordHit> {
    at_word_start(word, chars, starts)
        .or_else(|| inside(word, chars))
        .or_else(|| with_typos(word, chars, starts, alone))
        .or_else(|| in_order(word, chars, starts))
}

/// The typed word starts a word of the name: the best, the earlier the better, more when it is
/// the whole word or starts the name.
fn at_word_start(word: &[char], chars: &[char], starts: &[usize]) -> Option<WordHit> {
    let n = word.len();
    let i = *starts
        .iter()
        .find(|&&i| chars[i..].starts_with(word) && !is_linking(chars, i))?;
    let whole = i + n == chars.len() || !is_word_char(chars[i + n]);
    let score = 100 + if whole { 20 } else { 0 } + if i == 0 { 10 } else { 0 } - (i as i32).min(30);
    Some((score, vec![(i, i + n)]))
}

/// The typed word inside a word (or starting a linking word).
fn inside(word: &[char], chars: &[char]) -> Option<WordHit> {
    let n = word.len();
    let i = (0..chars.len()).find(|&i| chars[i..].starts_with(word))?;
    Some((60 - (i as i32).min(30), vec![(i, i + n)]))
}

/// A typo or two against the start of a word of about the same length; the match that ends
/// where the word ends wins among equals, so "vitelo" marks all of "Vitello".
fn with_typos(word: &[char], chars: &[char], starts: &[usize], alone: bool) -> Option<WordHit> {
    let n = word.len();
    let allowed = typos_allowed(n, alone);
    if allowed == 0 {
        return None;
    }
    let mut best: Option<(usize, usize, usize, usize)> = None;
    for &s in starts {
        let end = word_end(chars, s);
        for len in n.saturating_sub(allowed).max(1)..=(n + allowed) {
            if s + len > end {
                break;
            }
            let Some(d) = edits(word, &chars[s..s + len], allowed) else {
                continue;
            };
            let short = end - (s + len);
            if best.is_none_or(|(bd, bshort, _, _)| (d, short) < (bd, bshort)) {
                best = Some((d, short, s, s + len));
            }
        }
    }
    let (d, _, s, e) = best?;
    Some((40 - 10 * d as i32, vec![(s, e)]))
}

/// Letters a scattered match may skip inside a word before the next one.
const GAP: usize = 2;

/// Its letters in order from a word start, each next letter right after the last, at a word
/// start, or a short skip further in the same word. Only runs of two or more letters, and
/// initials, are marked.
fn in_order(word: &[char], chars: &[char], starts: &[usize]) -> Option<WordHit> {
    let n = word.len();
    if n < 2 {
        return None;
    }
    let first = *starts.iter().find(|&&s| chars[s] == word[0])?;
    let mut ranges: Vec<(usize, usize)> = vec![(first, first + 1)];
    let mut last = first;
    for &c in &word[1..] {
        last = next_letter(chars, starts, last, c)?;
        match ranges.last_mut() {
            Some(r) if r.1 == last => r.1 = last + 1,
            _ => ranges.push((last, last + 1)),
        }
    }
    let score = 20 - ranges.len() as i32 * 2;
    ranges.retain(|&(s, e)| e - s >= 2 || starts.contains(&s));
    Some((score, ranges))
}

/// Where the next letter of a scattered match lands after `last`, within the gap cap.
fn next_letter(chars: &[char], starts: &[usize], last: usize, c: char) -> Option<usize> {
    let end = word_end(chars, last);
    let near = (last + 1..(last + 2 + GAP).min(end)).find(|&j| chars[j] == c);
    near.or_else(|| starts.iter().copied().find(|&s| s > last && chars[s] == c))
}

/// A name folded once (lower case, accents off) with its word starts, so a list or the palette
/// matches every keystroke against its names without folding each name again.
#[derive(Clone)]
pub struct Name {
    text: Vec<Ch>,
    chars: Vec<char>,
    starts: Vec<usize>,
}

impl Name {
    pub fn new(name: &str) -> Name {
        let text = fold(name);
        let chars = text.iter().map(|c| c.c).collect();
        let starts = word_starts(&text);
        Name {
            text,
            chars,
            starts,
        }
    }
}

impl std::fmt::Debug for Name {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Name")
            .field(&self.chars.iter().collect::<String>())
            .finish()
    }
}

/// What was typed, split into folded words once per keystroke.
#[derive(Clone, Debug)]
pub struct Typed {
    words: Vec<Vec<char>>,
}

impl Typed {
    pub fn new(query: &str) -> Typed {
        Typed {
            words: query
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| !w.is_empty())
                .map(|w| fold(w).into_iter().map(|c| c.c).collect())
                .collect(),
        }
    }
}

/// Matches what was typed against a name. Every word must match; `None` when one does not.
/// An empty query matches everything with score 0.
pub fn find(query: &str, name: &str) -> Option<Match> {
    find_in(&Typed::new(query), &Name::new(name))
}

/// [`find`] over a query and a name folded beforehand.
pub fn find_in(typed: &Typed, name: &Name) -> Option<Match> {
    let mut score = 0;
    let mut folded: Vec<(usize, usize)> = Vec::new();
    let alone = typed.words.len() == 1;
    for word in &typed.words {
        let (s, r) = word_match(word, &name.chars, &name.starts, alone)?;
        score += s;
        folded.extend(r);
    }
    let text = &name.text;
    // Shorter names rank first among equals.
    score -= (text.len() as i32 / 8).min(10);
    let mut ranges: Vec<(usize, usize)> = folded
        .into_iter()
        .filter(|(s, e)| s < e)
        .map(|(s, e)| (text[s].start, text[e - 1].end))
        .collect();
    ranges.sort_unstable();
    let mut merged: Vec<(usize, usize)> = Vec::with_capacity(ranges.len());
    for (s, e) in ranges {
        match merged.last_mut() {
            Some(last) if s <= last.1 => last.1 = last.1.max(e),
            _ => merged.push((s, e)),
        }
    }
    Some(Match {
        score,
        ranges: merged,
    })
}

/// Letters of a folded text, without spaces and marks.
fn letters(text: &str) -> Vec<char> {
    fold(text)
        .into_iter()
        .map(|c| c.c)
        .filter(|&c| is_word_char(c))
        .collect()
}

/// How far what was typed is from a name: the fewest edits to the whole name or one of its
/// words, when within a third of the typed letters. For the closest names when nothing matched.
pub fn distance(query: &str, name: &str) -> Option<usize> {
    let typed = letters(query);
    if typed.len() < 3 {
        return None;
    }
    let budget = (typed.len() / 3).max(1);
    std::iter::once(name)
        .chain(name.split(|c: char| !c.is_alphanumeric()))
        .map(letters)
        .filter(|w| !w.is_empty())
        .filter_map(|w| edits(&typed, &w, budget))
        .min()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hl(query: &str, name: &str) -> Vec<String> {
        find(query, name)
            .expect("matches")
            .ranges
            .iter()
            .map(|&(s, e)| name[s..e].to_owned())
            .collect()
    }

    #[test]
    fn word_starts_beat_insides_and_highlight_what_matched() {
        let start = find("flam", "Cocaine Flamingos").unwrap();
        let inside = find("ming", "Cocaine Flamingos").unwrap();
        assert!(start.score > inside.score);
        assert_eq!(hl("flam", "Cocaine Flamingos"), ["Flam"]);
        assert_eq!(hl("coc fla", "Cocaine Flamingos"), ["Coc", "Fla"]);
    }

    #[test]
    fn typos_in_longer_words_are_forgiven() {
        assert!(find("zentrno", "Zentorno").is_some(), "a letter left out");
        assert!(
            find("zentonro", "Zentorno").is_some(),
            "two letters swapped"
        );
        assert!(find("flamingso", "Cocaine Flamingos").is_some());
        assert!(find("car", "Thrax").is_none(), "short words must be exact");
        let exact = find("zentorno", "Zentorno").unwrap();
        let typo = find("zentrno", "Zentorno").unwrap();
        assert!(exact.score > typo.score);
    }

    #[test]
    fn letters_in_order_still_match_from_a_word_start() {
        assert!(find("thx", "Thrax").is_some());
        assert!(find("hx", "Thrax").is_none());
        assert_eq!(hl("pc", "Playing Cards"), ["P", "C"], "initials are marked");
    }

    #[test]
    fn only_contiguous_runs_are_marked() {
        assert_eq!(
            hl("thx", "Thrax"),
            ["Th"],
            "a lone letter mid-word is not marked"
        );
        assert_eq!(hl("thra", "Truffade Thrax"), ["Thra"]);
    }

    #[test]
    fn scattered_letters_may_not_jump_across_words() {
        assert!(
            find("vitelo", "Hunt Vice City Club de Fútbol").is_none(),
            "v-i in Vice, t in City, e in de…: too scattered to mean anything"
        );
        assert!(find("vitelo", "Dante's Vitello").is_some());
    }

    #[test]
    fn a_word_start_beats_a_linking_word() {
        let thrax = find("th", "Truffade Thrax").unwrap();
        let bridges = find("th", "Under the Bridges").unwrap();
        assert!(thrax.score > bridges.score);
        assert!(
            find("th", "Thrax").unwrap().score > thrax.score,
            "the name's start wins"
        );
    }

    #[test]
    fn a_typo_marks_the_whole_word() {
        assert_eq!(hl("vitelo", "Pegassi Vitello"), ["Vitello"]);
        let vitello = find("vitelo", "Pegassi Vitello").unwrap();
        assert!(vitello.score > 0);
    }

    #[test]
    fn one_word_gets_a_name_s_typo_budget() {
        assert!(find("zentrno", "Pegassi Zentorno").is_some());
        assert!(
            find("zntrno", "Pegassi Zentorno").is_some(),
            "two letters left out"
        );
        assert!(
            find("zntrno zz", "Pegassi Zentorno").is_none(),
            "one word among several"
        );
    }

    #[test]
    fn closest_names_are_a_few_edits_away() {
        assert_eq!(
            distance("zentrono", "Pegassi Zentorno"),
            Some(1),
            "two letters swapped"
        );
        assert_eq!(distance("zentxrnx", "Pegassi Zentorno"), Some(2));
        assert_eq!(distance("qqqqqq", "Pegassi Zentorno"), None);
        assert_eq!(distance("ab", "Ab"), None, "too short to guess");
    }

    #[test]
    fn accents_and_case_fold_and_ranges_are_bytes_of_the_name() {
        assert_eq!(hl("cafe", "Café Ñandú"), ["Café"]);
        assert_eq!(hl("nandu", "Café Ñandú"), ["Ñandú"]);
    }

    #[test]
    fn every_word_must_match_and_empty_matches_all() {
        assert!(find("super zzz", "Super Diamond").is_none());
        assert_eq!(find("", "Anything").map(|m| m.ranges.len()), Some(0));
    }

    #[test]
    fn edit_distance_stops_early() {
        let a: Vec<char> = "kitten".chars().collect();
        let b: Vec<char> = "sitting".chars().collect();
        assert_eq!(edits(&a, &b, 3), Some(3));
        assert_eq!(edits(&a, &b, 2), None);
    }
}
