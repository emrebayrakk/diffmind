//! Project memory: a compact, cached summary of the repository structure (folders, languages,
//! frameworks, key manifests) plus user notes. It is built once from the file tree, without
//! any AI call, and refreshed only when stale, so reviews don't re-explore the project.

use crate::database::{from_json, json, Db};
use crate::diff::filter::language_for_path;
use crate::util::now;
use crate::Result;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::collections::BTreeMap;

/// Memory older than this is rebuilt on the next review.
pub const MAX_AGE_DAYS: i64 = 7;
const MAX_DIGEST_CHARS: usize = 1400;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProjectMemory {
    pub project_id: String,
    pub digest: String,
    pub languages: Vec<String>,
    pub frameworks: Vec<String>,
    pub file_count: i64,
    pub notes: String,
    pub source_ref: Option<String>,
    pub generated_at: Option<String>,
}

impl ProjectMemory {
    pub fn is_stale(&self, git_ref: &str) -> bool {
        let Some(at) = self.generated_at.as_deref().and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok()) else { return true };
        self.digest.is_empty() || self.source_ref.as_deref() != Some(git_ref) || (chrono::Utc::now() - at.with_timezone(&chrono::Utc)).num_days() >= MAX_AGE_DAYS
    }

    /// Text added to review prompts (empty when there is nothing useful).
    pub fn prompt_text(&self) -> String {
        let mut s = String::new();
        if !self.digest.is_empty() {
            s.push_str(&self.digest);
        }
        if !self.notes.trim().is_empty() {
            s.push_str("\nTeam notes: ");
            s.push_str(self.notes.trim());
        }
        s
    }
}

const MARKERS: &[(&str, &str)] = &[
    ("package.json", "Node.js"),
    ("tsconfig.json", "TypeScript"),
    ("vite.config", "Vite"),
    ("next.config", "Next.js"),
    ("angular.json", "Angular"),
    ("nuxt.config", "Nuxt"),
    (".csproj", ".NET"),
    (".sln", ".NET solution"),
    ("appsettings.json", "ASP.NET Core"),
    ("Migrations/", "EF Core migrations"),
    ("Cargo.toml", "Rust"),
    ("tauri.conf.json", "Tauri"),
    ("go.mod", "Go"),
    ("pom.xml", "Maven"),
    ("build.gradle", "Gradle"),
    ("pyproject.toml", "Python"),
    ("requirements.txt", "Python"),
    ("manage.py", "Django"),
    ("composer.json", "PHP Composer"),
    ("artisan", "Laravel"),
    ("Gemfile", "Ruby"),
    ("pubspec.yaml", "Flutter/Dart"),
    ("Dockerfile", "Docker"),
    ("docker-compose", "Docker Compose"),
    (".github/workflows/", "GitHub Actions"),
    (".gitlab-ci.yml", "GitLab CI"),
    ("tailwind", "Tailwind CSS"),
    ("prisma/schema.prisma", "Prisma"),
];

const SKIP_DIRS: &[&str] = &["node_modules/", "bin/", "obj/", "dist/", "build/", "target/", "vendor/", ".git/", ".next/", "coverage/"];

/// Build a compact structure digest from repository file paths.
pub fn build_digest(paths: &[String]) -> (String, Vec<String>, Vec<String>) {
    let paths: Vec<&String> = paths.iter().filter(|p| !SKIP_DIRS.iter().any(|d| p.contains(d))).collect();
    let mut frameworks: Vec<String> = vec![];
    for (marker, name) in MARKERS {
        if paths.iter().any(|p| p.contains(marker)) && !frameworks.contains(&name.to_string()) {
            frameworks.push(name.to_string());
        }
    }
    let mut langs: BTreeMap<&'static str, usize> = BTreeMap::new();
    for p in &paths {
        if let Some(l) = language_for_path(p) {
            if !matches!(l, "json" | "yaml" | "markdown" | "xml" | "toml") {
                *langs.entry(l).or_default() += 1;
            }
        }
    }
    let mut lang_sorted: Vec<(&str, usize)> = langs.into_iter().collect();
    lang_sorted.sort_by(|a, b| b.1.cmp(&a.1));
    let languages: Vec<String> = lang_sorted.iter().take(6).map(|(l, _)| l.to_string()).collect();

    // Directory tree, two levels deep, with file counts.
    let mut dirs: BTreeMap<String, usize> = BTreeMap::new();
    let mut root_files: Vec<&str> = vec![];
    for p in &paths {
        let parts: Vec<&str> = p.split('/').collect();
        match parts.len() {
            1 => root_files.push(parts[0]),
            2 => *dirs.entry(format!("{}/", parts[0])).or_default() += 1,
            _ => *dirs.entry(format!("{}/{}/", parts[0], parts[1])).or_default() += 1,
        }
    }
    let mut top: Vec<(String, usize)> = dirs.into_iter().collect();
    top.sort_by(|a, b| b.1.cmp(&a.1));
    let mut tree: Vec<String> = top.iter().take(24).map(|(d, n)| format!("{d}({n})")).collect();
    tree.sort();

    let mut s = format!(
        "{} files. Languages: {}. Stack: {}.\nLayout: {}",
        paths.len(),
        if languages.is_empty() { "-".into() } else { lang_sorted.iter().take(6).map(|(l, n)| format!("{l} {n}")).collect::<Vec<_>>().join(", ") },
        if frameworks.is_empty() { "-".into() } else { frameworks.join(", ") },
        tree.join(" ")
    );
    let key_root: Vec<&&str> = root_files.iter().filter(|f| !f.starts_with('.') || f.contains("gitlab-ci")).take(12).collect();
    if !key_root.is_empty() {
        s.push_str(&format!("\nRoot files: {}", key_root.iter().map(|x| **x).collect::<Vec<_>>().join(", ")));
    }
    if s.len() > MAX_DIGEST_CHARS {
        let mut cut = MAX_DIGEST_CHARS;
        while !s.is_char_boundary(cut) {
            cut -= 1;
        }
        s.truncate(cut);
        s.push('…');
    }
    (s, languages, frameworks)
}

pub async fn get(db: &Db, project_id: &str) -> Result<ProjectMemory> {
    let r = sqlx::query("SELECT * FROM project_memory WHERE project_id = ?").bind(project_id).fetch_optional(db).await?;
    Ok(match r {
        Some(r) => ProjectMemory {
            project_id: r.get("project_id"),
            digest: r.get("digest"),
            languages: from_json(r.get("languages_json")),
            frameworks: from_json(r.get("frameworks_json")),
            file_count: r.get("file_count"),
            notes: r.get("notes"),
            source_ref: r.get("source_ref"),
            generated_at: r.get("generated_at"),
        },
        None => ProjectMemory { project_id: project_id.to_string(), ..Default::default() },
    })
}

pub async fn save_digest(db: &Db, project_id: &str, paths: &[String], git_ref: &str) -> Result<ProjectMemory> {
    let (digest, languages, frameworks) = build_digest(paths);
    sqlx::query("INSERT INTO project_memory (project_id, digest, languages_json, frameworks_json, file_count, source_ref, generated_at) VALUES (?,?,?,?,?,?,?)
                 ON CONFLICT(project_id) DO UPDATE SET digest=excluded.digest, languages_json=excluded.languages_json, frameworks_json=excluded.frameworks_json, file_count=excluded.file_count, source_ref=excluded.source_ref, generated_at=excluded.generated_at")
        .bind(project_id)
        .bind(&digest)
        .bind(json(&languages))
        .bind(json(&frameworks))
        .bind(paths.len() as i64)
        .bind(git_ref)
        .bind(now())
        .execute(db)
        .await?;
    get(db, project_id).await
}

pub async fn save_notes(db: &Db, project_id: &str, notes: &str) -> Result<ProjectMemory> {
    let notes: String = notes.chars().take(2000).collect();
    sqlx::query("INSERT INTO project_memory (project_id, notes) VALUES (?, ?) ON CONFLICT(project_id) DO UPDATE SET notes = excluded.notes")
        .bind(project_id)
        .bind(&notes)
        .execute(db)
        .await?;
    get(db, project_id).await
}

/// Findings the team rejected in this project (most recent first): (fingerprint, "title — path").
pub async fn rejected_findings(db: &Db, project_id: &str, limit: i64) -> Result<Vec<(String, String)>> {
    let rows = sqlx::query(
        "SELECT f.fingerprint, f.title, f.file_path FROM findings f JOIN review_executions e ON e.id = f.execution_id
         WHERE e.project_id = ? AND f.status = 'rejected' GROUP BY f.fingerprint ORDER BY MAX(f.updated_at) DESC LIMIT ?",
    )
    .bind(project_id)
    .bind(limit)
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.get::<String, _>("fingerprint"), format!("{} — {}", r.get::<String, _>("title"), r.get::<String, _>("file_path")))).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digest_is_compact_and_detects_stack() {
        let mut paths: Vec<String> = vec![
            "package.json", "vite.config.js", "src/main.jsx", "src/app/App.jsx", "src/pages/a.jsx", "src/pages/b.jsx",
            "src-tauri/Cargo.toml", "src-tauri/tauri.conf.json", "src-tauri/src/lib.rs", "node_modules/x/index.js", "README.md",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        for i in 0..2000 {
            paths.push(format!("src/generated/file{i}.js"));
        }
        let (d, langs, fw) = build_digest(&paths);
        assert!(d.len() <= MAX_DIGEST_CHARS + 3, "digest too long: {}", d.len());
        assert!(fw.contains(&"Node.js".to_string()) && fw.contains(&"Rust".to_string()) && fw.contains(&"Tauri".to_string()));
        assert_eq!(langs[0], "javascript");
        assert!(!d.contains("node_modules"));
    }

    #[test]
    fn staleness() {
        let m = ProjectMemory { digest: "x".into(), source_ref: Some("main".into()), generated_at: Some(now()), ..Default::default() };
        assert!(!m.is_stale("main"));
        assert!(m.is_stale("develop"));
        assert!(ProjectMemory::default().is_stale("main"));
    }
}
