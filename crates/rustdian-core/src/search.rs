//! Búsqueda fuzzy por nombre (`nucleo-matcher`). La búsqueda en el texto está en `query.rs`.

use std::path::{Path, PathBuf};

use nucleo_matcher::pattern::{AtomKind, CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};


/// Entrada plana de archivo visible del vault para el Quick Switcher (`Ctrl+O`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultFileEntry {
    pub path: PathBuf,
    pub display_name: String,
    pub relative_path: String,
    pub parent_folder: String,
}

/// The files that the settings keep out of searches.
#[derive(Debug, Clone, Default)]
pub struct Excluded {
    patterns: Vec<regex::Regex>,
}

impl Excluded {
    /// Each rule is how a path of the vault starts, or a `/pattern/`. A pattern that cannot be read matches nothing.
    pub fn new(rules: &[String]) -> Self {
        let patterns = rules.iter().map(|rule| rule.trim()).filter(|rule| !rule.is_empty()).filter_map(|rule| {
            let pattern = rule.strip_prefix('/').and_then(|rule| rule.strip_suffix('/')).filter(|rule| !rule.is_empty());
            let pattern = pattern.map_or_else(|| format!("^{}", regex::escape(rule)), str::to_owned);
            regex::RegexBuilder::new(&pattern).case_insensitive(true).build().ok()
        });
        Self { patterns: patterns.collect() }
    }

    /// `path` goes from the vault, with `/`.
    pub fn contains(&self, path: &str) -> bool {
        self.patterns.iter().any(|pattern| pattern.is_match(path))
    }
}

impl VaultFileEntry {
    pub(crate) fn new(path: &Path, display_name: &str, relative_path: &Path) -> Self {
        Self {
            path: path.to_path_buf(),
            display_name: display_name.into(),
            relative_path: relative_path.display().to_string(),
            parent_folder: relative_path.parent().map(|p| p.display().to_string()).unwrap_or_default(),
        }
    }

    pub fn matches_name(&self, query: &str) -> bool {
        self.display_name.eq_ignore_ascii_case(query)
            || self.relative_path.eq_ignore_ascii_case(query)
            || self.path.file_name().and_then(|name| name.to_str())
                .is_some_and(|name| name.eq_ignore_ascii_case(query))
    }
}

/// Resultado de coincidencia fuzzy con puntaje y posiciones de caracteres coincidentes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FuzzyMatch {
    pub score: u32,
    pub matched_char_indices: Vec<usize>,
}

/// Ejecuta coincidencia fuzzy con `nucleo-matcher` sobre un texto candidato.
pub fn fuzzy_match(candidate: &str, query: &str) -> Option<FuzzyMatch> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Some(FuzzyMatch {
            score: 0,
            matched_char_indices: Vec::new(),
        });
    }
    let mut matcher = Matcher::new(Config::DEFAULT);
    // Not `parse`, which gives a meaning to `!`, `^`, `$` and `'`.
    let pattern = Pattern::new(trimmed, CaseMatching::Ignore, Normalization::Smart, AtomKind::Fuzzy);
    let mut buffer = Vec::new();
    let mut indices = Vec::new();
    let score = pattern.indices(Utf32Str::new(candidate, &mut buffer), &mut matcher, &mut indices)?;
    indices.sort_unstable();
    indices.dedup();
    let mut matched: Vec<_> = indices.into_iter().map(|at| at as usize).collect();
    leftmost(candidate, &mut matched);
    Some(FuzzyMatch { score, matched_char_indices: matched })
}

/// The matcher may choose a later repetition of the same word start; the first one is shown.
fn leftmost(candidate: &str, matched: &mut [usize]) {
    let (Some(&first), Some(&last)) = (matched.first(), matched.last()) else { return };
    if last + 1 - first != matched.len() {
        return;
    }
    let text: Vec<char> = candidate.chars().map(|ch| ch.to_lowercase().next().unwrap_or(ch)).collect();
    let starts_word = |at: usize| at == 0 || !text[at - 1].is_alphanumeric();
    let found = text
        .windows(matched.len())
        .enumerate()
        .position(|(at, part)| part == &text[first..=last] && starts_word(at) == starts_word(first));
    if let Some(found) = found {
        for (offset, at) in matched.iter_mut().enumerate() {
            *at = found + offset;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_are_searched_as_they_are_and_accents_do_not_matter() {
        assert!(fuzzy_match("!Manual.pdf", "!man").is_some());
        assert!(fuzzy_match("Otro.pdf", "!man").is_none());
        assert_eq!(fuzzy_match("Vista gráfica: Abrir gráfico local", "graf").unwrap().matched_char_indices, [6, 7, 8, 9]);
    }

    #[test]
    fn excluded_files_are_paths_or_patterns() {
        let rules = ["Archivo/".into(), "/^diario-\\d+/".into(), " ".into(), "/(/".into()];
        let excluded = Excluded::new(&rules);
        assert!(excluded.contains("archivo/viejo.md"));
        assert!(excluded.contains("Diario-12.md"));
        assert!(!excluded.contains("Otro/Archivo/viejo.md"));
        assert!(!excluded.contains("diario.md"));
        assert!(!Excluded::new(&[]).contains("x.md"));
    }
}
