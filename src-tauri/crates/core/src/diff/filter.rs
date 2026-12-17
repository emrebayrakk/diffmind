//! File filtering (default excludes + user include/exclude globs) and language detection.

use crate::models::DiffFile;
use globset::{Glob, GlobBuilder, GlobSet, GlobSetBuilder};

/// Built-in exclusions applied unless the user explicitly includes the file.
pub const DEFAULT_EXCLUDES: &[&str] = &[
    "**/node_modules/**",
    "**/bin/**",
    "**/obj/**",
    "**/dist/**",
    "**/build/**",
    "**/out/**",
    "**/target/**",
    "**/vendor/**",
    "**/.next/**",
    "**/coverage/**",
    "**/*.min.js",
    "**/*.min.css",
    "**/*.map",
    "**/*.Designer.cs",
    "**/*.g.cs",
    "**/*.generated.*",
    "**/*.pb.go",
    "**/*_pb2.py",
    "**/Migrations/*.Designer.cs",
    "**/package-lock.json",
    "**/yarn.lock",
    "**/pnpm-lock.yaml",
    "**/Cargo.lock",
    "**/poetry.lock",
    "**/composer.lock",
    "**/Gemfile.lock",
    "**/go.sum",
    "**/packages.lock.json",
    "**/*.snap",
    "**/*.svg",
];

const BINARY_EXT: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "bmp", "ico", "webp", "pdf", "zip", "gz", "tar", "7z", "rar", "exe", "dll", "so",
    "dylib", "class", "jar", "woff", "woff2", "ttf", "otf", "eot", "mp3", "mp4", "mov", "avi", "wasm", "bin", "dat",
    "db", "sqlite", "pyc", "nupkg",
];

fn build(patterns: &[String]) -> GlobSet {
    let mut b = GlobSetBuilder::new();
    for p in patterns {
        let p = p.trim();
        if p.is_empty() {
            continue;
        }
        // "bin/" style → "**/bin/**"; bare names "*.cs" → "**/*.cs"
        let pat = if p.ends_with('/') {
            format!("**/{}**", p.trim_start_matches("**/"))
        } else if !p.contains('/') {
            format!("**/{p}")
        } else {
            p.to_string()
        };
        if let Ok(g) = GlobBuilder::new(&pat).literal_separator(false).build() {
            b.add(g);
        } else if let Ok(g) = Glob::new(p) {
            b.add(g);
        }
    }
    b.build().unwrap_or_else(|_| GlobSet::empty())
}

#[derive(Clone)]
pub struct FileFilter {
    include: GlobSet,
    has_include: bool,
    exclude: GlobSet,
    defaults: GlobSet,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FilterDecision {
    Include,
    Exclude(String),
}

impl FileFilter {
    pub fn new(include: &[String], exclude: &[String]) -> Self {
        let defaults: Vec<String> = DEFAULT_EXCLUDES.iter().map(|s| s.to_string()).collect();
        Self {
            include: build(include),
            has_include: include.iter().any(|s| !s.trim().is_empty()),
            exclude: build(exclude),
            defaults: build(&defaults),
        }
    }

    pub fn decide(&self, file: &DiffFile) -> FilterDecision {
        let path = file.path();
        let explicitly_included = self.has_include && self.include.is_match(path);
        if self.has_include && !explicitly_included {
            return FilterDecision::Exclude("not matched by include patterns".into());
        }
        if self.exclude.is_match(path) {
            return FilterDecision::Exclude("matched project exclude pattern".into());
        }
        if file.is_binary || is_binary_path(path) {
            return FilterDecision::Exclude("binary file".into());
        }
        if !explicitly_included && self.defaults.is_match(path) {
            return FilterDecision::Exclude("generated, vendored or lock file (default exclusion)".into());
        }
        if file.patch_missing {
            return FilterDecision::Exclude("diff not provided by hosting platform (too large)".into());
        }
        FilterDecision::Include
    }

    pub fn matches_path(&self, path: &str) -> bool {
        (!self.has_include || self.include.is_match(path)) && !self.exclude.is_match(path)
    }
}

pub fn is_binary_path(path: &str) -> bool {
    path.rsplit('.')
        .next()
        .map(|e| BINARY_EXT.contains(&e.to_lowercase().as_str()))
        .unwrap_or(false)
}

pub fn language_for_path(path: &str) -> Option<&'static str> {
    let ext = path.rsplit('.').next()?.to_lowercase();
    Some(match ext.as_str() {
        "cs" => "csharp",
        "rs" => "rust",
        "js" | "mjs" | "cjs" => "javascript",
        "jsx" => "jsx",
        "ts" | "mts" | "cts" => "typescript",
        "tsx" => "tsx",
        "py" => "python",
        "go" => "go",
        "java" => "java",
        "kt" | "kts" => "kotlin",
        "rb" => "ruby",
        "php" => "php",
        "swift" => "swift",
        "c" | "h" => "c",
        "cpp" | "cc" | "cxx" | "hpp" => "cpp",
        "sql" => "sql",
        "json" => "json",
        "yml" | "yaml" => "yaml",
        "xml" | "csproj" | "props" | "targets" => "xml",
        "html" | "htm" | "cshtml" | "razor" => "html",
        "css" | "scss" | "less" => "css",
        "md" => "markdown",
        "sh" | "bash" => "bash",
        "ps1" => "powershell",
        "dart" => "dart",
        "vue" => "vue",
        "svelte" => "svelte",
        "toml" => "toml",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::FileStatus;

    fn f(p: &str) -> DiffFile {
        crate::diff::parser::parse_file_patch("@@ -1 +1 @@\n-a\n+b", Some(p.into()), Some(p.into()), FileStatus::Modified)
    }

    #[test]
    fn default_excludes() {
        let flt = FileFilter::new(&[], &[]);
        assert!(matches!(flt.decide(&f("web/node_modules/x/index.js")), FilterDecision::Exclude(_)));
        assert!(matches!(flt.decide(&f("src/obj/Debug/a.cs")), FilterDecision::Exclude(_)));
        assert!(matches!(flt.decide(&f("Forms/Main.Designer.cs")), FilterDecision::Exclude(_)));
        assert!(matches!(flt.decide(&f("package-lock.json")), FilterDecision::Exclude(_)));
        assert!(matches!(flt.decide(&f("assets/logo.png")), FilterDecision::Exclude(_)));
        assert_eq!(flt.decide(&f("src/Services/UserService.cs")), FilterDecision::Include);
    }

    #[test]
    fn user_patterns() {
        let flt = FileFilter::new(&["src/**".into()], &["*.test.js".into(), "legacy/".into()]);
        assert_eq!(flt.decide(&f("src/a.js")), FilterDecision::Include);
        assert!(matches!(flt.decide(&f("docs/a.md")), FilterDecision::Exclude(_)));
        assert!(matches!(flt.decide(&f("src/a.test.js")), FilterDecision::Exclude(_)));
        assert!(matches!(flt.decide(&f("src/legacy/old.js")), FilterDecision::Exclude(_)));
    }

    #[test]
    fn explicit_include_overrides_defaults() {
        let flt = FileFilter::new(&["**/package-lock.json".into()], &[]);
        assert_eq!(flt.decide(&f("package-lock.json")), FilterDecision::Include);
    }

    #[test]
    fn languages() {
        assert_eq!(language_for_path("a/b.cs"), Some("csharp"));
        assert_eq!(language_for_path("x.jsx"), Some("jsx"));
        assert_eq!(language_for_path("Makefile"), None);
    }
}
