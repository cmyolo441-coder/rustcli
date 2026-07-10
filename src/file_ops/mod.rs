use crate::utils::*;
use anyhow::Result;
use ignore::WalkBuilder;
use similar::{ChangeTag, TextDiff};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub enum FileOperation {
    Read(PathBuf),
    Write(PathBuf, String),
    Edit(PathBuf, String, String),
    Delete(PathBuf),
    Rename(PathBuf, PathBuf),
    Create(PathBuf, Option<String>),
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct FileInfo {
    pub path: PathBuf,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub size: u64,
    pub modified: String,
    pub permissions: String,
    pub line_count: Option<usize>,
    pub language: Option<String>,
}

impl FileInfo {
    pub fn from_path(path: &Path) -> Option<Self> {
        std::fs::metadata(path).ok().map(|meta| {
            let modified = meta.modified()
                .ok()
                .map(|t| {
                    let dt: chrono::DateTime<chrono::Local> = t.into();
                    dt.format("%Y-%m-%d %H:%M:%S").to_string()
                })
                .unwrap_or_else(|| "unknown".to_string());

            let permissions = format_permissions(meta.permissions());

            let line_count = if meta.is_file() {
                std::fs::read_to_string(path).ok().map(|c| c.lines().count())
            } else {
                None
            };

            let language = path.extension()
                .and_then(|e| e.to_str())
                .map(|e| get_language_name(e).to_string());

            FileInfo {
                path: path.to_path_buf(),
                is_dir: meta.is_dir(),
                is_symlink: meta.file_type().is_symlink(),
                size: meta.len(),
                modified,
                permissions,
                line_count,
                language,
            }
        })
    }
}

fn format_permissions(perms: std::fs::Permissions) -> String {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = perms.mode();
        let user = if mode & 0o400 != 0 { 'r' } else { '-' };
        let write = if mode & 0o200 != 0 { 'w' } else { '-' };
        let exec = if mode & 0o100 != 0 { 'x' } else { '-' };
        let group_r = if mode & 0o040 != 0 { 'r' } else { '-' };
        let group_w = if mode & 0o020 != 0 { 'w' } else { '-' };
        let group_x = if mode & 0o010 != 0 { 'x' } else { '-' };
        let other_r = if mode & 0o004 != 0 { 'r' } else { '-' };
        let other_w = if mode & 0o002 != 0 { 'w' } else { '-' };
        let other_x = if mode & 0o001 != 0 { 'x' } else { '-' };
        format!("{}{}{}{}{}{}{}{}{}", user, write, exec, group_r, group_w, group_x, other_r, other_w, other_x)
    }
    #[cfg(not(unix))]
    {
        if perms.readonly() { "r--r--r--" } else { "rw-rw-rw-" }.to_string()
    }
}

fn get_language_name(ext: &str) -> &'static str {
    match ext {
        "rs" => "Rust",
        "py" => "Python",
        "js" => "JavaScript",
        "ts" => "TypeScript",
        "tsx" => "TSX",
        "jsx" => "JSX",
        "go" => "Go",
        "rb" => "Ruby",
        "java" => "Java",
        "c" => "C",
        "cpp" | "cc" | "cxx" => "C++",
        "h" | "hpp" => "C/C++ Header",
        "cs" => "C#",
        "php" => "PHP",
        "swift" => "Swift",
        "kt" | "kts" => "Kotlin",
        "scala" => "Scala",
        "r" => "R",
        "sql" => "SQL",
        "sh" | "bash" | "zsh" => "Shell",
        "yaml" | "yml" => "YAML",
        "json" => "JSON",
        "toml" => "TOML",
        "md" | "markdown" => "Markdown",
        "html" => "HTML",
        "css" => "CSS",
        "scss" => "SCSS",
        "less" => "Less",
        "dockerfile" | "Dockerfile" => "Dockerfile",
        "makefile" | "Makefile" => "Makefile",
        "lua" => "Lua",
        "zig" => "Zig",
        "dart" => "Dart",
        "ex" | "exs" => "Elixir",
        "erl" => "Erlang",
        "hs" => "Haskell",
        "clj" | "cljs" => "Clojure",
        "svelte" => "Svelte",
        "vue" => "Vue",
        "astro" => "Astro",
        "sol" => "Solidity",
        _ => "",
    }
}

#[allow(dead_code)]
pub struct FileOps {
    max_file_size: u64,
    allowed_extensions: Option<Vec<String>>,
    blocked_paths: Vec<PathBuf>,
}

#[allow(dead_code)]
impl FileOps {
    pub fn new() -> Self {
        Self {
            max_file_size: 10 * 1024 * 1024, // 10MB
            allowed_extensions: None,
            blocked_paths: vec![
                PathBuf::from("/etc/shadow"),
                PathBuf::from("/etc/gshadow"),
                PathBuf::from("/etc/sudoers"),
            ],
        }
    }

    pub async fn read_file(&self, path_str: &str) -> Result<String> {
        let path = self.resolve_path(path_str)?;

        if !path.exists() {
            anyhow::bail!("File not found: {}", path.display());
        }

        if !path.is_file() {
            anyhow::bail!("Not a file: {}", path.display());
        }

        let meta = std::fs::metadata(&path)?;
        if meta.len() > self.max_file_size {
            anyhow::bail!("File too large ({}). Max: {}", format_bytes(meta.len()), format_bytes(self.max_file_size));
        }

        if is_binary(&path) {
            anyhow::bail!("Cannot read binary file: {}", path.display());
        }

        let content = std::fs::read_to_string(&path)?;
        Ok(content)
    }

    pub async fn read_file_lines(&self, path_str: &str, start: usize, count: usize) -> Result<(Vec<String>, usize)> {
        let content = self.read_file(path_str).await?;
        let lines: Vec<String> = content.lines().skip(start).take(count).map(|l| l.to_string()).collect();
        let total_lines = content.lines().count();
        Ok((lines, total_lines))
    }

    pub async fn write_file(&self, path_str: &str, content: &str) -> Result<()> {
        let path = self.resolve_path(path_str)?;

        if let Some(parent) = path.parent() {
            if !parent.exists() {
                std::fs::create_dir_all(parent)?;
            }
        }

        // Backup if the file exists
        if path.exists() {
            let backup_path = path.with_extension(format!(
                "{}.bak",
                path.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default()
            ));
            std::fs::copy(&path, &backup_path).ok();
        }

        std::fs::write(&path, content)?;
        Ok(())
    }

    pub async fn edit_file(&self, path_str: &str, old_string: &str, new_string: &str) -> Result<String> {
        let path = self.resolve_path(path_str)?;
        let content = self.read_file(&path.to_string_lossy()).await?;

        if !content.contains(old_string) {
            // Try to find similar text
            let similar = self.find_similar(&content, old_string);
            if let Some(sim) = similar {
                anyhow::bail!(
                    "Could not find exact match for old_string.\nDid you mean:\n  '{}'",
                    truncate(&sim, 80)
                );
            }
            anyhow::bail!("Could not find '{}' in file", truncate(old_string, 60));
        }

        let new_content = content.replace(old_string, new_string);

        if new_content == content {
            anyhow::bail!("No changes made - new_string matches old_string");
        }

        self.write_file(path_str, &new_content).await?;

        let diff = self.generate_diff(&content, old_string, old_string, new_string);
        Ok(diff)
    }

    pub async fn delete_file(&self, path_str: &str) -> Result<()> {
        let path = self.resolve_path(path_str)?;

        if !path.exists() {
            anyhow::bail!("File not found: {}", path.display());
        }

        // Move to trash instead of permanent delete
        let trash_dir = std::env::temp_dir().join("rustcli-trash");

        std::fs::create_dir_all(&trash_dir)?;

        let timestamp = chrono::Local::now().format("%Y%m%d%H%M%S%3f");
        let trash_name = format!("{}_{}", timestamp, path.file_name().unwrap_or_default().to_string_lossy());
        let trash_path = trash_dir.join(&trash_name);

        std::fs::rename(&path, &trash_path)?;
        Ok(())
    }

    pub async fn list_directory(&self, path_str: &str) -> Result<Vec<FileInfo>> {
        let path = self.resolve_path(path_str)?;

        if !path.is_dir() {
            anyhow::bail!("Not a directory: {}", path.display());
        }

        let mut entries: Vec<FileInfo> = WalkDir::new(&path)
            .max_depth(1)
            .sort_by(|a, b| {
                let a_is_dir = a.file_type().is_dir();
                let b_is_dir = b.file_type().is_dir();
                if a_is_dir != b_is_dir {
                    b_is_dir.cmp(&a_is_dir)
                } else {
                    a.file_name().cmp(b.file_name())
                }
            })
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| {
                let entry_path = e.path();
                entry_path != path
            })
            .filter_map(|e| FileInfo::from_path(e.path()))
            .collect();

        // Add directory sizes
        for entry in &mut entries {
            if entry.is_dir {
                entry.line_count = None;
                let size: u64 = WalkDir::new(&entry.path)
                    .into_iter()
                    .filter_map(|e| e.ok())
                    .filter(|e| e.file_type().is_file())
                    .filter_map(|e| e.metadata().ok())
                    .map(|m| m.len())
                    .sum();
                entry.size = size;
            }
        }

        Ok(entries)
    }

    pub async fn find_files(&self, pattern: &str, root: &str) -> Result<Vec<PathBuf>> {
        let root_path = self.resolve_path(root)?;
        let mut results = Vec::new();

        let walker = WalkBuilder::new(&root_path)
            .standard_filters(true)
            .max_depth(Some(10))
            .build();

        for entry in walker.filter_map(|e| e.ok()) {
            if entry.file_type().unwrap().is_file() {
                let path = entry.path();
                if glob_match(pattern, path) {
                    results.push(path.to_path_buf());
                }
            }
        }

        Ok(results)
    }

    pub async fn search_content(&self, pattern: &str, root: &str, max_results: usize) -> Result<Vec<(PathBuf, Vec<usize>)>> {
        let root_path = self.resolve_path(root)?;
        let re = regex::Regex::new(pattern)?;
        let mut results = Vec::new();

        let walker = WalkBuilder::new(&root_path)
            .standard_filters(true)
            .max_depth(Some(10))
            .build();

        for entry in walker.filter_map(|e| e.ok()) {
            if entry.file_type().unwrap().is_file() {
                let path = entry.path();
                if is_binary(path) {
                    continue;
                }
                if let Ok(content) = std::fs::read_to_string(path) {
                    let lines: Vec<usize> = content.lines().enumerate()
                        .filter(|(_, line)| re.is_match(line))
                        .map(|(i, _)| i + 1)
                        .collect();
                    if !lines.is_empty() {
                        results.push((path.to_path_buf(), lines));
                        if results.len() >= max_results {
                            break;
                        }
                    }
                }
            }
        }

        Ok(results)
    }

    pub async fn create_directory(&self, path_str: &str) -> Result<()> {
        let path = self.resolve_path(path_str)?;
        std::fs::create_dir_all(&path)?;
        Ok(())
    }

    pub async fn copy_file(&self, from: &str, to: &str) -> Result<()> {
        let src = self.resolve_path(from)?;
        let dst = self.resolve_path(to)?;

        if let Some(parent) = dst.parent() {
            if !parent.exists() {
                std::fs::create_dir_all(parent)?;
            }
        }

        std::fs::copy(&src, &dst)?;
        Ok(())
    }

    pub async fn move_file(&self, from: &str, to: &str) -> Result<()> {
        let src = self.resolve_path(from)?;
        let dst = self.resolve_path(to)?;

        if let Some(parent) = dst.parent() {
            if !parent.exists() {
                std::fs::create_dir_all(parent)?;
            }
        }

        std::fs::rename(&src, &dst)?;
        Ok(())
    }

    pub async fn file_info(&self, path_str: &str) -> Result<FileInfo> {
        let path = self.resolve_path(path_str)?;
        FileInfo::from_path(&path)
            .ok_or_else(|| anyhow::anyhow!("Cannot get info for: {}", path.display()))
    }

    pub fn generate_diff(&self, old_content: &str, _old_string: &str, old_search: &str, new_string: &str) -> String {
        let new_content = old_content.replace(old_search, new_string);
        let diff = TextDiff::from_lines(old_content, &new_content);
        let mut output = String::new();

        for change in diff.iter_all_changes() {
            let sign = match change.tag() {
                ChangeTag::Delete => "-",
                ChangeTag::Insert => "+",
                ChangeTag::Equal => " ",
            };
            output.push_str(&format!("{}{}", sign, change.value()));
        }

        output
    }

    fn find_similar(&self, content: &str, search: &str) -> Option<String> {
        let search_lower = search.to_lowercase();
        for line in content.lines() {
            let line_lower = line.to_lowercase();
            if line_lower.contains(&search_lower) || search_lower.contains(&line_lower) {
                return Some(line.to_string());
            }
            let distance = strsim_distance(line_lower.as_str(), search_lower.as_str());
            if distance < 5 {
                return Some(line.to_string());
            }
        }
        None
    }

    fn resolve_path(&self, path_str: &str) -> Result<PathBuf> {
        let path = PathBuf::from(shellexpand::tilde(path_str).as_ref());
        let canonical = if path.is_absolute() {
            if path.exists() {
                std::fs::canonicalize(&path).unwrap_or(path)
            } else {
                path
            }
        } else {
            let cwd = std::env::current_dir()?;
            let joined = cwd.join(&path);
            if joined.exists() {
                std::fs::canonicalize(&joined).unwrap_or(joined)
            } else {
                joined
            }
        };

        // Security check
        for blocked in &self.blocked_paths {
            if canonical.starts_with(blocked) {
                anyhow::bail!("Access denied: {}", canonical.display());
            }
        }

        Ok(canonical)
    }
}

#[allow(clippy::needless_range_loop)]
fn strsim_distance(a: &str, b: &str) -> usize {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let a_len = a_chars.len();
    let b_len = b_chars.len();

    if a_len == 0 { return b_len; }
    if b_len == 0 { return a_len; }

    let mut matrix = vec![vec![0usize; b_len + 1]; a_len + 1];
    for i in 0..=a_len {
        matrix[i][0] = i;
    }
    for j in 0..=b_len {
        matrix[0][j] = j;
    }

    for i in 1..=a_len {
        for j in 1..=b_len {
            let cost = if a_chars[i-1] == b_chars[j-1] { 0 } else { 1 };
            matrix[i][j] = std::cmp::min(
                std::cmp::min(matrix[i-1][j] + 1, matrix[i][j-1] + 1),
                matrix[i-1][j-1] + cost
            );
        }
    }

    matrix[a_len][b_len]
}

#[allow(dead_code)]
pub async fn format_file_list(files: &[FileInfo], show_details: bool) -> String {
    let mut output = String::new();

    for file in files {
        if show_details {
            let icon = if file.is_dir { "📁" } else { "📄" };
            output.push_str(&format!(
                "{} {:>8} {} {} {}",
                icon,
                format_bytes(file.size),
                file.permissions,
                file.modified,
                file.path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()
            ));
            if let Some(lang) = &file.language {
                output.push_str(&format!(" [{}]", lang));
            }
            if let Some(lines) = file.line_count {
                output.push_str(&format!(" ({} lines)", lines));
            }
            output.push('\n');
        } else {
            let suffix = if file.is_dir { "/" } else { "" };
            output.push_str(&format!(
                "{}{}\n",
                file.path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default(),
                suffix
            ));
        }
    }

    output
}
