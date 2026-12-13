//! Reading and writing vault files as lines.
//!
//! # What a write guarantees
//!
//! A file is read into `Vec<String>` and written back whole (`OutlinedFile` holds
//! every line and rewrites all of them when any task in the file changes), so the
//! representation *is* the format. Anything a `Vec<String>` cannot carry is
//! normalised on the next write, and this is deliberate — the alternative is
//! keeping the original bytes beside the lines and rewriting only the changed
//! span, which would change the crate's central data structure and every caller
//! that indexes `lines`. A markdown vault is text; the trade is worth naming
//! rather than hiding:
//!
//! - **Line endings become `\n`.** A CRLF file is read correctly (the `\r` is
//!   stripped) and written back with LF.
//! - **The file ends with a newline.** `lines_content` terminates every line,
//!   so a file that had no final newline gains one.
//! - **Undecodable bytes become `U+FFFD`.** They are *not* dropped — see
//!   `split_lines_lossy`, where that bug lived.
//!
//! What is guaranteed is the thing that matters: the **number of lines and their
//! order never change** across a read/write cycle. A line is never lost.
//!
//! **A write replaces the file whole or not at all** (`write_atomic`): the bytes go
//! to a temporary file beside it, are flushed to disk, and are renamed over it. A
//! crash or a full disk mid-write leaves the old file, never a truncated one.

use std::fs::{self, File};
use std::io::Result;
use std::io::Write;
use std::path::Path;

pub fn file_lines_get_result(filename: &str) -> Result<Vec<String>> {
    Ok(split_lines_lossy(&fs::read(filename)?))
}

/// Splits a file's bytes into lines, decoding each one lossily.
///
/// Deliberately *not* `BufRead::lines()`. That yields an `Err` for a line which
/// is not valid UTF-8, and the `filter_map(Result::ok)` this used to end in
/// silently **dropped** such a line. Since `OutlinedFile` holds every line of a
/// file and writes all of them back on any mutation, a line dropped at read time
/// is a line deleted from the user's vault the next time any task in that file
/// changes — and nothing else holds a copy of it.
///
/// Decoding lossily keeps the line: one bad byte becomes U+FFFD, which is
/// visible and recoverable, where a missing line is neither. It is still a
/// change to the bytes on a rewrite — reading and writing byte-exactly would
/// mean giving up `Vec<String>` as the file representation, which is a larger
/// question than this bug (decision C1 in `.agent/TODO.md`).
///
/// Line splitting matches `BufRead::lines()` exactly: `\r\n` and `\n` both end a
/// line, a trailing newline ends the last line rather than starting an empty
/// one, and an empty file has no lines at all.
///
/// A byte-order mark is the file's, not its first line's: it is left out, or the
/// line it opens would be no bullet. `OutlinedFile` puts it back on a write.
pub(crate) fn split_lines_lossy(bytes: &[u8]) -> Vec<String> {
    let bytes = bytes.strip_prefix(BOM.as_bytes()).unwrap_or(bytes);
    if bytes.is_empty() {
        return vec![];
    }

    let mut lines: Vec<String> = bytes
        .split(|b| *b == b'\n')
        .map(|line| String::from_utf8_lossy(line.strip_suffix(b"\r").unwrap_or(line)).into_owned())
        .collect();

    if bytes.last() == Some(&b'\n') {
        lines.pop();
    }

    lines
}

/// The byte-order mark a file may open with.
pub(crate) const BOM: &str = "\u{feff}";

/// A file's content from its lines: each one ended by `\n`.
pub(crate) fn lines_content(lines: &[String]) -> String {
    let mut data = String::new();
    for line in lines {
        data.push_str(line);
        data.push('\n');
    }
    data
}

/// Replaces `path` with `bytes` whole or not at all: written to a temporary file
/// in the same directory, flushed, then renamed over it. A symlink is followed, so
/// the file it points at is replaced rather than the link, and an existing file's
/// permissions are kept.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let target = match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => fs::canonicalize(path)?,
        _ => path.to_path_buf(),
    };
    let dir = match target.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => Path::new(".").to_path_buf(),
    };
    let name = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temporary = dir.join(format!(".{name}.{}.tmp", std::process::id()));

    let written = (|| {
        let mut file = File::create(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        if let Ok(meta) = fs::metadata(&target) {
            fs::set_permissions(&temporary, meta.permissions())?;
        }
        fs::rename(&temporary, &target)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::NamedTempFile;

    #[test]
    fn test_write_atomic_replaces_and_leaves_no_temporary() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("note.md");
        fs::write(&path, "old\n").unwrap();

        write_atomic(&path, b"new\n").unwrap();

        assert_eq!(fs::read_to_string(&path).unwrap(), "new\n");
        let names: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, vec![std::ffi::OsString::from("note.md")]);
    }

    #[cfg(unix)]
    #[test]
    fn test_write_atomic_keeps_permissions_and_follows_a_symlink() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real.md");
        let link = dir.path().join("link.md");
        fs::write(&real, "old\n").unwrap();
        fs::set_permissions(&real, fs::Permissions::from_mode(0o600)).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();

        write_atomic(&link, b"new\n").unwrap();

        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::read_to_string(&real).unwrap(), "new\n");
        let mode = fs::metadata(&real).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    /// A line the reader cannot decode must not vanish.
    ///
    /// `file_lines_get_result` feeds `OutlinedFile`, which holds the whole file in
    /// `lines` and writes all of it back on any mutation. So a line silently
    /// dropped at read time is a line **deleted from the user's vault** the next
    /// time any task in that file changes state — the file is the source of
    /// truth, and nothing else holds a copy of what was dropped.
    #[test]
    fn test_undecodable_line_survives_a_read() {
        let mut file = NamedTempFile::new().unwrap();
        // 0xFF is not valid UTF-8 in any position.
        file.write_all(b"- TODO first\n- caf\xFF latin-1\n- TODO third\n")
            .unwrap();
        file.flush().unwrap();

        let lines = file_lines_get_result(file.path().to_str().unwrap()).unwrap();

        assert_eq!(
            lines.len(),
            3,
            "a file of three lines must read back as three lines, got {:?}",
            lines
        );
        assert_eq!(lines[0], "- TODO first");
        assert_eq!(lines[2], "- TODO third");
    }

    /// Line splitting must stay byte-for-byte what `BufRead::lines()` did, or
    /// every file in the vault gains or loses a trailing line on the next write.
    #[test]
    fn test_line_splitting_matches_bufread() {
        let cases: &[(&[u8], &[&str])] = &[
            (b"", &[]),
            (b"a", &["a"]),
            (b"a\n", &["a"]),
            (b"a\nb", &["a", "b"]),
            (b"a\nb\n", &["a", "b"]),
            (b"\n", &[""]),
            (b"a\n\nb\n", &["a", "", "b"]),
            (b"a\r\nb\r\n", &["a", "b"]),
            (b"\xEF\xBB\xBF- a\n", &["- a"]),
            (b"\xEF\xBB\xBF", &[]),
            (b"- a\n\xEF\xBB\xBF- b\n", &["- a", "\u{feff}- b"]),
        ];

        for (bytes, expected) in cases {
            assert_eq!(
                split_lines_lossy(bytes),
                *expected,
                "input {:?}",
                String::from_utf8_lossy(bytes)
            );
        }
    }
}
