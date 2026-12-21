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

/// Edits allowed in a typed word of this many letters.
fn typos_allowed(len: usize) -> usize {
    match len {
        0..=3 => 0,
        4..=7 => 1,
        _ => 2,
    }
}

/// Optimal string alignment distance (Damerau–Levenshtein without repeated edits), stopping
/// early once it passes `max`.
fn edits(a: &[char], b: &[char], max: usize) -> Option<usize> {
    let (n, m) = (a.len(), b.len());
    if n.abs_diff(m) > max {
        return None;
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

/// One typed word in the folded name: (score, folded index range).
fn word_match(word: &[char], text: &[Ch], starts: &[usize]) -> Option<(i32, Vec<(usize, usize)>)> {
    let n = word.len();
    let chars: Vec<char> = text.iter().map(|c| c.c).collect();
    let at = |i: usize| i + n <= chars.len() && chars[i..i + n] == *word;
    // A word start, the best: the earlier the better.
    if let Some(&i) = starts.iter().find(|&&i| at(i)) {
        let whole = i + n == chars.len() || !is_word_char(chars[i + n]);
        let score = 100 + if whole { 20 } else { 0 } - (i as i32).min(30);
        return Some((score, vec![(i, i + n)]));
    }
    // Inside a word.
    if let Some(i) = (0..chars.len()).find(|&i| at(i)) {
        return Some((60 - (i as i32).min(30), vec![(i, i + n)]));
    }
    // A typo in a word of the name: compare against each word's prefix of about the same length.
    let allowed = typos_allowed(n);
    if allowed > 0 {
        let mut best: Option<(usize, usize, usize)> = None;
        for &s in starts {
            let end_of_word = (s..chars.len())
                .find(|&j| !is_word_char(chars[j]))
                .unwrap_or(chars.len());
            for len in n.saturating_sub(allowed)..=(n + allowed) {
                if len == 0 || s + len > end_of_word {
                    continue;
                }
                if let Some(d) = edits(word, &chars[s..s + len], allowed)
                    && best.is_none_or(|(bd, _, _)| d < bd)
                {
                    best = Some((d, s, s + len));
                }
            }
        }
        if let Some((d, s, e)) = best {
            return Some((40 - 10 * d as i32, vec![(s, e)]));
        }
    }
    // Its letters in order, starting at a word start.
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut j = 0;
    let first = starts.iter().find(|&&s| chars[s] == word[0]).copied()?;
    for (i, &c) in chars.iter().enumerate().skip(first) {
        if j < n && c == word[j] {
            match ranges.last_mut() {
                Some(last) if last.1 == i => last.1 = i + 1,
                _ => ranges.push((i, i + 1)),
            }
            j += 1;
        }
    }
    (j == n && n >= 2).then(|| (20 - ranges.len() as i32 * 2, ranges))
}

/// Matches what was typed against a name. Every word must match; `None` when one does not.
/// An empty query matches everything with score 0.
pub fn find(query: &str, name: &str) -> Option<Match> {
    let text = fold(name);
    let starts = word_starts(&text);
    let mut score = 0;
    let mut folded: Vec<(usize, usize)> = Vec::new();
    for word in query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        let word: Vec<char> = fold(word).into_iter().map(|c| c.c).collect();
        let (s, r) = word_match(&word, &text, &starts)?;
        score += s;
        folded.extend(r);
    }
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
        assert_eq!(hl("thx", "Thrax"), ["Th", "x"]);
        assert!(find("hx", "Thrax").is_none());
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
