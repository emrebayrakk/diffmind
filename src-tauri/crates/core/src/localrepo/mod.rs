//! Local Git repositories (read-only, via libgit2). Never modifies the working tree, index or refs.

use crate::diff::parser::parse_unified_diff;
use crate::models::ParsedDiff;
use crate::{AppError, Result};
use git2::{BranchType, DiffFormat, DiffOptions, Repository};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoInfo {
    pub path: String,
    pub name: String,
    pub current_branch: Option<String>,
    pub head_sha: Option<String>,
    pub branches: Vec<String>,
    pub remote_branches: Vec<String>,
    pub recent_commits: Vec<CommitInfo>,
    pub has_uncommitted: bool,
    pub has_staged: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitInfo {
    pub sha: String,
    pub summary: String,
    pub author: String,
    pub time: i64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LocalDiffMode {
    /// Working tree + index vs HEAD.
    Uncommitted,
    /// Index vs HEAD.
    Staged,
    /// A single commit vs its first parent.
    Commit { sha: String },
    /// Changes on `head` since its merge-base with `base` (like a PR).
    Branches { base: String, head: String },
}

pub fn open(path: &str) -> Result<Repository> {
    Repository::discover(path).map_err(|e| AppError::Git(format!("not a Git repository: {}", e.message())))
}

pub fn info(path: &str) -> Result<RepoInfo> {
    let repo = open(path)?;
    let workdir = repo.workdir().unwrap_or_else(|| repo.path()).to_path_buf();
    let name = workdir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "repository".into());
    let head = repo.head().ok();
    let current_branch = head.as_ref().filter(|h| h.is_branch()).and_then(|h| h.shorthand().map(String::from));
    let head_sha = head.as_ref().and_then(|h| h.target()).map(|o| o.to_string());
    let list = |t: BranchType| -> Vec<String> {
        repo.branches(Some(t)).map(|it| it.filter_map(|b| b.ok()).filter_map(|(b, _)| b.name().ok().flatten().map(String::from)).collect()).unwrap_or_default()
    };
    let mut recent = vec![];
    if head_sha.is_some() {
        if let Ok(mut walk) = repo.revwalk() {
            let _ = walk.push_head();
            for oid in walk.take(30).flatten() {
                if let Ok(c) = repo.find_commit(oid) {
                    recent.push(CommitInfo { sha: oid.to_string(), summary: c.summary().unwrap_or_default().to_string(), author: c.author().name().unwrap_or_default().to_string(), time: c.time().seconds() });
                }
            }
        }
    }
    let statuses = repo.statuses(None).ok();
    let (mut unstaged, mut staged) = (false, false);
    if let Some(st) = statuses {
        for s in st.iter() {
            let f = s.status();
            if f.intersects(git2::Status::INDEX_NEW | git2::Status::INDEX_MODIFIED | git2::Status::INDEX_DELETED | git2::Status::INDEX_RENAMED) {
                staged = true;
            }
            if f.intersects(git2::Status::WT_NEW | git2::Status::WT_MODIFIED | git2::Status::WT_DELETED | git2::Status::WT_RENAMED) {
                unstaged = true;
            }
        }
    }
    Ok(RepoInfo {
        path: workdir.to_string_lossy().into_owned(),
        name,
        current_branch,
        head_sha,
        branches: list(BranchType::Local),
        remote_branches: list(BranchType::Remote),
        recent_commits: recent,
        has_uncommitted: unstaged || staged,
        has_staged: staged,
    })
}

fn diff_to_text(diff: &git2::Diff) -> Result<String> {
    let mut out = String::new();
    diff.print(DiffFormat::Patch, |_d, _h, line| {
        let content = String::from_utf8_lossy(line.content());
        match line.origin() {
            '+' | '-' | ' ' => {
                out.push(line.origin());
                out.push_str(&content);
            }
            _ => out.push_str(&content),
        }
        true
    })?;
    Ok(out)
}

/// All file paths in the HEAD tree (read-only), for the cached project memory.
pub fn list_tree(path: &str) -> Result<Vec<String>> {
    let repo = open(path)?;
    let tree = repo.head()?.peel_to_tree()?;
    let mut out = vec![];
    tree.walk(git2::TreeWalkMode::PreOrder, |root, entry| {
        if entry.kind() == Some(git2::ObjectType::Blob) {
            out.push(format!("{root}{}", entry.name().unwrap_or_default()));
        }
        git2::TreeWalkResult::Ok
    })?;
    Ok(out)
}

pub struct LocalDiff {
    pub diff: ParsedDiff,
    pub base_label: String,
    pub head_label: String,
    pub head_sha: Option<String>,
    pub base_sha: Option<String>,
    pub commit_messages: Vec<String>,
    /// Head-side file contents for context extraction.
    pub contents: HashMap<String, String>,
}

pub fn diff(path: &str, mode: &LocalDiffMode, max_content_bytes: usize) -> Result<LocalDiff> {
    let repo = open(path)?;
    let mut opts = DiffOptions::new();
    opts.context_lines(3).include_untracked(true).recurse_untracked_dirs(true).show_untracked_content(true);
    let head_tree = repo.head().ok().and_then(|h| h.peel_to_tree().ok());
    let mut commit_messages = vec![];
    let (git_diff, base_label, head_label, head_sha, base_sha, head_tree_for_content, from_workdir) = match mode {
        LocalDiffMode::Uncommitted => {
            let d = repo.diff_tree_to_workdir_with_index(head_tree.as_ref(), Some(&mut opts))?;
            (d, "HEAD".to_string(), "working tree".to_string(), None, repo.head().ok().and_then(|h| h.target()).map(|o| o.to_string()), None, true)
        }
        LocalDiffMode::Staged => {
            let idx = repo.index()?;
            let d = repo.diff_tree_to_index(head_tree.as_ref(), Some(&idx), Some(&mut opts))?;
            (d, "HEAD".to_string(), "index".to_string(), None, repo.head().ok().and_then(|h| h.target()).map(|o| o.to_string()), None, true)
        }
        LocalDiffMode::Commit { sha } => {
            let c = repo.revparse_single(sha)?.peel_to_commit()?;
            let parent_tree = c.parents().next().map(|p| p.tree()).transpose()?;
            let tree = c.tree()?;
            commit_messages.push(c.message().unwrap_or_default().to_string());
            let d = repo.diff_tree_to_tree(parent_tree.as_ref(), Some(&tree), Some(&mut opts))?;
            let id = c.id().to_string();
            (d, format!("{}^", &id[..10]), id[..10].to_string(), Some(id), c.parents().next().map(|p| p.id().to_string()), Some(tree), false)
        }
        LocalDiffMode::Branches { base, head } => {
            let b = repo.revparse_single(base)?.peel_to_commit()?;
            let h = repo.revparse_single(head)?.peel_to_commit()?;
            let mb = repo.merge_base(b.id(), h.id())?;
            let mb_tree = repo.find_commit(mb)?.tree()?;
            let h_tree = h.tree()?;
            if let Ok(mut walk) = repo.revwalk() {
                let _ = walk.push(h.id());
                let _ = walk.hide(mb);
                for oid in walk.take(50).flatten() {
                    if let Ok(c) = repo.find_commit(oid) {
                        commit_messages.push(c.summary().unwrap_or_default().to_string());
                    }
                }
            }
            let d = repo.diff_tree_to_tree(Some(&mb_tree), Some(&h_tree), Some(&mut opts))?;
            (d, base.clone(), head.clone(), Some(h.id().to_string()), Some(mb.to_string()), Some(h_tree), false)
        }
    };
    let mut git_diff = git_diff;
    let mut find = git2::DiffFindOptions::new();
    find.renames(true);
    let _ = git_diff.find_similar(Some(&mut find));
    let text = diff_to_text(&git_diff)?;
    let parsed = parse_unified_diff(&text);

    let mut contents = HashMap::new();
    let workdir = repo.workdir().map(Path::to_path_buf);
    for f in &parsed.files {
        let Some(p) = f.new_path.as_deref() else { continue };
        let data = if from_workdir {
            match mode {
                LocalDiffMode::Staged => repo.index().ok().and_then(|idx| idx.get_path(Path::new(p), 0)).and_then(|e| repo.find_blob(e.id).ok()).map(|b| b.content().to_vec()),
                _ => workdir.as_ref().and_then(|w| std::fs::read(w.join(p)).ok()),
            }
        } else {
            head_tree_for_content.as_ref().and_then(|t| t.get_path(Path::new(p)).ok()).and_then(|e| repo.find_blob(e.id()).ok()).map(|b| b.content().to_vec())
        };
        if let Some(bytes) = data.filter(|b| b.len() <= max_content_bytes) {
            if let Ok(s) = String::from_utf8(bytes) {
                contents.insert(p.to_string(), s);
            }
        }
    }
    Ok(LocalDiff { diff: parsed, base_label, head_label, head_sha, base_sha, commit_messages, contents })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commit_file(repo: &Repository, name: &str, content: &str, msg: &str) -> git2::Oid {
        let wd = repo.workdir().unwrap();
        std::fs::write(wd.join(name), content).unwrap();
        let mut idx = repo.index().unwrap();
        idx.add_path(Path::new(name)).unwrap();
        idx.write().unwrap();
        let tree = repo.find_tree(idx.write_tree().unwrap()).unwrap();
        let sig = git2::Signature::now("t", "t@example.invalid").unwrap();
        let parents: Vec<git2::Commit> = repo.head().ok().and_then(|h| h.peel_to_commit().ok()).into_iter().collect();
        let refs: Vec<&git2::Commit> = parents.iter().collect();
        repo.commit(Some("HEAD"), &sig, &sig, msg, &tree, &refs).unwrap()
    }

    #[test]
    fn local_diff_modes() {
        let dir = tempfile::tempdir().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        commit_file(&repo, "a.js", "const a = 1;\nconst b = 2;\n", "init");
        let c2 = commit_file(&repo, "a.js", "const a = 1;\nconst b = 3;\nconst c = 4;\n", "change b");
        let path = dir.path().to_string_lossy().to_string();

        let i = info(&path).unwrap();
        assert_eq!(i.recent_commits.len(), 2);

        let d = diff(&path, &LocalDiffMode::Commit { sha: c2.to_string() }, 1 << 20).unwrap();
        assert_eq!(d.diff.files.len(), 1);
        assert_eq!(d.diff.files[0].additions, 2);
        assert!(d.contents.get("a.js").unwrap().contains("const c = 4;"));

        std::fs::write(dir.path().join("a.js"), "const a = 9;\nconst b = 3;\nconst c = 4;\n").unwrap();
        let u = diff(&path, &LocalDiffMode::Uncommitted, 1 << 20).unwrap();
        assert_eq!(u.diff.files[0].additions, 1);
        let s = diff(&path, &LocalDiffMode::Staged, 1 << 20).unwrap();
        assert!(s.diff.files.is_empty());
        // read-only: working tree content unchanged
        assert!(std::fs::read_to_string(dir.path().join("a.js")).unwrap().starts_with("const a = 9;"));
    }
}
