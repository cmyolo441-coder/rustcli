use crate::config::{CONVERSATIONS_DIR, CONFIG_PATH, PROVIDERS_PATH};
use crate::file_ops::FileOps;
use crate::git::GitManager;
use crate::shell::ShellManager;
use crate::utils::*;
use anyhow::Result;
use std::sync::Arc;

#[allow(dead_code)]
pub struct Commands {
    shell: Arc<ShellManager>,
    file_ops: Arc<FileOps>,
    _git: Arc<GitManager>,
}

#[allow(dead_code)]
impl Commands {
    pub fn new() -> Self {
        Self {
            shell: Arc::new(ShellManager::new()),
            file_ops: Arc::new(FileOps::new()),
            _git: Arc::new(GitManager::new()),
        }
    }

    pub async fn execute(&self, cmd: &str, app: &mut crate::tui::DevinCli) -> Result<()> {
        let parts: Vec<&str> = cmd.trim_start_matches('/').splitn(2, ' ').collect();
        let command = parts[0].to_lowercase();
        let args = parts.get(1).unwrap_or(&"").trim();

        match command.as_str() {
            "help" | "h" => self.cmd_help(app).await,
            "model" | "m" => self.cmd_model(args, app).await,
            "provider" | "p" => self.cmd_provider(args, app).await,
            "key" => self.cmd_key(args, app).await,
            "auto" => self.cmd_auto(app).await,
            "clear" | "c" => self.cmd_clear(app).await,
            "save" => self.cmd_save(args, app).await,
            "load" => self.cmd_load(args, app).await,
            "ls" | "list" => self.cmd_ls(args, app).await,
            "read" | "r" | "cat" => self.cmd_read(args, app).await,
            "edit" | "e" => self.cmd_edit(args, app).await,
            "write" | "w" => self.cmd_write(args, app).await,
            "run" | "!" | "sh" => self.cmd_run(args, app).await,
            "search" | "find" | "grep" => self.cmd_search(args, app).await,
            "git" | "g" => self.cmd_git(args, app).await,
            "config" => self.cmd_config(app).await,
            "cost" | "usage" => self.cmd_cost(app).await,
            "history" => self.cmd_history(app).await,
            "exit" | "quit" | "q" => {
                app.add_system_message("Goodbye!", "info");
                std::process::exit(0);
            }
            "" => {
                // Just show prompt - ignore
            }
            _ => {
                app.add_error_message(&format!("Unknown command: /{}. Type /help for available commands.", command));
            }
        }

        Ok(())
    }

    async fn cmd_help(&self, app: &mut crate::tui::DevinCli) {
        app.mode = crate::tui::InputMode::Help;
    }

    async fn cmd_model(&self, args: &str, app: &mut crate::tui::DevinCli) {
        if args.is_empty() {
            app.show_model_selection().await;
        } else {
            app.switch_to_model(args).await;
        }
    }

    async fn cmd_provider(&self, args: &str, app: &mut crate::tui::DevinCli) {
        if args.is_empty() {
            app.show_provider_selection().await;
        } else {
            app.switch_to_provider(args).await;
        }
    }

    async fn cmd_key(&self, args: &str, app: &mut crate::tui::DevinCli) {
        let parts: Vec<&str> = args.splitn(2, ' ').collect();
        if parts.len() < 2 {
            app.add_error_message("Usage: /key <provider> <api_key>");
            return;
        }
        let provider = parts[0].to_string();
        let key = parts[1].to_string();
        let ok = {
            let mut pc = app.provider_config.lock().await;
            pc.set_api_key(&provider, &key).is_ok()
        };
        if !ok {
            app.add_error_message(&format!("Provider '{}' not found", provider));
            return;
        }
        app.add_success_message(&format!("API key set for provider '{}'", provider));
        let mut llm = app.llm_manager.lock().await;
        llm.set_provider(&provider);
    }

    async fn cmd_auto(&self, app: &mut crate::tui::DevinCli) {
        app.auto_mode = !app.auto_mode;
        app.auto_steps = 0;
        app.add_success_message(&format!("Auto mode: {}", if app.auto_mode { "ON" } else { "OFF" }));
    }

    async fn cmd_clear(&self, app: &mut crate::tui::DevinCli) {
        app.clear_messages();
        app.add_system_message("Screen cleared", "info");
    }

    async fn cmd_save(&self, args: &str, app: &mut crate::tui::DevinCli) {
        let name = if args.is_empty() {
            format!("conversation_{}", chrono::Local::now().format("%Y%m%d_%H%M%S"))
        } else {
            args.to_string()
        };

        ensure_dir(&CONVERSATIONS_DIR).ok();
        let path = CONVERSATIONS_DIR.join(format!("{}.json", sanitize_filename(&name)));

        let messages: Vec<serde_json::Value> = app.messages.iter().map(|m| {
            serde_json::json!({
                "role": m.role,
                "content": m.content,
                "timestamp": m.timestamp,
            })
        }).collect();

        let data = serde_json::json!({
            "name": name,
            "saved_at": chrono::Local::now().to_rfc3339(),
            "messages": messages,
        });

        match std::fs::write(&path, serde_json::to_string_pretty(&data).unwrap()) {
            Ok(_) => {
                app.add_success_message(&format!("Conversation saved: {}", name));
            }
            Err(e) => {
                app.add_error_message(&format!("Failed to save: {}", e));
            }
        }
    }

    async fn cmd_load(&self, args: &str, app: &mut crate::tui::DevinCli) {
        if args.is_empty() {
            // List saved conversations
            ensure_dir(&CONVERSATIONS_DIR).ok();
            let mut conversations = Vec::new();
            if let Ok(entries) = std::fs::read_dir(&*CONVERSATIONS_DIR) {
                for entry in entries.flatten() {
                    if entry.path().extension().map(|e| e == "json").unwrap_or(false) {
                        if let Ok(content) = std::fs::read_to_string(entry.path()) {
                            if let Ok(data) = serde_json::from_str::<serde_json::Value>(&content) {
                                let name = data["name"].as_str().unwrap_or("unknown");
                                let saved_at = data["saved_at"].as_str().unwrap_or("");
                                let msg_count = data["messages"].as_array().map(|a| a.len()).unwrap_or(0);
                                conversations.push(format!("{} ({} msgs, saved: {})", name, msg_count, saved_at));
                            }
                        }
                    }
                }
            }
            if conversations.is_empty() {
                app.add_system_message("No saved conversations found.", "info");
            } else {
                app.add_system_message(&format!("Saved conversations:\n{}", conversations.join("\n")), "info");
            }
            return;
        }

        let path = CONVERSATIONS_DIR.join(format!("{}.json", sanitize_filename(args)));
        match std::fs::read_to_string(&path) {
            Ok(content) => {
                match serde_json::from_str::<serde_json::Value>(&content) {
                    Ok(data) => {
                        if let Some(messages) = data["messages"].as_array() {
                            app.clear_messages();
                            for msg in messages {
                                let role = msg["role"].as_str().unwrap_or("user");
                                let text = msg["content"].as_str().unwrap_or("");
                                app.add_message(role, text);
                            }
                            app.add_success_message(&format!("Loaded conversation: {} ({} messages)", args, messages.len()));
                        }
                    }
                    Err(e) => {
                        app.add_error_message(&format!("Failed to parse conversation: {}", e));
                    }
                }
            }
            Err(_) => {
                app.add_error_message(&format!("Conversation '{}' not found", args));
            }
        }
    }

    async fn cmd_ls(&self, args: &str, app: &mut crate::tui::DevinCli) {
        let path = if args.is_empty() { "." } else { args };
        match self.file_ops.list_directory(path).await {
            Ok(files) => {
                let output = crate::file_ops::format_file_list(&files, true).await;
                app.add_system_message(&output, "info");
            }
            Err(e) => {
                app.add_error_message(&e.to_string());
            }
        }
    }

    async fn cmd_read(&self, args: &str, app: &mut crate::tui::DevinCli) {
        if args.is_empty() {
            app.add_error_message("Usage: /read <file>");
            return;
        }
        match self.file_ops.read_file(args).await {
            Ok(content) => {
                let lines: Vec<&str> = content.lines().collect();
                let max_preview = 200;
                let preview = if lines.len() > max_preview {
                    format!("{} lines (showing first {}):\n```\n{}\n...\n```\n(+{} more lines)",
                        lines.len(), max_preview,
                        lines[..max_preview].join("\n"),
                        lines.len() - max_preview)
                } else {
                    format!("{} lines:\n```\n{}\n```", lines.len(), content)
                };
                app.add_system_message(&preview, "info");
            }
            Err(e) => {
                app.add_error_message(&e.to_string());
            }
        }
    }

    async fn cmd_edit(&self, args: &str, app: &mut crate::tui::DevinCli) {
        let parts: Vec<&str> = args.splitn(3, '|').collect();
        if parts.len() < 3 {
            app.add_error_message("Usage: /edit <path>|<old_string>|<new_string>");
            return;
        }
        let path = parts[0].trim();
        let old = parts[1];
        let new_str = parts[2];
        match self.file_ops.edit_file(path, old, new_str).await {
            Ok(diff) => {
                app.add_system_message(&format!("Edited {}\n{}", path, diff), "success");
            }
            Err(e) => {
                app.add_error_message(&e.to_string());
            }
        }
    }

    async fn cmd_write(&self, args: &str, app: &mut crate::tui::DevinCli) {
        let parts: Vec<&str> = args.splitn(2, '|').collect();
        if parts.len() < 2 {
            app.add_error_message("Usage: /write <path>|<content>");
            return;
        }
        let path = parts[0].trim();
        let content = parts[1];
        match self.file_ops.write_file(path, content).await {
            Ok(_) => {
                app.add_success_message(&format!("Written {} bytes to {}", content.len(), path));
            }
            Err(e) => {
                app.add_error_message(&e.to_string());
            }
        }
    }

    async fn cmd_run(&self, args: &str, app: &mut crate::tui::DevinCli) {
        if args.is_empty() {
            app.add_error_message("Usage: /run <command>");
            return;
        }
        app.set_processing(true, &format!("Running: {}...", truncate(args, 40))).await;
        match self.shell.execute(args).await {
            Ok(result) => {
                let output = crate::shell::format_shell_result(&result, 100);
                app.add_system_message(&output, "tool");
                app.set_processing(false, "").await;
            }
            Err(e) => {
                app.add_error_message(&e.to_string());
                app.set_processing(false, "").await;
            }
        }
    }

    async fn cmd_search(&self, args: &str, app: &mut crate::tui::DevinCli) {
        if args.is_empty() {
            app.add_error_message("Usage: /search <query>");
            return;
        }
        app.set_processing(true, &format!("Searching for: {}...", args)).await;
        match self.file_ops.search_content(args, ".", 30).await {
            Ok(results) => {
                if results.is_empty() {
                    app.add_system_message(&format!("No results for '{}'", args), "info");
                } else {
                    let mut output = format!("Search results for '{}':\n", args);
                    for (path, lines) in &results {
                        let line_str: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
                        output.push_str(&format!("  {}:{}\n", path.display(), line_str.join(",")));
                    }
                    app.add_system_message(&output, "info");
                }
                app.set_processing(false, "").await;
            }
            Err(e) => {
                app.add_error_message(&e.to_string());
                app.set_processing(false, "").await;
            }
        }
    }

    async fn cmd_git(&self, args: &str, app: &mut crate::tui::DevinCli) {
        if args.is_empty() {
            app.add_error_message("Usage: /git <args>");
            return;
        }
        app.set_processing(true, &format!("Git: {}...", truncate(args, 40))).await;
        match self.shell.execute(&format!("git {}", args)).await {
            Ok(result) => {
                let output = if !result.stdout.is_empty() {
                    result.stdout
                } else if !result.stderr.is_empty() {
                    result.stderr
                } else {
                    "(no output)".to_string()
                };
                app.add_system_message(&format!("$ git {}\n{}", args, output), "tool");
                app.set_processing(false, "").await;
            }
            Err(e) => {
                app.add_error_message(&e.to_string());
                app.set_processing(false, "").await;
            }
        }
    }

    async fn cmd_config(&self, app: &mut crate::tui::DevinCli) {
        let config = app.config.lock().await;
        let pc = app.provider_config.lock().await;
        let output = format!(
            "Config:\n\
             Provider: {}\n\
             Model: {}\n\
             Auto Mode: {}\n\
             Auto Steps: {}/{}\n\
             Temperature: {}\n\
             Max Tokens: {}\n\
             Stream: {}\n\
             Workspace: {:?}\n\
             Config File: {}\n\
             Providers File: {}",
            pc.active_provider,
            app.current_model,
            app.auto_mode,
            app.auto_steps,
            app.max_auto_steps,
            config.llm.temperature,
            config.llm.max_tokens,
            config.llm.stream,
            config.general.workspace_dirs,
            CONFIG_PATH.display(),
            PROVIDERS_PATH.display(),
        );
        drop(config);
        drop(pc);
        app.add_system_message(&output, "info");
    }

    async fn cmd_cost(&self, app: &mut crate::tui::DevinCli) {
        let llm = app.llm_manager.lock().await;
        let summary = llm.format_cost_summary();
        drop(llm);
        app.add_system_message(&summary, "info");
    }

    async fn cmd_history(&self, app: &mut crate::tui::DevinCli) {
        app.show_history();
    }
}
