//! « Perhaps you meant … » : the name nearest to one which is not there, found as PostgREST finds it, with the library
//! `fuzzyset` 0.2.4. Two names are near when they share pieces of three letters (else of two) ; of the fifty nearest, the one with the
//! fewest letters to change wins.

use std::collections::HashMap;

/// How near a name has to be where nobody says it (`getOne`).
pub const LEAST: f64 = 0.33;

/// The names of a set which are near a word, the nearest first, each with how near it is (1 : the same, but for the size of its
/// letters).
#[must_use]
pub fn near(names: &[String], word: &str, least: f64) -> Vec<(f64, String)> {
    let word = word.to_lowercase();
    // (A name which comes twice counts once.)
    let mut known: Vec<(String, &String)> = Vec::new();
    for name in names {
        let small = name.to_lowercase();
        if known.iter().all(|(had, _)| *had != small) {
            known.push((small, name));
        }
    }
    if let Some((_, name)) = known.iter().find(|(small, _)| *small == word) {
        return vec![(1.0, (*name).clone())];
    }
    [3, 2]
        .into_iter()
        .map(|size| by_pieces(&known, &word, size, least))
        .find(|found| !found.is_empty())
        .unwrap_or_default()
}

/// The nearest name.
#[must_use]
pub fn nearest(names: &[String], word: &str, least: f64) -> Option<String> {
    near(names, word, least).into_iter().next().map(|(_, name)| name)
}

fn by_pieces(known: &[(String, &String)], word: &str, size: usize, least: f64) -> Vec<(f64, String)> {
    let asked = pieces(word, size);
    let length = |pieces: &HashMap<String, f64>| pieces.values().map(|count| count * count).sum::<f64>().sqrt();
    // (Of two which are as near, the later one comes first, as the library lists them.)
    let mut found: Vec<(f64, usize)> = known
        .iter()
        .enumerate()
        .rev()
        .filter_map(|(at, (small, _))| {
            let own = pieces(small, size);
            let shared: f64 = asked.iter().filter_map(|(piece, count)| Some(count * own.get(piece)?)).sum();
            (shared > 0.0).then(|| (shared / (length(&asked) * length(&own)), at))
        })
        .collect();
    let by_score = |a: &(f64, usize), b: &(f64, usize)| b.0.total_cmp(&a.0);
    found.sort_by(by_score);
    found.truncate(50);
    for (score, at) in &mut found {
        *score = alike(&known[*at].0, word);
    }
    found.sort_by(by_score);
    found.into_iter().filter(|(score, _)| *score >= least).map(|(score, at)| (score, known[at].1.clone())).collect()
}

/// The pieces of a word between two `-`, and how often each comes. What is neither a letter, a digit, a space nor a comma is left out.
fn pieces(word: &str, size: usize) -> HashMap<String, f64> {
    let kept = word.chars().filter(|letter| letter.is_alphanumeric() || matches!(letter, ' ' | ','));
    let mut letters: Vec<char> = std::iter::once('-').chain(kept).chain(std::iter::once('-')).collect();
    letters.resize(letters.len().max(size), '-');
    let mut counts = HashMap::new();
    for piece in letters.windows(size) {
        *counts.entry(piece.iter().collect()).or_insert(0.0) += 1.0;
    }
    counts
}

/// How alike two words are : 1 less the letters to change, of the longer one.
fn alike(a: &str, b: &str) -> f64 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let longest = a.len().max(b.len());
    if longest == 0 {
        return 1.0;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, letter) in a.iter().enumerate() {
        let mut above_left = row[0];
        row[0] = i + 1;
        for (j, other) in b.iter().enumerate() {
            let changed = above_left + usize::from(letter != other);
            above_left = row[j + 1];
            row[j + 1] = changed.min(above_left + 1).min(row[j] + 1);
        }
    }
    1.0 - row[b.len()] as f64 / longest as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(all: &[&str]) -> Vec<String> {
        all.iter().map(|name| (*name).to_owned()).collect()
    }

    /// The examples of PostgREST's own documentation of its hints.
    #[test]
    fn the_nearest_name_is_the_one_postgrest_says() {
        let tables = names(&["directors", "roles", "actors"]);
        assert_eq!(nearest(&tables, "role", LEAST).as_deref(), Some("roles"));
        assert_eq!(nearest(&tables, "noclosealternative", LEAST), None);
        assert_eq!(nearest(&names(&["test", "another"]), "testt", 0.75).as_deref(), Some("test"));
        assert_eq!(nearest(&names(&["test", "another"]), "other", 0.75), None);
        let ways = names(&["(name, param, val)", "(attr, id)"]);
        assert_eq!(nearest(&ways, "(nam, pqaram, vall)", LEAST).as_deref(), Some("(name, param, val)"));
        assert_eq!(nearest(&ways, "(id)", LEAST).as_deref(), Some("(attr, id)"));
        assert_eq!(nearest(&ways, "(noclosealternative)", LEAST), None);
        assert_eq!(nearest(&names(&["(a)", "(a, b)", "(a, c)"]), "(a, d)", LEAST).as_deref(), Some("(a, c)"));
    }

    #[test]
    fn the_same_name_in_other_letters_is_the_whole_match() {
        assert_eq!(near(&names(&["Authors", "books"]), "AUTHORS", LEAST), [(1.0, "Authors".to_owned())]);
        assert!(near(&[], "x", LEAST).is_empty());
        assert!(near(&names(&["a"]), "", LEAST).is_empty());
    }
}
