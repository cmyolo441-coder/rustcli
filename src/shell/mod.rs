use anyhow::Result;
use duct::cmd;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ShellCommand {
    pub command: String,
    pub args: Vec<String>,
    pub workdir: Option<PathBuf>,
    pub timeout_secs: u64,
    pub env_vars: Vec<(String, String)>,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ShellResult {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
    pub duration_ms: u64,
    pub command: String,
    pub success: bool,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum ShellPermission {
    Allowed,
    Denied(String),
    Prompt,
}

#[allow(dead_code)]
pub struct ShellManager {
    history: Arc<Mutex<Vec<ShellResult>>>,
    max_history: usize,
    working_dir: Arc<Mutex<PathBuf>>,
    allowed_commands: Vec<String>,
    blocked_commands: Vec<String>,
}

impl ShellManager {
    pub fn new() -> Self {
        Self {
            history: Arc::new(Mutex::new(Vec::with_capacity(1000))),
            max_history: 1000,
            working_dir: Arc::new(Mutex::new(
                std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"))
            )),
            allowed_commands: vec![],
            blocked_commands: vec![
                "rm -rf /".to_string(),
                "mkfs".to_string(),
                "dd if=/dev/zero".to_string(),
                ":(){ :|:& };:".to_string(),
                "chmod 000".to_string(),
            ],
        }
    }

    pub async fn execute(&self, command: &str) -> Result<ShellResult> {
        self.execute_with_timeout(command, 120).await
    }

    pub async fn execute_with_timeout(&self, command: &str, timeout_secs: u64) -> Result<ShellResult> {
        let start = Instant::now();
        let workdir = self.working_dir.lock().await.clone();

        // Parse command
        let parts = shell_words_split(command);
        let cmd_name = parts.first().map(|s| s.as_str()).unwrap_or("");
        let _args = &parts[1..];

        // Security check
        self.check_permission(cmd_name, command)?;

        // Execute
        let shell = if cfg!(windows) { "cmd" } else { "sh" };
        let shell_arg = if cfg!(windows) { "/C" } else { "-c" };

        let cmd_str = command.to_string();
        let wd = workdir.clone();
        let output = tokio::time::timeout(
            Duration::from_secs(timeout_secs),
            tokio::task::spawn_blocking(move || {
                cmd(shell, &[shell_arg, &cmd_str])
                    .dir(&wd)
                    .unchecked()
                    .stdout_capture()
                    .stderr_capture()
                    .run()
            })
        ).await;

        let duration = start.elapsed();
        let duration_ms = duration.as_millis() as u64;

        let result = match output {
            Ok(Ok(Ok(out))) => {
                let stdout = String::from_utf8_lossy(&out.stdout).to_string();
                let stderr = String::from_utf8_lossy(&out.stderr).to_string();
                let exit_code = out.status.code().unwrap_or(-1);

                ShellResult {
                    stdout: stdout.trim().to_string(),
                    stderr: stderr.trim().to_string(),
                    exit_code,
                    duration_ms,
                    command: command.to_string(),
                    success: exit_code == 0,
                }
            }
            Ok(Ok(Err(e))) => ShellResult {
                stdout: String::new(),
                stderr: format!("Command failed: {}", e),
                exit_code: -1,
                duration_ms,
                command: command.to_string(),
                success: false,
            },
            Ok(Err(_)) => ShellResult {
                stdout: String::new(),
                stderr: "Task panicked".to_string(),
                exit_code: -1,
                duration_ms,
                command: command.to_string(),
                success: false,
            },
            Err(_) => ShellResult {
                stdout: String::new(),
                stderr: format!("Command timed out after {}s", timeout_secs),
                exit_code: -1,
                duration_ms,
                command: command.to_string(),
                success: false,
            },
        };

        let mut history = self.history.lock().await;
        history.push(result.clone());
        if history.len() > self.max_history {
            history.remove(0);
        }

        if result.success {
            Ok(result)
        } else {
            anyhow::bail!("Shell command failed: {}", result.stderr)
        }
    }

    #[allow(dead_code)]
    pub async fn execute_piped(&self, commands: &[&str]) -> Result<ShellResult> {
        let full_cmd = commands.join(" | ");
        self.execute(&full_cmd).await
    }

    #[allow(dead_code)]
    pub async fn execute_script(&self, script: &str) -> Result<ShellResult> {
        let temp_dir = std::env::temp_dir();
        let script_path = temp_dir.join(format!("rustcli_script_{}.sh", std::process::id()));
        std::fs::write(&script_path, script)?;
        let result = self.execute(&format!("sh {}", script_path.display())).await;
        let _ = std::fs::remove_file(&script_path);
        result
    }

    #[allow(dead_code)]
    pub async fn stream_output<F>(&self, command: &str, on_output: F) -> Result<ShellResult>
    where
        F: Fn(String) + Send + 'static,
    {
        let workdir = self.working_dir.lock().await.clone();
        let shell = if cfg!(windows) { "cmd" } else { "sh" };
        let shell_arg = if cfg!(windows) { "/C" } else { "-c" };

        let output = cmd(shell, &[shell_arg, command])
            .dir(&workdir)
            .unchecked()
            .stdout_capture()
            .stderr_capture()
            .run()?;

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        let exit_code = output.status.code().unwrap_or(-1);

        on_output(stdout.clone());

        Ok(ShellResult {
            stdout: stdout.trim().to_string(),
            stderr: stderr.trim().to_string(),
            exit_code,
            duration_ms: 0,
            command: command.to_string(),
            success: exit_code == 0,
        })
    }

    #[allow(dead_code)]
    pub async fn set_working_dir(&self, dir: &Path) -> Result<()> {
        let canonical = std::fs::canonicalize(dir)?;
        if !canonical.is_dir() {
            anyhow::bail!("Not a directory: {}", canonical.display());
        }
        let mut wd = self.working_dir.lock().await;
        *wd = canonical;
        Ok(())
    }

    #[allow(dead_code)]
    pub async fn working_dir(&self) -> PathBuf {
        self.working_dir.lock().await.clone()
    }

    #[allow(dead_code)]
    pub async fn get_history(&self) -> Vec<ShellResult> {
        self.history.lock().await.clone()
    }

    #[allow(dead_code)]
    pub async fn get_last_result(&self) -> Option<ShellResult> {
        self.history.lock().await.last().cloned()
    }

    fn check_permission(&self, _cmd_name: &str, full_command: &str) -> Result<()> {
        for blocked in &self.blocked_commands {
            if full_command.contains(blocked) {
                anyhow::bail!("Command blocked for security: '{}' matches blocked pattern '{}'", full_command, blocked);
            }
        }
        Ok(())
    }

    #[allow(dead_code)]
    pub fn allow_command(&mut self, cmd: String) {
        self.allowed_commands.push(cmd);
    }

    #[allow(dead_code)]
    pub fn block_command(&mut self, cmd: String) {
        self.blocked_commands.push(cmd);
    }
}

fn shell_words_split(input: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_single_quote = false;
    let mut in_double_quote = false;
    let mut escape_next = false;

    for c in input.chars() {
        if escape_next {
            current.push(c);
            escape_next = false;
            continue;
        }

        match c {
            '\\' => {
                if in_single_quote {
                    current.push(c);
                } else {
                    escape_next = true;
                }
            }
            '\'' if !in_double_quote => {
                in_single_quote = !in_single_quote;
            }
            '"' if !in_single_quote => {
                in_double_quote = !in_double_quote;
            }
            ' ' | '\t' if !in_single_quote && !in_double_quote => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            _ => {
                current.push(c);
            }
        }
    }

    if !current.is_empty() {
        args.push(current);
    }

    args
}

pub fn format_shell_result(result: &ShellResult, max_lines: usize) -> String {
    let mut output = String::new();

    if !result.stdout.is_empty() {
        let lines: Vec<&str> = result.stdout.lines().collect();
        if lines.len() > max_lines {
            let shown: Vec<&str> = lines.iter().take(max_lines).copied().collect();
            output.push_str(&format!("stdout (showing {} of {} lines):\n{}\n... ({} more lines)",
                max_lines, lines.len(), shown.join("\n"), lines.len() - max_lines));
        } else {
            output.push_str(&format!("stdout:\n{}", result.stdout));
        }
    }

    if !result.stderr.is_empty() {
        if !output.is_empty() {
            output.push('\n');
        }
        let lines: Vec<&str> = result.stderr.lines().collect();
        if lines.len() > max_lines {
            let shown: Vec<&str> = lines.iter().take(max_lines).copied().collect();
            output.push_str(&format!("stderr (showing {} of {} lines):\n{}",
                max_lines, lines.len(), shown.join("\n")));
        } else {
            output.push_str(&format!("stderr:\n{}", result.stderr));
        }
    }

    if output.is_empty() {
        output.push_str("(no output)");
    }

    format!(
        "[exit: {} | {}ms]\n{}",
        result.exit_code,
        result.duration_ms,
        output
    )
}
