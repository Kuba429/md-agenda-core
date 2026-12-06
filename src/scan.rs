//! The vault scan: every file of the source, read once, kept when a prefilter matches.
//!
//! One walker for the callers that look for lines: the files are `source.list_files()`
//! (one answer to "which files are the vault", for every source), read in parallel,
//! and a file the prefilter never matches is dropped before any line work.
//! What the scan hands out arrives in file order; sorting is the caller's job.

use std::collections::HashSet;

use rayon::prelude::*;
use regex::Regex;

use crate::code_block::code_lines;
use crate::fs_utils::split_lines_lossy;
use crate::outline::Outline;
use crate::source::VaultSource;

/// A file that held a match for the prefilter, with its lines.
pub struct ScannedFile {
    pub file: String,
    pub lines: Vec<String>,
}

impl ScannedFile {
    /// The 0-based indices of the lines `regex` matches.
    pub fn matching_lines(&self, regex: &Regex) -> Vec<usize> {
        self.lines
            .iter()
            .enumerate()
            .filter(|(_, line)| regex.is_match(line))
            .map(|(index, _)| index)
            .collect()
    }

    /// Which lines sit inside a fenced code block.
    pub fn code_mask(&self) -> Vec<bool> {
        code_lines(&self.lines)
    }

    pub fn outline(&self) -> Outline {
        Outline::of(&self.lines)
    }
}

/// The files of `source` whose content `prefilter` matches, in `list_files` order.
pub fn scan(source: &VaultSource, prefilter: &Regex) -> Vec<ScannedFile> {
    scan_among(source, |_| true, |content| prefilter.is_match(content))
}

/// `scan`, reading only `files` — those of them the vault lists, in `list_files` order.
pub fn scan_files(source: &VaultSource, files: &[String], prefilter: &Regex) -> Vec<ScannedFile> {
    let wanted: HashSet<&str> = files.iter().map(String::as_str).collect();
    scan_among(
        source,
        |file| wanted.contains(file),
        |content| prefilter.is_match(content),
    )
}

/// Every file of `source`, in `list_files` order: for a caller that wants each one.
pub fn scan_every(source: &VaultSource) -> Vec<ScannedFile> {
    scan_among(source, |_| true, |_| true)
}

fn scan_among(
    source: &VaultSource,
    named: impl Fn(&str) -> bool,
    keep: impl Fn(&str) -> bool + Sync,
) -> Vec<ScannedFile> {
    source
        .list_files()
        .into_iter()
        .filter(|file| named(file))
        .collect::<Vec<_>>()
        .into_par_iter()
        .filter_map(|file| {
            let content = source.read_string(&file)?;
            if !keep(&content) {
                return None;
            }
            let lines = split_lines_lossy(content.as_bytes());
            Some(ScannedFile { file, lines })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempVault;
    use std::collections::BTreeMap;

    fn files(found: &[ScannedFile]) -> Vec<&str> {
        found.iter().map(|f| f.file.as_str()).collect()
    }

    fn word(w: &str) -> Regex {
        Regex::new(w).unwrap()
    }

    #[test]
    fn a_directory_yields_the_markdown_files_that_match_in_order() {
        let v = TempVault::new(&[
            ("b.md", "- TODO beta\n"),
            ("a.md", "- TODO beta\n"),
            ("c.md", "- TODO gamma\n"),
            ("n.txt", "- TODO beta\n"),
        ]);
        let found = scan(&v.config.source, &word("beta"));
        assert_eq!(files(&found), vec!["a.md", "b.md"]);
        assert_eq!(found[0].matching_lines(&word("beta")), vec![0]);
    }

    #[test]
    fn an_overlay_scans_its_held_content_and_not_the_stale_disk_copy() {
        let v = TempVault::new(&[("a.md", "- TODO old\n"), ("b.md", "- TODO old\n")]);
        let held: BTreeMap<String, String> =
            [("a.md".to_string(), "- TODO new\n".to_string())].into();
        let source = VaultSource::Overlay(std::sync::Arc::new(
            crate::source::Overlay::new(v.path().to_path_buf(), held).unwrap(),
        ));
        assert_eq!(files(&scan(&source, &word("old"))), vec!["b.md"]);
        assert_eq!(files(&scan(&source, &word("new"))), vec!["a.md"]);
    }

    #[test]
    fn scanning_every_file_keeps_those_with_no_match_too() {
        let v = TempVault::new(&[("b.md", "x\n"), ("a.md", "y\n")]);
        assert_eq!(files(&scan_every(&v.config.source)), vec!["a.md", "b.md"]);
    }

    #[test]
    fn memory_scans_every_file_it_was_handed() {
        let files_in: BTreeMap<String, String> = [
            ("a.md".to_string(), "- TODO x\n".to_string()),
            ("n.txt".to_string(), "- TODO x\r\n".to_string()),
        ]
        .into();
        let source = VaultSource::Memory(files_in);
        let found = scan(&source, &word("TODO"));
        assert_eq!(files(&found), vec!["a.md", "n.txt"]);
        assert_eq!(found[1].lines, vec!["- TODO x"]);
    }

    #[test]
    fn the_code_mask_marks_the_lines_inside_a_fence() {
        let source = VaultSource::Memory(
            [(
                "a.md".to_string(),
                "```\n- TODO in code\n```\n- TODO out\n".to_string(),
            )]
            .into(),
        );
        let found = scan(&source, &word("TODO"));
        assert_eq!(found[0].code_mask(), vec![false, true, true, false]);
    }
}
