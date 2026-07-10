use anyhow::Result;
use std::path::Path;
use std::process::Command;

pub struct GitManager;

#[allow(dead_code)]
impl GitManager {
    pub fn new() -> Self {
        Self
    }

    pub fn is_repo(&self, path: &Path) -> bool {
        path.join(".git").exists()
    }

    pub fn status(&self, path: &Path) -> Result<String> {
        let path_str = path.to_str().unwrap_or("");
        let output = Command::new("git")
            .args(["-C", path_str, "status", "--short"])
            .output()?;
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }

    pub fn diff(&self, path: &Path) -> Result<String> {
        let path_str = path.to_str().unwrap_or("");
        let output = Command::new("git")
            .args(["-C", path_str, "diff"])
            .output()?;
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }

    pub fn log(&self, path: &Path, count: usize) -> Result<String> {
        let path_str = path.to_str().unwrap_or("");
        let output = Command::new("git")
            .args([
                "-C", path_str,
                "log", &format!("--max-count={}", count),
                "--oneline", "--graph", "--decorate",
            ])
            .output()?;
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }

    pub fn branches(&self, path: &Path) -> Result<Vec<String>> {
        let path_str = path.to_str().unwrap_or("");
        let output = Command::new("git")
            .args(["-C", path_str, "branch"])
            .output()?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        Ok(stdout.lines().map(|l| l.trim().to_string()).collect())
    }

    pub fn current_branch(&self, path: &Path) -> Result<String> {
        let path_str = path.to_str().unwrap_or("");
        let output = Command::new("git")
            .args(["-C", path_str, "rev-parse", "--abbrev-ref", "HEAD"])
            .output()?;
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    pub fn add(&self, path: &Path, files: &[&str]) -> Result<String> {
        let path_str = path.to_str().unwrap_or("");
        let mut cmd = Command::new("git");
        cmd.arg("-C").arg(path_str).arg("add");
        for f in files {
            cmd.arg(f);
        }
        let output = cmd.output()?;
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }

    pub fn commit(&self, path: &Path, message: &str) -> Result<String> {
        let path_str = path.to_str().unwrap_or("");
        let output = Command::new("git")
            .args(["-C", path_str, "commit", "-m", message])
            .output()?;
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }

    pub fn stash(&self, path: &Path) -> Result<String> {
        let path_str = path.to_str().unwrap_or("");
        let output = Command::new("git")
            .args(["-C", path_str, "stash"])
            .output()?;
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }

    pub fn stash_pop(&self, path: &Path) -> Result<String> {
        let path_str = path.to_str().unwrap_or("");
        let output = Command::new("git")
            .args(["-C", path_str, "stash", "pop"])
            .output()?;
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }

    pub fn get_modified_files(&self, path: &Path) -> Result<Vec<String>> {
        let path_str = path.to_str().unwrap_or("");
        let output = Command::new("git")
            .args(["-C", path_str, "status", "--porcelain"])
            .output()?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        Ok(stdout.lines()
            .filter_map(|l| {
                let trimmed = l.trim();
                if trimmed.is_empty() || trimmed.starts_with('#') {
                    None
                } else {
                    Some(trimmed[3..].to_string())
                }
            })
            .collect())
    }

    pub fn get_unpushed_commits(&self, path: &Path) -> Result<Vec<String>> {
        let path_str = path.to_str().unwrap_or("");
        let output = Command::new("git")
            .args(["-C", path_str, "log", "@{u}..HEAD", "--oneline"])
            .output()?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        Ok(stdout.lines().map(|l| l.to_string()).collect())
    }
}
