use anyhow::Result;
use chrono::Local;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use unicode_width::UnicodeWidthStr;

pub static HOME_DIR: LazyLock<PathBuf> = LazyLock::new(|| {
    std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/"))
});

pub static CONFIG_DIR: LazyLock<PathBuf> = LazyLock::new(|| {
    let base = std::env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| HOME_DIR.join(".config"));
    base.join("rustcli")
});

pub static DATA_DIR: LazyLock<PathBuf> = LazyLock::new(|| {
    let base = std::env::var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| HOME_DIR.join(".local").join("share"));
    base.join("rustcli")
});

#[allow(dead_code)]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Range {
    pub start: Position,
    pub end: Position,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(dead_code)]
pub enum FileChangeType {
    Created,
    Modified,
    Deleted,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileEvent {
    pub path: PathBuf,
    pub change_type: FileChangeType,
    pub timestamp: i64,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct Message {
    pub role: String,
    pub content: String,
    pub timestamp: i64,
    pub tool_calls: Option<Vec<ToolCall>>,
    pub tool_results: Option<Vec<ToolResult>>,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: serde_json::Value,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolResult {
    pub tool_call_id: String,
    pub output: String,
    pub is_error: bool,
}

#[allow(dead_code)]
impl Message {
    pub fn new(role: String, content: String) -> Self {
        Self {
            role,
            content,
            timestamp: Local::now().timestamp_millis(),
            tool_calls: None,
            tool_results: None,
        }
    }

    pub fn with_tool_calls(role: String, content: String, calls: Vec<ToolCall>) -> Self {
        Self {
            role,
            content,
            timestamp: Local::now().timestamp_millis(),
            tool_calls: Some(calls),
            tool_results: None,
        }
    }

    pub fn with_tool_results(role: String, content: String, results: Vec<ToolResult>) -> Self {
        Self {
            role,
            content,
            timestamp: Local::now().timestamp_millis(),
            tool_calls: None,
            tool_results: Some(results),
        }
    }
}

pub fn truncate(s: &str, max_width: usize) -> String {
    if s.width() <= max_width {
        return s.to_string();
    }
    let mut width = 0;
    let mut result = String::new();
    for c in s.chars() {
        let w = UnicodeWidthStr::width(c.to_string().as_str());
        if width + w > max_width - 1 {
            result.push('…');
            break;
        }
        result.push(c);
        width += w;
    }
    result
}

pub fn sanitize_filename(s: &str) -> String {
    let re = Regex::new(r"[^a-zA-Z0-9._-]").unwrap();
    re.replace_all(s, "_").to_string()
}

pub fn format_bytes(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
    let mut size = bytes as f64;
    let mut unit_idx = 0;
    while size >= 1024.0 && unit_idx < UNITS.len() - 1 {
        size /= 1024.0;
        unit_idx += 1;
    }
    format!("{:.2} {}", size, UNITS[unit_idx])
}

#[allow(dead_code)]
pub fn format_duration(ms: i64) -> String {
    let secs = ms / 1000;
    let mins = secs / 60;
    let hours = mins / 60;
    let secs = secs % 60;
    let mins = mins % 60;
    if hours > 0 {
        format!("{}h {}m {}s", hours, mins, secs)
    } else if mins > 0 {
        format!("{}m {}s", mins, secs)
    } else {
        format!("{}s", secs)
    }
}

pub fn ensure_dir(path: &Path) -> Result<()> {
    if !path.exists() {
        std::fs::create_dir_all(path)?;
    }
    Ok(())
}

pub fn is_binary(path: &Path) -> bool {
    if let Ok(content) = std::fs::read(path) {
        let null_count = content.iter().take(8192).filter(|&&b| b == 0).count();
        null_count > 0
    } else {
        false
    }
}

#[allow(dead_code)]
pub fn read_file_safe(path: &Path) -> Result<String> {
    if !path.exists() {
        anyhow::bail!("File not found: {}", path.display());
    }
    if is_binary(path) {
        anyhow::bail!("Cannot read binary file: {}", path.display());
    }
    Ok(std::fs::read_to_string(path)?)
}

#[allow(dead_code)]
pub fn glob_match(pattern: &str, path: &Path) -> bool {
    let pattern = if cfg!(windows) {
        pattern.replace('/', "\\")
    } else {
        pattern.to_string()
    };
    let re_str = glob_to_regex(&pattern);
    let re = Regex::new(&re_str).unwrap();
    re.is_match(&path.to_string_lossy())
}

#[allow(dead_code)]
fn glob_to_regex(pattern: &str) -> String {
    let mut re = String::from("^");
    for ch in pattern.chars() {
        match ch {
            '*' => re.push_str(".*"),
            '?' => re.push('.'),
            '.' => re.push_str("\\."),
            '/' => re.push('/'),
            '\\' => re.push_str("\\\\"),
            '[' => re.push('['),
            ']' => re.push(']'),
            '{' => re.push('('),
            '}' => re.push(')'),
            ',' => re.push('|'),
            _ => re.push(ch),
        }
    }
    re.push('$');
    re
}

#[allow(dead_code)]
pub fn split_lines(s: &str) -> Vec<String> {
    s.lines().map(|l| l.to_string()).collect()
}

#[allow(dead_code)]
pub fn join_lines(lines: &[String]) -> String {
    lines.join("\n")
}

#[allow(unused_imports)]
pub mod prelude {
    pub use super::*;
    pub use anyhow::Result;
    pub use serde::{Deserialize, Serialize};
    pub use std::path::PathBuf;
    pub use std::sync::Arc;
    pub use tokio::sync::Mutex;
}
