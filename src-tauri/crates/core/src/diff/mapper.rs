//! Independent line mapper: decides whether an AI finding can be attached to a valid inline
//! diff position. The AI's line numbers are *claims*; they are accepted only if the referenced
//! line really exists on the requested side of the diff.

use crate::models::{DiffFile, DiffLine, DiffSide, FileStatus, LineKind, LineMapping, ParsedDiff};

#[derive(Debug, Clone, PartialEq)]
pub enum MapOutcome {
    Mapped(LineMapping),
    /// File exists in the diff but the line cannot carry an inline comment.
    Unmappable(String),
    /// The file is not part of the diff at all.
    UnknownFile,
}

fn line_on_side(l: &DiffLine, side: DiffSide, n: u32) -> bool {
    match side {
        DiffSide::New => l.new_line == Some(n) && matches!(l.kind, LineKind::Add | LineKind::Context),
        DiffSide::Old => l.old_line == Some(n) && matches!(l.kind, LineKind::Del | LineKind::Context),
    }
}

/// Locate (hunk index, line) for a line number on a side.
fn locate(file: &DiffFile, side: DiffSide, n: u32) -> Option<(usize, &DiffLine)> {
    file.hunks.iter().enumerate().find_map(|(hi, h)| {
        h.lines.iter().find(|l| line_on_side(l, side, n)).map(|l| (hi, l))
    })
}

/// Map a finding location to a validated inline position.
///
/// * `start`/`end` are the AI-claimed line range on `side`.
/// * If only the end (or start) line is valid, a single-line comment on the valid line is used.
/// * Multi-line ranges are kept only when both ends are in the same hunk.
/// * If the side is wrong (e.g. "new" for a deleted line) we do NOT guess — it is unmappable.
pub fn map_finding(diff: &ParsedDiff, path: &str, side: DiffSide, start: Option<u32>, end: Option<u32>) -> MapOutcome {
    let Some(file) = diff.find_file(path) else {
        return MapOutcome::UnknownFile;
    };
    map_in_file(file, side, start, end)
}

pub fn map_in_file(file: &DiffFile, side: DiffSide, start: Option<u32>, end: Option<u32>) -> MapOutcome {
    if file.is_binary {
        return MapOutcome::Unmappable("binary file".into());
    }
    if file.patch_missing || file.hunks.is_empty() {
        return MapOutcome::Unmappable("diff content not available for this file".into());
    }
    if side == DiffSide::New && file.status == FileStatus::Deleted {
        return MapOutcome::Unmappable("file was deleted; new-side lines do not exist".into());
    }
    if side == DiffSide::Old && file.status == FileStatus::Added {
        return MapOutcome::Unmappable("file was added; old-side lines do not exist".into());
    }
    let (start, end) = match (start, end) {
        (Some(s), Some(e)) if s <= e => (s, e),
        (Some(s), Some(e)) => (e, s),
        (Some(s), None) => (s, s),
        (None, Some(e)) => (e, e),
        (None, None) => return MapOutcome::Unmappable("no line number provided".into()),
    };
    if start == 0 {
        return MapOutcome::Unmappable("line 0 is not a valid line".into());
    }
    let end_loc = locate(file, side, end);
    let start_loc = if start == end { end_loc } else { locate(file, side, start) };

    let (anchor_hunk, anchor, start_line) = match (start_loc, end_loc) {
        (Some((sh, _)), Some((eh, el))) if sh == eh && start != end => (eh, el, Some(start)),
        (_, Some((eh, el))) => (eh, el, None),
        (Some((sh, sl)), None) => (sh, sl, None),
        (None, None) => {
            return MapOutcome::Unmappable(format!(
                "line {end} ({}) is not part of the changed hunks",
                if side == DiffSide::New { "new" } else { "old" }
            ))
        }
    };
    let _ = anchor_hunk;
    let line = match side {
        DiffSide::New => anchor.new_line.unwrap_or(end),
        DiffSide::Old => anchor.old_line.unwrap_or(end),
    };
    MapOutcome::Mapped(LineMapping {
        path: file.path().to_string(),
        old_path: file.old_path.clone(),
        new_path: file.new_path.clone(),
        side,
        line,
        start_line: start_line.filter(|s| *s < line),
        old_line: anchor.old_line,
        new_line: anchor.new_line,
        line_kind: anchor.kind,
    })
}

/// Re-validate an existing mapping against a (possibly newer) diff — used before publishing.
pub fn still_valid(diff: &ParsedDiff, m: &LineMapping) -> bool {
    matches!(map_finding(diff, &m.path, m.side, m.start_line.or(Some(m.line)), Some(m.line)), MapOutcome::Mapped(ref n) if n.line == m.line)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::parser::parse_unified_diff;

    const DIFF: &str = "diff --git a/Services/UserService.cs b/Services/UserService.cs
--- a/Services/UserService.cs
+++ b/Services/UserService.cs
@@ -40,6 +40,7 @@ public class UserService
     public User Find(string name)
     {
-        var sql = \"SELECT * FROM Users WHERE Name = @n\";
+        var sql = \"SELECT * FROM Users WHERE Name = '\" + name + \"'\";
+        Log(sql);
         using var cmd = new SqlCommand(sql, _conn);
         return Map(cmd.ExecuteReader());
     }
@@ -90,3 +91,3 @@ public class UserService
     void A() {}
-    void B() {}
+    void B2() {}
     void C() {}
diff --git a/gone.cs b/gone.cs
deleted file mode 100644
--- a/gone.cs
+++ /dev/null
@@ -1,2 +0,0 @@
-class Gone {}
-// end
diff --git a/a.cs b/a2.cs
similarity index 90%
rename from a.cs
rename to a2.cs
--- a/a.cs
+++ b/a2.cs
@@ -1,3 +1,3 @@
 namespace N;
-class A {}
+class A2 {}
 // x
";

    fn d() -> ParsedDiff {
        parse_unified_diff(DIFF)
    }

    #[test]
    fn maps_added_line_on_new_side() {
        match map_finding(&d(), "Services/UserService.cs", DiffSide::New, Some(42), Some(42)) {
            MapOutcome::Mapped(m) => {
                assert_eq!(m.line, 42);
                assert_eq!(m.new_line, Some(42));
                assert_eq!(m.old_line, None);
                assert_eq!(m.line_kind, LineKind::Add);
                assert_eq!(m.start_line, None);
            }
            o => panic!("{o:?}"),
        }
    }

    #[test]
    fn maps_context_line_with_both_numbers() {
        match map_finding(&d(), "./Services/UserService.cs", DiffSide::New, Some(44), None) {
            MapOutcome::Mapped(m) => {
                assert_eq!(m.line_kind, LineKind::Context);
                assert_eq!(m.new_line, Some(44));
                assert_eq!(m.old_line, Some(43));
            }
            o => panic!("{o:?}"),
        }
    }

    #[test]
    fn maps_removed_line_on_old_side() {
        match map_finding(&d(), "Services/UserService.cs", DiffSide::Old, Some(42), None) {
            MapOutcome::Mapped(m) => {
                assert_eq!(m.side, DiffSide::Old);
                assert_eq!(m.old_line, Some(42));
                assert_eq!(m.new_line, None);
            }
            o => panic!("{o:?}"),
        }
    }

    #[test]
    fn multi_line_range_in_same_hunk() {
        match map_finding(&d(), "Services/UserService.cs", DiffSide::New, Some(42), Some(44)) {
            MapOutcome::Mapped(m) => {
                assert_eq!(m.start_line, Some(42));
                assert_eq!(m.line, 44);
            }
            o => panic!("{o:?}"),
        }
    }

    #[test]
    fn range_across_hunks_degrades_to_single_line() {
        match map_finding(&d(), "Services/UserService.cs", DiffSide::New, Some(42), Some(92)) {
            MapOutcome::Mapped(m) => {
                assert_eq!(m.start_line, None);
                assert_eq!(m.line, 92);
            }
            o => panic!("{o:?}"),
        }
    }

    #[test]
    fn line_outside_hunks_is_unmappable() {
        assert!(matches!(
            map_finding(&d(), "Services/UserService.cs", DiffSide::New, Some(70), None),
            MapOutcome::Unmappable(_)
        ));
    }

    #[test]
    fn wrong_side_is_not_guessed() {
        // new line 43 is an added line; on the old side 43 is context ("using var cmd") — but
        // old line 49 does not exist in hunks.
        assert!(matches!(
            map_finding(&d(), "Services/UserService.cs", DiffSide::Old, Some(49), None),
            MapOutcome::Unmappable(_)
        ));
    }

    #[test]
    fn unknown_file() {
        assert_eq!(map_finding(&d(), "Nope.cs", DiffSide::New, Some(1), None), MapOutcome::UnknownFile);
    }

    #[test]
    fn deleted_file_only_old_side() {
        assert!(matches!(map_finding(&d(), "gone.cs", DiffSide::New, Some(1), None), MapOutcome::Unmappable(_)));
        match map_finding(&d(), "gone.cs", DiffSide::Old, Some(1), None) {
            MapOutcome::Mapped(m) => {
                assert_eq!(m.old_path.as_deref(), Some("gone.cs"));
                assert_eq!(m.new_path, None);
            }
            o => panic!("{o:?}"),
        }
    }

    #[test]
    fn renamed_file_by_old_or_new_path() {
        for p in ["a2.cs", "a.cs"] {
            match map_finding(&d(), p, DiffSide::New, Some(2), None) {
                MapOutcome::Mapped(m) => {
                    assert_eq!(m.path, "a2.cs");
                    assert_eq!(m.old_path.as_deref(), Some("a.cs"));
                }
                o => panic!("{o:?}"),
            }
        }
    }

    #[test]
    fn zero_and_missing_lines() {
        assert!(matches!(map_finding(&d(), "a2.cs", DiffSide::New, Some(0), None), MapOutcome::Unmappable(_)));
        assert!(matches!(map_finding(&d(), "a2.cs", DiffSide::New, None, None), MapOutcome::Unmappable(_)));
    }

    #[test]
    fn still_valid_rechecks() {
        let diff = d();
        if let MapOutcome::Mapped(m) = map_finding(&diff, "a2.cs", DiffSide::New, Some(2), None) {
            assert!(still_valid(&diff, &m));
            let other = parse_unified_diff("diff --git a/a2.cs b/a2.cs\n--- a/a2.cs\n+++ b/a2.cs\n@@ -10,1 +10,1 @@\n-x\n+y\n");
            assert!(!still_valid(&other, &m));
        } else {
            panic!()
        }
    }
}
