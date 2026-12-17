//! Context extraction and token-aware chunking.
//!
//! Each changed file is rendered as numbered diff hunks plus (optionally) surrounding code
//! from the head revision. Files are packed into chunks that fit the model budget; very large
//! files are split by hunk. Anything that does not fit is reported as *not analyzed* — a
//! partially analyzed request is never presented as fully reviewed.

use crate::diff::parser::render_numbered;
use crate::models::{ContextScope, DiffFile, FileStatus, Hunk, ReviewIntensity};
use crate::util::estimate_tokens;
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone)]
pub struct ChunkFile {
    pub path: String,
    pub rendered: String,
    /// Index of this part when a file was split by hunks (1-based), with total parts.
    pub part: Option<(usize, usize)>,
}

#[derive(Debug, Clone, Default)]
pub struct Chunk {
    pub files: Vec<ChunkFile>,
    pub tokens: usize,
}

#[derive(Debug, Clone, Default)]
pub struct ChunkPlan {
    pub chunks: Vec<Chunk>,
    pub analyzed: Vec<String>,
    /// (path, reason)
    pub unanalyzed: Vec<(String, String)>,
}

pub struct ChunkOptions {
    /// Tokens available for the diff/context section of a single request.
    pub budget_tokens: usize,
    pub max_chunks: usize,
    pub scope: ContextScope,
    pub intensity: ReviewIntensity,
}

pub fn context_radius(intensity: ReviewIntensity) -> u32 {
    match intensity {
        ReviewIntensity::Light => 8,
        ReviewIntensity::Standard => 25,
        ReviewIntensity::Deep => 60,
    }
}

/// Lines of the head file around the new-side hunk ranges, numbered, merged when overlapping.
/// Lines already present in the diff are skipped (they would only cost tokens twice).
pub fn surrounding_context(content: &str, hunks: &[Hunk], radius: u32) -> String {
    let lines: Vec<&str> = content.lines().collect();
    let total = lines.len() as u32;
    if total == 0 {
        return String::new();
    }
    let mut ranges: Vec<(u32, u32)> = hunks
        .iter()
        .map(|h| {
            let s = h.new_start.saturating_sub(radius).max(1);
            let e = (h.new_start + h.new_lines.max(1) - 1 + radius).min(total);
            (s, e)
        })
        .collect();
    ranges.sort();
    let mut merged: Vec<(u32, u32)> = vec![];
    for r in ranges {
        if let Some(last) = merged.last_mut() {
            if r.0 <= last.1 + 1 {
                last.1 = last.1.max(r.1);
                continue;
            }
        }
        merged.push(r);
    }
    let in_diff = |n: u32| hunks.iter().any(|h| n >= h.new_start && n < h.new_start + h.new_lines.max(1));
    let mut out = String::new();
    for (s, e) in merged {
        let mut gap = true;
        for n in s..=e {
            if in_diff(n) {
                gap = true;
                continue;
            }
            if gap {
                out.push_str("…\n");
                gap = false;
            }
            out.push_str(&format!("{n} {}\n", lines[(n - 1) as usize].trim_end()));
        }
    }
    out
}

fn render_file(file: &DiffFile, hunks: Option<&[Hunk]>, context: Option<&str>, part: Option<(usize, usize)>) -> String {
    let mut f = file.clone();
    if let Some(h) = hunks {
        f.hunks = h.to_vec();
    }
    let status = match file.status {
        FileStatus::Added => "added",
        FileStatus::Deleted => "deleted",
        FileStatus::Modified => "modified",
        FileStatus::Renamed => "renamed",
        FileStatus::Copied => "copied",
    };
    let mut s = format!("<file path=\"{}\" status=\"{status}\"", file.path());
    if let Some(old) = &file.old_path {
        if Some(old) != file.new_path.as_ref() && file.new_path.is_some() {
            s.push_str(&format!(" old_path=\"{old}\""));
        }
    }
    if let Some((i, n)) = part {
        s.push_str(&format!(" part=\"{i}/{n}\""));
    }
    s.push_str(">\n<diff>\n");
    s.push_str(&render_numbered(&f));
    s.push_str("</diff>\n");
    if let Some(ctx) = context.filter(|c| !c.trim().is_empty()) {
        s.push_str("<ctx>\n");
        s.push_str(ctx);
        s.push_str("</ctx>\n");
    }
    s.push_str("</file>\n");
    s
}

/// Build the chunk plan. `contents` maps path → head file content (when available).
pub fn plan_chunks(files: &[&DiffFile], contents: &HashMap<String, String>, opts: &ChunkOptions) -> ChunkPlan {
    let budget = opts.budget_tokens.max(500);
    let radius = context_radius(opts.intensity);
    let mut pieces: Vec<ChunkFile> = vec![];
    let mut plan = ChunkPlan::default();
    // path → number of pieces, to compute coverage after max-chunk truncation.
    let mut piece_count: BTreeMap<String, usize> = BTreeMap::new();

    for file in files {
        let path = file.path().to_string();
        let ctx = if file.status == FileStatus::Deleted {
            None
        } else {
            contents.get(&path).map(|c| match opts.scope {
                ContextScope::DiffOnly => String::new(),
                ContextScope::Surrounding => surrounding_context(c, &file.hunks, radius),
                ContextScope::FullFile => {
                    if estimate_tokens(c) < budget / 2 {
                        c.lines().enumerate().map(|(i, l)| format!("{:>5} {l}\n", i + 1)).collect()
                    } else {
                        surrounding_context(c, &file.hunks, radius)
                    }
                }
            })
        };
        let full = render_file(file, None, ctx.as_deref(), None);
        if estimate_tokens(&full) <= budget {
            pieces.push(ChunkFile { path: path.clone(), rendered: full, part: None });
            piece_count.insert(path, 1);
            continue;
        }
        let diff_only = render_file(file, None, None, None);
        if estimate_tokens(&diff_only) <= budget {
            pieces.push(ChunkFile { path: path.clone(), rendered: diff_only, part: None });
            piece_count.insert(path, 1);
            continue;
        }
        // Split by hunks.
        let mut groups: Vec<Vec<Hunk>> = vec![];
        let mut cur: Vec<Hunk> = vec![];
        let mut too_large = false;
        for h in &file.hunks {
            let single = render_file(file, Some(std::slice::from_ref(h)), None, Some((1, 1)));
            if estimate_tokens(&single) > budget {
                too_large = true;
                break;
            }
            let mut trial = cur.clone();
            trial.push(h.clone());
            if estimate_tokens(&render_file(file, Some(&trial), None, Some((1, 1)))) > budget && !cur.is_empty() {
                groups.push(std::mem::take(&mut cur));
                cur.push(h.clone());
            } else {
                cur = trial;
            }
        }
        if too_large {
            plan.unanalyzed.push((path, "a single hunk exceeds the model context budget".into()));
            continue;
        }
        if !cur.is_empty() {
            groups.push(cur);
        }
        let n = groups.len();
        piece_count.insert(path.clone(), n);
        for (i, g) in groups.iter().enumerate() {
            pieces.push(ChunkFile { path: path.clone(), rendered: render_file(file, Some(g), None, Some((i + 1, n))), part: Some((i + 1, n)) });
        }
    }

    // First-fit packing preserving file order.
    let mut chunks: Vec<Chunk> = vec![];
    for p in pieces {
        let t = estimate_tokens(&p.rendered);
        match chunks.last_mut() {
            Some(c) if c.tokens + t <= budget => {
                c.tokens += t;
                c.files.push(p);
            }
            _ => chunks.push(Chunk { tokens: t, files: vec![p] }),
        }
    }
    let max = opts.max_chunks.max(1);
    let mut included_pieces: BTreeMap<String, usize> = BTreeMap::new();
    if chunks.len() > max {
        chunks.truncate(max);
    }
    for c in &chunks {
        for f in &c.files {
            *included_pieces.entry(f.path.clone()).or_default() += 1;
        }
    }
    for (path, total) in piece_count {
        let got = included_pieces.get(&path).copied().unwrap_or(0);
        if got == total {
            plan.analyzed.push(path);
        } else if got == 0 {
            plan.unanalyzed.push((path, "exceeded the maximum number of chunks per review".into()));
        } else {
            plan.unanalyzed.push((path, format!("only {got} of {total} parts analyzed (chunk limit)")));
        }
    }
    plan.chunks = chunks;
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::parser::parse_file_patch;

    fn file(path: &str, hunks: usize, lines_per_hunk: usize) -> DiffFile {
        let mut patch = String::new();
        for h in 0..hunks {
            let start = h * 100 + 1;
            patch.push_str(&format!("@@ -{start},{lines_per_hunk} +{start},{lines_per_hunk} @@\n"));
            for i in 0..lines_per_hunk {
                patch.push_str(&format!("-old line {i} with some padding text to make it longer\n"));
            }
            // make counts consistent: replace dels with equal adds
            patch = patch.replacen(&format!("@@ -{start},{lines_per_hunk} +{start},{lines_per_hunk} @@"), &format!("@@ -{start},{lines_per_hunk} +{start},0 @@"), 1);
        }
        parse_file_patch(&patch, Some(path.into()), Some(path.into()), FileStatus::Modified)
    }

    #[test]
    fn small_files_share_a_chunk() {
        let a = file("a.cs", 1, 3);
        let b = file("b.cs", 1, 3);
        let plan = plan_chunks(&[&a, &b], &HashMap::new(), &ChunkOptions { budget_tokens: 4000, max_chunks: 4, scope: ContextScope::Surrounding, intensity: ReviewIntensity::Standard });
        assert_eq!(plan.chunks.len(), 1);
        assert_eq!(plan.analyzed, vec!["a.cs", "b.cs"]);
        assert!(plan.unanalyzed.is_empty());
    }

    #[test]
    fn large_file_split_by_hunks_and_limit_reported() {
        let big = file("big.cs", 6, 40);
        let small = file("z.cs", 1, 2);
        let plan = plan_chunks(&[&big, &small], &HashMap::new(), &ChunkOptions { budget_tokens: 1000, max_chunks: 2, scope: ContextScope::DiffOnly, intensity: ReviewIntensity::Standard });
        assert_eq!(plan.chunks.len(), 2);
        assert!(plan.unanalyzed.iter().any(|(p, _)| p == "big.cs"));
        assert!(plan.unanalyzed.iter().any(|(p, _)| p == "z.cs"));
        assert!(plan.chunks.iter().flat_map(|c| &c.files).all(|f| f.part.is_some() || f.path == "z.cs"));
    }

    #[test]
    fn surrounding_context_merges_ranges() {
        let content: String = (1..=100).map(|i| format!("line{i}\n")).collect();
        let f = parse_file_patch("@@ -10,1 +10,1 @@\n-a\n+b\n@@ -20,1 +20,1 @@\n-c\n+d", Some("x".into()), Some("x".into()), FileStatus::Modified);
        let ctx = surrounding_context(&content, &f.hunks, 5);
        assert!(ctx.contains("\n5 line5\n"));
        assert!(ctx.contains("\n25 line25\n"));
        assert!(!ctx.contains("\n26 line26"));
        // lines 10 and 20 are already in the diff → not repeated
        assert!(!ctx.contains("\n10 line10\n") && !ctx.contains("\n20 line20\n"));
    }
}
