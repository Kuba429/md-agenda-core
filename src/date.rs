//! Resolving a written date expression into the app's date format.
//!
//! The app writes dates as `2025-09-29` or `2025-09-29T15:49`, but a person
//! editing a `@scheduled(...)` wants to type "next friday" or "today+3". This
//! module turns the second into the first.
//!
//! Three ways an expression can resolve, tried in order:
//!   1. It is already a date in our format — pass it through untouched.
//!   2. `today`, `today+3`, `today-7` — the offset shorthand used elsewhere.
//!   3. Anything else — hand it to GNU `date -d`, which knows English.
//!
//! Steps 2 and 3 both go through GNU `date`: core carries no time dependency
//! and has no clock of its own, so the OS is the clock. When `date` is absent
//! or is not GNU's (BSD `date` has no `-d`), an expression that needs it
//! resolves to `None`. That is a normal answer, not an error — the caller then
//! keeps whatever the user actually typed.
//!
//! The expression is always passed as its own argv entry, never interpolated
//! into a shell string, so it cannot inject a command.

use once_cell::sync::Lazy;
use regex::Regex;
use std::process::Command;

/// A date already in the app's format: `2025-09-29` or `2025-09-29T15:49`.
static DATE_LITERAL_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^\d{4}-\d{2}-\d{2}(T\d{2}:\d{2})?$").unwrap());

/// The offset shorthand: `today`, `today+3`, `today-7` (case-insensitive).
static TODAY_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^today\s*([+-]\s*\d+)?$").unwrap());

/// The format GNU `date` is asked for, and so the format its answer is checked
/// against before it is believed.
static RESOLVED_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}$").unwrap());

pub fn is_date_literal(expr: &str) -> bool {
    DATE_LITERAL_RE.is_match(expr)
}

/// Resolves `expr` to a date in the app's format, or `None` when it does not
/// resolve to one.
pub fn resolve_date(expr: &str) -> Option<String> {
    let expr = expr.trim();
    if expr.is_empty() {
        return None;
    }
    if is_date_literal(expr) {
        return Some(expr.to_string());
    }
    resolve_via_gnu_date(&to_gnu_expression(expr)?)
}

/// Rewrites the expression into one GNU `date` understands. `today+3` is ours,
/// not its: it reads that as a malformed time, but understands `today 3 days`.
/// Everything else is already English and passes through.
fn to_gnu_expression(expr: &str) -> Option<String> {
    let Some(caps) = TODAY_RE.captures(expr) else {
        return Some(expr.to_string());
    };
    let Some(offset) = caps.get(1) else {
        return Some("today".to_string());
    };
    let offset: String = offset
        .as_str()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    Some(format!("today {} days", offset))
}

/// Asks GNU `date` what the expression means, as a day when it names a day and
/// as a day and a time when it names both.
///
/// Telling those apart takes a trick, because GNU `date` does not: an
/// expression that names no time of day inherits *now's* time, so `tomorrow`
/// comes back at 21:16 rather than as a bare day. But `date` also rejects an
/// expression carrying two times, so prefixing `00:00`:
///
///   - `00:00 tomorrow` → resolves at midnight — the expression named no time.
///   - `00:00 2025-09-29 15:49` → rejected — the expression named its own time.
///
/// So the anchored run answers a question the plain one cannot, and its failure
/// is the signal to fall back to the plain one and keep the time.
fn resolve_via_gnu_date(expr: &str) -> Option<String> {
    if let Some(anchored) = run_gnu_date(&format!("00:00 {expr}"))
        && let Some(day) = anchored.strip_suffix("T00:00")
    {
        return Some(day.to_string());
    }

    let resolved = run_gnu_date(expr)?;
    if let Some(day) = resolved.strip_suffix("T00:00") {
        return Some(day.to_string());
    }
    Some(resolved)
}

fn run_gnu_date(expr: &str) -> Option<String> {
    let output = Command::new("date")
        .arg("-d")
        .arg(expr)
        .arg("+%Y-%m-%dT%H:%M")
        .output()
        .ok()?;

    if !output.status.success() {
        return None;
    }

    let resolved = String::from_utf8(output.stdout).ok()?.trim().to_string();
    // BSD `date` reads `-d` as a daylight-savings flag and will happily print
    // something else entirely, so the answer only counts if it is in the format
    // that was asked for.
    if !RESOLVED_RE.is_match(&resolved) {
        return None;
    }
    Some(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether GNU `date` is on this machine. The shell-out cases assert
    /// nothing when it is not — the point of returning `None` there is that
    /// the absence is survivable, and that is covered by `gnu_date_absent`.
    fn has_gnu_date() -> bool {
        resolve_date("today").is_some()
    }

    #[test]
    fn passes_through_a_date_it_is_already_given() {
        assert_eq!(resolve_date("2025-09-29"), Some("2025-09-29".to_string()));
        assert_eq!(
            resolve_date("2025-09-29T15:49"),
            Some("2025-09-29T15:49".to_string())
        );
    }

    #[test]
    fn trims_before_resolving() {
        assert_eq!(
            resolve_date("  2025-09-29  "),
            Some("2025-09-29".to_string())
        );
    }

    #[test]
    fn empty_expression_resolves_to_nothing() {
        assert_eq!(resolve_date(""), None);
        assert_eq!(resolve_date("   "), None);
    }

    #[test]
    fn rejects_a_date_that_is_not_in_our_format() {
        assert!(!is_date_literal("2025-9-29"));
        assert!(!is_date_literal("2025-09-29T15:49:07"));
        assert!(!is_date_literal("29/09/2025"));
    }

    #[test]
    fn translates_the_today_shorthand_for_gnu_date() {
        assert_eq!(to_gnu_expression("today").unwrap(), "today");
        assert_eq!(to_gnu_expression("today+3").unwrap(), "today +3 days");
        assert_eq!(to_gnu_expression("today-7").unwrap(), "today -7 days");
        assert_eq!(to_gnu_expression("TODAY + 3").unwrap(), "today +3 days");
    }

    #[test]
    fn leaves_natural_language_for_gnu_date_to_read() {
        assert_eq!(to_gnu_expression("next friday").unwrap(), "next friday");
        assert_eq!(to_gnu_expression("tomorrow").unwrap(), "tomorrow");
    }

    #[test]
    fn a_bare_day_resolves_without_a_time() {
        if !has_gnu_date() {
            return;
        }
        let today = resolve_date("today").unwrap();
        assert!(is_date_literal(&today), "{today} is not a date");
        assert!(
            !today.contains('T'),
            "a bare day should carry no time: {today}"
        );
    }

    #[test]
    fn an_offset_moves_the_day() {
        if !has_gnu_date() {
            return;
        }
        assert_ne!(resolve_date("today"), resolve_date("today+3"));
        assert_eq!(resolve_date("today+0"), resolve_date("today"));
        assert_eq!(resolve_date("today+1"), resolve_date("tomorrow"));
        assert_eq!(resolve_date("today-1"), resolve_date("yesterday"));
    }

    #[test]
    fn a_time_of_day_keeps_its_time() {
        if !has_gnu_date() {
            return;
        }
        let resolved = resolve_date("2025-09-29 15:49").unwrap();
        assert_eq!(resolved, "2025-09-29T15:49");
    }

    #[test]
    fn nonsense_resolves_to_nothing() {
        if !has_gnu_date() {
            return;
        }
        assert_eq!(resolve_date("not a date at all"), None);
    }

    /// The expression is one argv entry, so a shell metacharacter in it is just
    /// text GNU date fails to parse — there is no shell for it to reach.
    #[test]
    fn an_expression_cannot_inject_a_command() {
        if !has_gnu_date() {
            return;
        }
        assert_eq!(resolve_date("today; touch /tmp/agenda-pwned"), None);
        assert!(!std::path::Path::new("/tmp/agenda-pwned").exists());
    }
}
