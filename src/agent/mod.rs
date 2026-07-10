use crate::config::Config;
use crate::events::EventBus;
use crate::file_ops::FileOps;
use crate::llm::{LLMManager, LLMMessage};
use crate::shell::ShellManager;
use crate::tools::ToolRegistry;
use crate::utils::*;
use anyhow::Result;
use std::sync::Arc;
use tokio::sync::Mutex;

#[allow(dead_code)]
pub struct Agent {
    llm: Arc<Mutex<LLMManager>>,
    tools: Arc<ToolRegistry>,
    shell: Arc<ShellManager>,
    file_ops: Arc<FileOps>,
    config: Arc<Mutex<Config>>,
    event_bus: Arc<EventBus>,
    auto_mode: bool,
    max_steps: u32,
    current_step: u32,
    messages: Vec<LLMMessage>,
}

impl Agent {
    pub async fn new(
        llm: Arc<Mutex<LLMManager>>,
        tools: Arc<ToolRegistry>,
        shell: Arc<ShellManager>,
        file_ops: Arc<FileOps>,
        config: Arc<Mutex<Config>>,
        event_bus: Arc<EventBus>,
    ) -> Self {
        let cfg = config.lock().await;
        let auto_mode = cfg.general.auto_mode;
        let max_steps = cfg.general.max_auto_steps;
        drop(cfg);

        Self {
            llm,
            tools,
            shell,
            file_ops,
            config,
            event_bus,
            auto_mode,
            max_steps,
            current_step: 0,
            messages: Vec::new(),
        }
    }

    #[allow(dead_code)]
    pub async fn run_prompt(&mut self, prompt: &str, callback: impl Fn(String)) -> Result<String> {
        self.messages.push(LLMMessage {
            role: "user".to_string(),
            content: prompt.to_string(),
        });

        let response = self.process_loop().await?;

        callback(response.clone());

        Ok(response)
    }

    pub async fn run_non_interactive(&mut self, prompt: &str) -> Result<String> {
        self.messages.push(LLMMessage {
            role: "user".to_string(),
            content: prompt.to_string(),
        });

        let response = self.process_loop().await?;
        Ok(response)
    }

    async fn process_loop(&mut self) -> Result<String> {
        let max_iterations = if self.auto_mode { self.max_steps } else { 1 };

        for step in 0..max_iterations {
            self.current_step = step + 1;
            self.event_bus.emit_info(format!("Step {}/{}: Thinking...", step + 1, max_iterations)).await;

            let response = self.llm.lock().await.complete(
                self.messages.clone(),
                self.tools.clone(),
            ).await?;

            // Process tool calls from response
            let (processed_response, has_tool_calls) = self.process_tool_calls(&response).await;

            // Add assistant response to history
            self.messages.push(LLMMessage {
                role: "assistant".to_string(),
                content: response.clone(),
            });

            if !has_tool_calls || !self.auto_mode {
                return Ok(response);
            }

            // Add tool results
            if let Some(results) = processed_response {
                self.messages.push(LLMMessage {
                    role: "user".to_string(),
                    content: results,
                });
            }
        }

        // Return last response
        self.messages.last()
            .map(|m| m.content.clone())
            .ok_or_else(|| anyhow::anyhow!("No response generated"))
    }

    async fn process_tool_calls(&self, response: &str) -> (Option<String>, bool) {
        let mut has_tool_calls = false;
        let mut results = Vec::new();

        for line in response.lines() {
            if let Some(tool_call) = line.strip_prefix("TOOL_CALL:") {
                has_tool_calls = true;
                let parts: Vec<&str> = tool_call.splitn(2, '|').collect();
                if parts.len() == 2 {
                    let tool_name = parts[0].trim();
                    let tool_args = parts[1];
                    self.event_bus.emit_info(format!("Tool: {} {}", tool_name, truncate(tool_args, 40))).await;
                    match self.tools.execute_tool(tool_name, tool_args).await {
                        Ok(result) => {
                            results.push(format!("TOOL_RESULT:{}|{}", tool_name, result));
                        }
                        Err(e) => {
                            results.push(format!("TOOL_RESULT:{}|ERROR:{}", tool_name, e));
                        }
                    }
                }
            }
        }

        if has_tool_calls {
            (Some(results.join("\n")), true)
        } else {
            (None, false)
        }
    }

    #[allow(dead_code)]
    pub async fn add_message(&mut self, role: &str, content: &str) {
        self.messages.push(LLMMessage {
            role: role.to_string(),
            content: content.to_string(),
        });
    }

    #[allow(dead_code)]
    pub fn set_auto_mode(&mut self, enabled: bool) {
        self.auto_mode = enabled;
    }

    #[allow(dead_code)]
    pub fn reset(&mut self) {
        self.messages.clear();
        self.current_step = 0;
    }

    #[allow(dead_code)]
    pub fn get_message_count(&self) -> usize {
        self.messages.len()
    }
}
