//! Unified diff parser.
//!
//! Supports two inputs:
//! * full `git diff` output (multiple files with `diff --git` headers), and
//! * a single file's hunks-only patch as returned by the GitHub PR files API
//!   (`patch`) and GitLab MR diffs API (`diff`), via [`parse_file_patch`].

use crate::models::{DiffFile, DiffLine, FileStatus, Hunk, LineKind, ParsedDiff};
use once_cell::sync::Lazy;
use regex::Regex;

static HUNK_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@ ?(.*)$").unwrap());

/// Parse the hunks of a single file patch (no file headers).
pub fn parse_file_patch(
    patch: &str,
    old_path: Option<String>,
    new_path: Option<String>,
    status: FileStatus,
) -> DiffFile {
    let mut file = DiffFile {
        old_path,
        new_path,
        status,
        is_binary: false,
        patch_missing: patch.trim().is_empty(),
        hunks: vec![],
        additions: 0,
        deletions: 0,
        warnings: vec![],
    };
    let lines: Vec<&str> = split_lines(patch);
    let mut position: u32 = 0;
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i];
        if l.starts_with("@@") {
            i = parse_hunk(&lines, i, &mut file, &mut position);
        } else {
            i += 1;
        }
    }
    file
}

/// Parse a complete multi-file unified diff (`git diff` format).
pub fn parse_unified_diff(text: &str) -> ParsedDiff {
    let lines = split_lines(text);
    let mut files = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i];
        if l.starts_with("diff --git ") || (l.starts_with("--- ") && i + 1 < lines.len() && lines[i + 1].starts_with("+++ ")) {
            let (file, next) = parse_file_block(&lines, i);
            files.push(file);
            i = next;
        } else {
            i += 1;
        }
    }
    ParsedDiff { files }
}

fn split_lines(s: &str) -> Vec<&str> {
    s.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect()
}

fn header_path(raw: &str) -> Option<String> {
    let raw = raw.split('\t').next().unwrap_or(raw).trim();
    let raw = raw.trim_matches('"');
    if raw == "/dev/null" {
        return None;
    }
    let stripped = raw
        .strip_prefix("a/")
        .or_else(|| raw.strip_prefix("b/"))
        .unwrap_or(raw);
    Some(stripped.to_string())
}

fn parse_file_block(lines: &[&str], start: usize) -> (DiffFile, usize) {
    let mut old_path: Option<String> = None;
    let mut new_path: Option<String> = None;
    let mut status = FileStatus::Modified;
    let mut is_binary = false;
    let mut i = start;

    if lines[i].starts_with("diff --git ") {
        // "diff --git a/x b/y" — used as fallback when ---/+++ are absent (binary, pure rename).
        let rest = &lines[i]["diff --git ".len()..];
        if let Some(idx) = rest.find(" b/") {
            old_path = header_path(&rest[..idx]);
            new_path = header_path(&rest[idx + 1..]);
        }
        i += 1;
        while i < lines.len() && !lines[i].starts_with("--- ") && !lines[i].starts_with("@@") && !lines[i].starts_with("diff --git ") {
            let l = lines[i];
            if l.starts_with("new file mode") {
                status = FileStatus::Added;
            } else if l.starts_with("deleted file mode") {
                status = FileStatus::Deleted;
            } else if let Some(p) = l.strip_prefix("rename from ") {
                status = FileStatus::Renamed;
                old_path = Some(p.to_string());
            } else if let Some(p) = l.strip_prefix("rename to ") {
                status = FileStatus::Renamed;
                new_path = Some(p.to_string());
            } else if let Some(p) = l.strip_prefix("copy from ") {
                status = FileStatus::Copied;
                old_path = Some(p.to_string());
            } else if let Some(p) = l.strip_prefix("copy to ") {
                status = FileStatus::Copied;
                new_path = Some(p.to_string());
            } else if l.starts_with("Binary files ") || l.starts_with("GIT binary patch") {
                is_binary = true;
            }
            i += 1;
        }
    }
    if i < lines.len() && lines[i].starts_with("--- ") {
        let o = header_path(&lines[i][4..]);
        i += 1;
        if i < lines.len() && lines[i].starts_with("+++ ") {
            let n = header_path(&lines[i][4..]);
            i += 1;
            if o.is_none() {
                status = FileStatus::Added;
            }
            if n.is_none() {
                status = FileStatus::Deleted;
            }
            old_path = o;
            new_path = n;
        }
    }
    match status {
        FileStatus::Added => old_path = None,
        FileStatus::Deleted => new_path = None,
        _ => {}
    }
    let mut file = DiffFile {
        old_path,
        new_path,
        status,
        is_binary,
        patch_missing: false,
        hunks: vec![],
        additions: 0,
        deletions: 0,
        warnings: vec![],
    };
    let mut position = 0u32;
    while i < lines.len() && !lines[i].starts_with("diff --git ") {
        if lines[i].starts_with("@@") {
            i = parse_hunk(lines, i, &mut file, &mut position);
        } else if lines[i].starts_with("--- ") && i + 1 < lines.len() && lines[i + 1].starts_with("+++ ") {
            break; // next file in a diff without "diff --git" headers
        } else {
            i += 1;
        }
    }
    if file.hunks.is_empty() && !file.is_binary && file.status != FileStatus::Renamed {
        file.patch_missing = file.status != FileStatus::Added && file.status != FileStatus::Deleted;
    }
    (file, i)
}

/// Parse one hunk starting at `start` (the @@ line). Returns the index after the hunk.
fn parse_hunk(lines: &[&str], start: usize, file: &mut DiffFile, position: &mut u32) -> usize {
    let header_line = lines[start];
    let Some(c) = HUNK_RE.captures(header_line) else {
        file.warnings.push(format!("Unparseable hunk header: {header_line}"));
        return start + 1;
    };
    let num = |i: usize, d: u32| c.get(i).map(|m| m.as_str().parse().unwrap_or(d)).unwrap_or(d);
    let old_start = num(1, 0);
    let old_lines = num(2, 1);
    let new_start = num(3, 0);
    let new_lines = num(4, 1);
    let header = c.get(5).map(|m| m.as_str().to_string()).unwrap_or_default();

    // GitHub positions count the first @@ line as position 1 only for subsequent hunks:
    // "The position value equals the number of lines down from the first "@@" hunk header".
    // So the first hunk header is position 0, and each subsequent header consumes a position.
    if !file.hunks.is_empty() {
        *position += 1;
    }

    let mut hunk = Hunk { old_start, old_lines, new_start, new_lines, header, lines: vec![] };
    let (mut old_no, mut new_no) = (old_start, new_start);
    let (mut seen_old, mut seen_new) = (0u32, 0u32);
    let mut i = start + 1;
    while i < lines.len() {
        let l = lines[i];
        // Stop when both sides are complete, unless a "\ No newline" marker follows.
        if seen_old >= old_lines && seen_new >= new_lines {
            if l.starts_with('\\') {
                if let Some(last) = hunk.lines.last_mut() {
                    last.no_newline = true;
                }
                i += 1;
            }
            break;
        }
        if l.starts_with("@@") || l.starts_with("diff --git ") {
            break;
        }
        let (kind, content) = match l.chars().next() {
            Some('+') => (LineKind::Add, &l[1..]),
            Some('-') => (LineKind::Del, &l[1..]),
            Some(' ') => (LineKind::Context, &l[1..]),
            Some('\\') => {
                if let Some(last) = hunk.lines.last_mut() {
                    last.no_newline = true;
                }
                i += 1;
                continue;
            }
            // Some tools strip the leading space of empty context lines.
            None => (LineKind::Context, ""),
            Some(_) => {
                file.warnings.push(format!(
                    "Unexpected line in hunk at {}: treated as end of hunk",
                    hunk_label(&hunk)
                ));
                break;
            }
        };
        *position += 1;
        let line = match kind {
            LineKind::Add => {
                seen_new += 1;
                file.additions += 1;
                let dl = DiffLine { kind, old_line: None, new_line: Some(new_no), content: content.to_string(), position: *position, no_newline: false };
                new_no += 1;
                dl
            }
            LineKind::Del => {
                seen_old += 1;
                file.deletions += 1;
                let dl = DiffLine { kind, old_line: Some(old_no), new_line: None, content: content.to_string(), position: *position, no_newline: false };
                old_no += 1;
                dl
            }
            LineKind::Context => {
                seen_old += 1;
                seen_new += 1;
                let dl = DiffLine { kind, old_line: Some(old_no), new_line: Some(new_no), content: content.to_string(), position: *position, no_newline: false };
                old_no += 1;
                new_no += 1;
                dl
            }
        };
        hunk.lines.push(line);
        i += 1;
    }
    if seen_old != old_lines || seen_new != new_lines {
        // A trailing empty line from split('\n') is not a real context line.
        file.warnings.push(format!(
            "Hunk {} line counts do not match header (old {seen_old}/{old_lines}, new {seen_new}/{new_lines})",
            hunk_label(&hunk)
        ));
    }
    file.hunks.push(hunk);
    i
}

fn hunk_label(h: &Hunk) -> String {
    format!("-{},{} +{},{}", h.old_start, h.old_lines, h.new_start, h.new_lines)
}

/// Render a file as compact numbered diff text for AI prompts (one number per row):
/// `<n><marker><content>` where "+" and " " rows carry the new-file line number and "-" rows
/// the old-file line number. Trailing whitespace is dropped.
pub fn render_numbered(file: &DiffFile) -> String {
    let mut out = String::new();
    for h in &file.hunks {
        let header = h.header.trim();
        if header.is_empty() {
            out.push_str(&format!("@@ -{},{} +{},{} @@\n", h.old_start, h.old_lines, h.new_start, h.new_lines));
        } else {
            out.push_str(&format!("@@ -{},{} +{},{} @@ {header}\n", h.old_start, h.old_lines, h.new_start, h.new_lines));
        }
        for l in &h.lines {
            let (n, m) = match l.kind {
                LineKind::Add => (l.new_line, '+'),
                LineKind::Del => (l.old_line, '-'),
                LineKind::Context => (l.new_line, ' '),
            };
            out.push_str(&format!("{}{m}{}\n", n.unwrap_or(0), l.content.trim_end()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    const GIT_DIFF: &str = "diff --git a/src/app.js b/src/app.js
index 83db48f..bf269f4 100644
--- a/src/app.js
+++ b/src/app.js
@@ -1,5 +1,6 @@
 const a = 1;
-const b = 2;
+const b = 3;
+const c = 4;
 function f() {
   return a + b;
 }
@@ -10,3 +11,3 @@ function g() {
 line10
-line11
+line11b
 line12
diff --git a/new.txt b/new.txt
new file mode 100644
index 0000000..3b18e51
--- /dev/null
+++ b/new.txt
@@ -0,0 +1,2 @@
+hello
+world
\\ No newline at end of file
diff --git a/old.txt b/old.txt
deleted file mode 100644
--- a/old.txt
+++ /dev/null
@@ -1,2 +0,0 @@
-bye
-now
diff --git a/a.txt b/b.txt
similarity index 100%
rename from a.txt
rename to b.txt
diff --git a/img.png b/img.png
Binary files a/img.png and b/img.png differ
";

    #[test]
    fn parses_multi_file_diff() {
        let d = parse_unified_diff(GIT_DIFF);
        assert_eq!(d.files.len(), 5);

        let f = &d.files[0];
        assert_eq!(f.new_path.as_deref(), Some("src/app.js"));
        assert_eq!(f.status, FileStatus::Modified);
        assert_eq!(f.hunks.len(), 2);
        assert_eq!(f.additions, 3);
        assert_eq!(f.deletions, 2);
        assert!(f.warnings.is_empty(), "{:?}", f.warnings);
        let h = &f.hunks[0];
        assert_eq!(h.lines[1].kind, LineKind::Del);
        assert_eq!(h.lines[1].old_line, Some(2));
        assert_eq!(h.lines[2].new_line, Some(2));
        assert_eq!(h.lines[3].new_line, Some(3));
        assert_eq!(h.lines[4].old_line, Some(3));
        assert_eq!(h.lines[4].new_line, Some(4));
        // GitHub positions: first hunk line = 1, second hunk header consumes one position.
        assert_eq!(h.lines[0].position, 1);
        assert_eq!(f.hunks[1].lines[0].position, 9);
        assert_eq!(f.hunks[1].header, "function g() {");

        let added = &d.files[1];
        assert_eq!(added.status, FileStatus::Added);
        assert_eq!(added.old_path, None);
        assert!(added.hunks[0].lines[1].no_newline);

        let deleted = &d.files[2];
        assert_eq!(deleted.status, FileStatus::Deleted);
        assert_eq!(deleted.new_path, None);
        assert_eq!(deleted.path(), "old.txt");

        let renamed = &d.files[3];
        assert_eq!(renamed.status, FileStatus::Renamed);
        assert_eq!(renamed.old_path.as_deref(), Some("a.txt"));
        assert_eq!(renamed.new_path.as_deref(), Some("b.txt"));

        assert!(d.files[4].is_binary);
    }

    #[test]
    fn parses_github_style_patch() {
        let patch = "@@ -3,4 +3,5 @@ class X\n context\n-old\n+new1\n+new2\n context2\n context3";
        let f = parse_file_patch(patch, Some("x.cs".into()), Some("x.cs".into()), FileStatus::Modified);
        assert_eq!(f.hunks.len(), 1);
        assert_eq!(f.additions, 2);
        assert_eq!(f.deletions, 1);
        assert!(f.warnings.is_empty(), "{:?}", f.warnings);
        assert_eq!(f.hunks[0].lines.last().unwrap().new_line, Some(7));
    }

    #[test]
    fn detects_count_mismatch() {
        let patch = "@@ -1,3 +1,3 @@\n a\n-b\n+c";
        let f = parse_file_patch(patch, None, Some("x".into()), FileStatus::Modified);
        assert_eq!(f.warnings.len(), 1);
    }

    #[test]
    fn handles_crlf_and_single_line_hunks() {
        let patch = "@@ -5 +5 @@\r\n-x\r\n+y\r\n";
        let f = parse_file_patch(patch, Some("a".into()), Some("a".into()), FileStatus::Modified);
        assert_eq!(f.hunks[0].old_lines, 1);
        assert_eq!(f.hunks[0].lines[1].new_line, Some(5));
        assert_eq!(f.hunks[0].lines[1].content, "y");
    }

    #[test]
    fn empty_patch_marked_missing() {
        let f = parse_file_patch("", Some("big.sql".into()), Some("big.sql".into()), FileStatus::Modified);
        assert!(f.patch_missing);
    }

    #[test]
    fn render_numbered_contains_line_numbers() {
        let d = parse_unified_diff(GIT_DIFF);
        let r = render_numbered(&d.files[0]);
        assert!(r.contains("\n2-const b = 2;\n"));
        assert!(r.contains("\n3+const c = 4;\n"));
        assert!(r.contains("\n4 function f() {\n"));
    }
}
