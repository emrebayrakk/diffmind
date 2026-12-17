use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileStatus {
    Added,
    Deleted,
    Modified,
    Renamed,
    Copied,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LineKind {
    Add,
    Del,
    Context,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DiffLine {
    pub kind: LineKind,
    pub old_line: Option<u32>,
    pub new_line: Option<u32>,
    pub content: String,
    /// 1-based position within the file patch (GitHub legacy "position").
    pub position: u32,
    /// True when followed by "\ No newline at end of file".
    pub no_newline: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Hunk {
    pub old_start: u32,
    pub old_lines: u32,
    pub new_start: u32,
    pub new_lines: u32,
    pub header: String,
    pub lines: Vec<DiffLine>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DiffFile {
    pub old_path: Option<String>,
    pub new_path: Option<String>,
    pub status: FileStatus,
    pub is_binary: bool,
    /// The hosting platform omitted or truncated the patch (too large / collapsed).
    pub patch_missing: bool,
    pub hunks: Vec<Hunk>,
    pub additions: u32,
    pub deletions: u32,
    /// Parser warnings (e.g. hunk header counts did not match the body).
    pub warnings: Vec<String>,
}

impl DiffFile {
    /// Path used for display and AI references (new path unless the file was deleted).
    pub fn path(&self) -> &str {
        self.new_path
            .as_deref()
            .or(self.old_path.as_deref())
            .unwrap_or("")
    }
    pub fn changed_lines(&self) -> u32 {
        self.additions + self.deletions
    }
    pub fn language(&self) -> Option<&'static str> {
        crate::diff::filter::language_for_path(self.path())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ParsedDiff {
    pub files: Vec<DiffFile>,
}

impl ParsedDiff {
    pub fn total_additions(&self) -> u32 {
        self.files.iter().map(|f| f.additions).sum()
    }
    pub fn total_deletions(&self) -> u32 {
        self.files.iter().map(|f| f.deletions).sum()
    }
    pub fn find_file(&self, path: &str) -> Option<&DiffFile> {
        let p = crate::diff::normalize_path(path);
        let by = |p: &str| {
            self.files
                .iter()
                .find(|f| f.new_path.as_deref() == Some(p))
                .or_else(|| self.files.iter().find(|f| f.old_path.as_deref() == Some(p)))
        };
        by(&p).or_else(|| crate::diff::strip_git_prefix(&p).and_then(|s| by(&s)))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiffSide {
    /// New / right side (added or context lines).
    New,
    /// Old / left side (removed or context lines).
    Old,
}

/// A validated inline-comment position, carrying everything GitHub and GitLab need.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LineMapping {
    pub path: String,
    pub old_path: Option<String>,
    pub new_path: Option<String>,
    pub side: DiffSide,
    /// Line on `side` where the comment ends.
    pub line: u32,
    /// Start line for multi-line comments (same side, same hunk).
    pub start_line: Option<u32>,
    /// Old-file line number of the anchor line (GitLab `old_line`), if it exists.
    pub old_line: Option<u32>,
    /// New-file line number of the anchor line (GitLab `new_line`), if it exists.
    pub new_line: Option<u32>,
    pub line_kind: LineKind,
}
