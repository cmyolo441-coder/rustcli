use crate::config::{ModelConfig, ProviderConfig};
use crate::tools::ToolRegistry;
use anyhow::Result;
use reqwest::Client;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::Mutex;
use tokio::time::{sleep, Duration};

#[derive(Debug, Clone)]
pub struct LLMMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct LLMResponse {
    pub content: String,
    pub model: String,
    pub usage: TokenUsage,
    pub thinking: Option<String>,
    pub tool_calls: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct TokenUsage {
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub total_tokens: u32,
    pub cost: f64,
}

#[derive(Debug, Clone)]
pub struct LLMManager {
    client: Client,
    config: Arc<Mutex<ProviderConfig>>,
    current_provider: String,
    current_model: String,
    temperature: f64,
    max_tokens: u32,
    top_p: f64,
    stream: bool,
    total_usage: TokenUsage,
    session_start: Instant,
    system_prompt: String,
}

impl LLMManager {
    pub fn new(config: Arc<Mutex<ProviderConfig>>, provider_name: String, model_name: String) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(120))
            .pool_max_idle_per_host(10)
            .build()
            .unwrap_or_default();

        Self {
            client,
            config,
            current_provider: provider_name,
            current_model: model_name,
            temperature: 0.7,
            max_tokens: 4096,
            top_p: 0.95,
            stream: true,
            total_usage: TokenUsage::default(),
            session_start: Instant::now(),
            system_prompt: Self::default_system_prompt(),
        }
    }

    fn default_system_prompt() -> String {
        r#"You are RustCLI, an advanced AI-powered coding agent that operates in the terminal.

You have access to powerful tools. You can:
1. Read, create, edit, and delete files
2. Execute shell commands and scripts
3. Search codebases
4. Run git operations
5. Browse the web
6. Watch files for changes

RULES:
- Always think step by step
- Use tools when needed, don't just describe what to do
- For file edits, read the file first, then make targeted edits
- For shell commands, use the run tool
- When you need to run multiple commands, chain them with &&
- Always verify your work
- Format code blocks with proper language tags
- Be concise and direct in your responses

When calling tools, use exactly this format:
TOOL_CALL:tool_name|arguments

Available tools:
- read: Read file contents. Args: path
- write: Write content to a file. Args: path|content
- edit: Edit a file. Args: path|old_string|new_string
- run: Run a shell command. Args: command
- search: Search files in workspace. Args: query
- ls: List directory. Args: path
- git: Run git command. Args: args
- web_fetch: Fetch URL content. Args: url
- web_search: Search the web. Args: query
- grep: Search file contents. Args: pattern|path filter"#.to_string()
    }

    pub fn set_model(&mut self, model: &str) {
        self.current_model = model.to_string();
    }

    #[allow(dead_code)]
    pub fn set_provider(&mut self, provider: &str) {
        self.current_provider = provider.to_string();
    }

    #[allow(dead_code)]
    pub fn set_temperature(&mut self, temp: f64) {
        self.temperature = temp;
    }

    #[allow(dead_code)]
    pub async fn get_model_config(&self) -> Option<ModelConfig> {
        let pc = self.config.lock().await;
        pc.get_model(&self.current_provider, &self.current_model).cloned()
    }

    #[allow(dead_code)]
    pub fn get_total_usage(&self) -> &TokenUsage {
        &self.total_usage
    }

    #[allow(dead_code)]
    pub async fn chat(&self, messages: Vec<LLMMessage>) -> Result<LLMResponse> {
        self.complete_raw(messages).await
    }

    pub async fn complete(&self, messages: Vec<LLMMessage>, _tools: Arc<ToolRegistry>) -> Result<String> {
        let response = self.complete_raw(messages).await?;
        Ok(response.content)
    }

    pub async fn complete_stream<F>(&self, messages: Vec<LLMMessage>, _tools: Arc<ToolRegistry>, mut callback: F) -> Result<String>
    where
        F: FnMut(String) + Send,
    {
        let pc = self.config.lock().await;
        let provider = pc.get_active_provider()
            .ok_or_else(|| anyhow::anyhow!("No active provider"))?
            .clone();
        let model_config = pc.get_model(&self.current_provider, &self.current_model)
            .ok_or_else(|| anyhow::anyhow!("Model '{}' not found for provider '{}'", self.current_model, self.current_provider))?
            .clone();
        let api_key = provider.api_key.clone()
            .or_else(|| std::env::var(format!("{}_API_KEY", provider.api_type.to_uppercase())).ok())
            .or_else(|| std::env::var("OPENAI_API_KEY").ok())
            .unwrap_or_default();

        if api_key.is_empty() && provider.api_type != "ollama" {
            anyhow::bail!("No API key found for provider '{}'", self.current_provider);
        }

        let base_url = provider.base_url.clone().unwrap_or_else(|| {
            match provider.api_type.as_str() {
                "openai" => "https://api.openai.com/v1".to_string(),
                "anthropic" => "https://api.anthropic.com/v1".to_string(),
                "google" => "https://generativelanguage.googleapis.com/v1beta".to_string(),
                _ => "http://localhost:11434/v1".to_string(),
            }
        });

        drop(pc);

        // Use streaming for OpenAI-compatible APIs
        if provider.api_type == "openai" || provider.api_type == "opencode" {
            return self.call_openai_stream(&base_url, &api_key, &model_config, &messages, callback).await;
        }

        // Fallback to non-streaming
        let response = self.complete_raw(messages).await?;
        callback(response.content.clone());
        Ok(response.content)
    }

    async fn call_openai_stream<F>(
        &self,
        base_url: &str,
        api_key: &str,
        model: &ModelConfig,
        messages: &[LLMMessage],
        mut callback: F,
    ) -> Result<String>
    where
        F: FnMut(String) + Send,
    {
        use futures::StreamExt;
        use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION, CONTENT_TYPE};

        let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));

        let openai_messages: Vec<Value> = {
            let mut msgs = vec![
                json!({"role": "system", "content": self.system_prompt})
            ];
            for msg in messages {
                msgs.push(json!({
                    "role": msg.role,
                    "content": msg.content
                }));
            }
            msgs
        };

        let body = json!({
            "model": model.name,
            "messages": openai_messages,
            "temperature": self.temperature,
            "max_tokens": self.max_tokens.min(model.max_tokens),
            "top_p": self.top_p,
            "stream": true,
        });

        let mut headers = HeaderMap::new();
        headers.insert(AUTHORIZATION, HeaderValue::from_str(&format!("Bearer {}", api_key))?);
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));

        let response = self.client
            .post(&url)
            .headers(headers)
            .json(&body)
            .send()
            .await?;

        let status = response.status();
        if !status.is_success() {
            let text = response.text().await?;
            anyhow::bail!("API error ({}): {}", status, text);
        }

        let mut stream = response.bytes_stream();
        let mut full_response = String::new();
        let mut buffer = String::new();

        while let Some(chunk) = stream.next().await {
            let chunk = chunk?;
            buffer.push_str(&String::from_utf8_lossy(&chunk));

            // Process complete lines
            while let Some(line_end) = buffer.find('\n') {
                let line = buffer[..line_end].trim().to_string();
                buffer = buffer[line_end + 1..].to_string();

                if line.is_empty() || line == "data: [DONE]" {
                    continue;
                }

                if let Some(data) = line.strip_prefix("data: ") {
                    if let Ok(json) = serde_json::from_str::<Value>(data) {
                        if let Some(delta) = json["choices"][0]["delta"]["content"].as_str() {
                            full_response.push_str(delta);
                            callback(delta.to_string());
                        }
                    }
                }
            }
        }

        Ok(full_response)
    }

    async fn complete_raw(&self, messages: Vec<LLMMessage>) -> Result<LLMResponse> {
        let pc = self.config.lock().await;
        let provider = pc.get_active_provider()
            .ok_or_else(|| anyhow::anyhow!("No active provider"))?
            .clone();
        let model_config = pc.get_model(&self.current_provider, &self.current_model)
            .ok_or_else(|| anyhow::anyhow!("Model '{}' not found for provider '{}'", self.current_model, self.current_provider))?
            .clone();
        let api_key = provider.api_key.clone()
            .or_else(|| std::env::var(format!("{}_API_KEY", provider.api_type.to_uppercase())).ok())
            .or_else(|| std::env::var("OPENAI_API_KEY").ok())
            .unwrap_or_default();

        if api_key.is_empty() && provider.api_type != "ollama" {
            anyhow::bail!("No API key found for provider '{}'. Use /key {} <key> to set", self.current_provider, self.current_provider);
        }

        let base_url = provider.base_url.clone().unwrap_or_else(|| {
            match provider.api_type.as_str() {
                "openai" => "https://api.openai.com/v1".to_string(),
                "anthropic" => "https://api.anthropic.com/v1".to_string(),
                "google" => "https://generativelanguage.googleapis.com/v1beta".to_string(),
                _ => "http://localhost:11434/v1".to_string(),
            }
        });

        drop(pc);

        match provider.api_type.as_str() {
            "openai" => self.call_openai(&base_url, &api_key, &model_config, &messages).await,
            "anthropic" => self.call_anthropic(&base_url, &api_key, &model_config, &messages).await,
            "google" => self.call_google(&base_url, &api_key, &model_config, &messages).await,
            _ => self.call_openai(&base_url, &api_key, &model_config, &messages).await,
        }
    }

    async fn call_openai(
        &self,
        base_url: &str,
        api_key: &str,
        model: &ModelConfig,
        messages: &[LLMMessage],
    ) -> Result<LLMResponse> {
        let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));

        let openai_messages: Vec<Value> = {
            let mut msgs = vec![
                json!({"role": "system", "content": self.system_prompt})
            ];
            for msg in messages {
                msgs.push(json!({
                    "role": msg.role,
                    "content": msg.content
                }));
            }
            msgs
        };

        let mut body = json!({
            "model": model.name,
            "messages": openai_messages,
            "temperature": self.temperature,
            "max_tokens": self.max_tokens.min(model.max_tokens),
            "top_p": self.top_p,
            "stream": self.stream,
        });

        if model.supports_tools {
            body["tools"] = self.get_openai_tools();
        }

        let mut retries = 0;
        let max_retries = 3;

        loop {
            let request = self.client
                .post(&url)
                .header("Authorization", format!("Bearer {}", api_key))
                .header("Content-Type", "application/json")
                .json(&body);

            let response = match request.send().await {
                Ok(r) => r,
                Err(e) => {
                    if retries < max_retries {
                        retries += 1;
                        sleep(Duration::from_secs(1)).await;
                        continue;
                    }
                    anyhow::bail!("OpenAI API error: {}", e);
                }
            };

            let status = response.status();
            let text = response.text().await?;

            if !status.is_success() {
                if retries < max_retries {
                    retries += 1;
                    sleep(Duration::from_secs(1)).await;
                    continue;
                }
                anyhow::bail!("OpenAI API error ({}): {}", status, text);
            }

            let result: Value = serde_json::from_str(&text)?;

            let choice = result["choices"][0]
                .get("message")
                .ok_or_else(|| anyhow::anyhow!("No choices in response"))?;

            let content = choice["content"].as_str().unwrap_or("").to_string();
            let model_name = result["model"].as_str().unwrap_or(&model.name).to_string();

            let usage = result.get("usage").map(|u| {
                let prompt = u["prompt_tokens"].as_u64().unwrap_or(0) as u32;
                let completion = u["completion_tokens"].as_u64().unwrap_or(0) as u32;
                let total = u["total_tokens"].as_u64().unwrap_or(0) as u32;
                let cost = (prompt as f64 * model.cost_per_1k_input / 1000.0) +
                    (completion as f64 * model.cost_per_1k_output / 1000.0);
                TokenUsage {
                    prompt_tokens: prompt,
                    completion_tokens: completion,
                    total_tokens: total,
                    cost,
                }
            }).unwrap_or_default();

            let tool_calls = choice.get("tool_calls")
                .and_then(|tc| tc.as_array())
                .map(|calls| {
                    calls.iter().map(|c| {
                        let name = c["function"]["name"].as_str().unwrap_or("");
                        let args = c["function"]["arguments"].as_str().unwrap_or("{}");
                        format!("{}|{}", name, args)
                    }).collect()
                }).unwrap_or_default();

            let thinking = choice.get("reasoning")
                .and_then(|r| r.as_str())
                .map(|s| s.to_string());

            return Ok(LLMResponse {
                content,
                model: model_name,
                usage,
                thinking,
                tool_calls,
            });
        }
    }

    async fn call_anthropic(
        &self,
        base_url: &str,
        api_key: &str,
        model: &ModelConfig,
        messages: &[LLMMessage],
    ) -> Result<LLMResponse> {
        let url = format!("{}/messages", base_url.trim_end_matches('/'));

        let anthropic_messages: Vec<Value> = messages.iter().map(|msg| {
            json!({
                "role": if msg.role == "system" { "user" } else { &msg.role },
                "content": msg.content
            })
        }).collect();

        let body = json!({
            "model": model.name,
            "max_tokens": self.max_tokens.min(model.max_tokens),
            "system": self.system_prompt,
            "messages": anthropic_messages,
            "temperature": self.temperature,
            "top_p": self.top_p,
            "stream": self.stream,
        });

        let mut retries = 0;
        let max_retries = 3;

        loop {
            let request = self.client
                .post(&url)
                .header("x-api-key", api_key)
                .header("anthropic-version", "2023-06-01")
                .header("Content-Type", "application/json")
                .json(&body);

            let response = match request.send().await {
                Ok(r) => r,
                Err(e) => {
                    if retries < max_retries {
                        retries += 1;
                        sleep(Duration::from_secs(1)).await;
                        continue;
                    }
                    anyhow::bail!("Anthropic API error: {}", e);
                }
            };

            let status = response.status();
            let text = response.text().await?;

            if !status.is_success() {
                if retries < max_retries {
                    retries += 1;
                    sleep(Duration::from_secs(1)).await;
                    continue;
                }
                anyhow::bail!("Anthropic API error ({}): {}", status, text);
            }

            let result: Value = serde_json::from_str(&text)?;

            let content = result["content"]
                .as_array()
                .and_then(|c| c.first())
                .and_then(|c| c["text"].as_str())
                .unwrap_or("")
                .to_string();

            let model_name = result["model"].as_str().unwrap_or(&model.name).to_string();

            let usage = result.get("usage").map(|u| {
                let input = u["input_tokens"].as_u64().unwrap_or(0) as u32;
                let output = u["output_tokens"].as_u64().unwrap_or(0) as u32;
                let cost = (input as f64 * model.cost_per_1k_input / 1000.0) +
                    (output as f64 * model.cost_per_1k_output / 1000.0);
                TokenUsage {
                    prompt_tokens: input,
                    completion_tokens: output,
                    total_tokens: input + output,
                    cost,
                }
            }).unwrap_or_default();

            return Ok(LLMResponse {
                content,
                model: model_name,
                usage,
                thinking: None,
                tool_calls: vec![],
            });
        }
    }

    async fn call_google(
        &self,
        base_url: &str,
        api_key: &str,
        model: &ModelConfig,
        messages: &[LLMMessage],
    ) -> Result<LLMResponse> {
        let url = format!(
            "{}/models/{}:generateContent?key={}",
            base_url.trim_end_matches('/'),
            model.name,
            api_key
        );

        let mut contents = Vec::new();
        for msg in messages {
            let role = match msg.role.as_str() {
                "assistant" => "model",
                _ => "user",
            };
            contents.push(json!({
                "role": role,
                "parts": [{"text": msg.content}]
            }));
        }

        let body = json!({
            "contents": contents,
            "systemInstruction": {
                "parts": [{"text": self.system_prompt}]
            },
            "generationConfig": {
                "temperature": self.temperature,
                "maxOutputTokens": self.max_tokens.min(model.max_tokens),
                "topP": self.top_p,
            }
        });

        let response = self.client
            .post(&url)
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await?;

        let status = response.status();
        let text = response.text().await?;

        if !status.is_success() {
            anyhow::bail!("Google API error ({}): {}", status, text);
        }

        let result: Value = serde_json::from_str(&text)?;

        let content = result["candidates"][0]["content"]["parts"][0]["text"]
            .as_str()
            .unwrap_or("")
            .to_string();

        let model_name = model.name.clone();

        let usage = result.get("usageMetadata").map(|u| {
            let prompt = u["promptTokenCount"].as_u64().unwrap_or(0) as u32;
            let completion = u["candidatesTokenCount"].as_u64().unwrap_or(0) as u32;
            let cost = (prompt as f64 * model.cost_per_1k_input / 1000.0) +
                (completion as f64 * model.cost_per_1k_output / 1000.0);
            TokenUsage {
                prompt_tokens: prompt,
                completion_tokens: completion,
                total_tokens: prompt + completion,
                cost,
            }
        }).unwrap_or_default();

        Ok(LLMResponse {
            content,
            model: model_name,
            usage,
            thinking: None,
            tool_calls: vec![],
        })
    }

    fn get_openai_tools(&self) -> Value {
        json!([
            {
                "type": "function",
                "function": {
                    "name": "read",
                    "description": "Read the contents of a file",
                    "parameters": {
                        "type": "object",
                        "properties": {
                            "path": {"type": "string", "description": "Path to the file"}
                        },
                        "required": ["path"]
                    }
                }
            },
            {
                "type": "function",
                "function": {
                    "name": "write",
                    "description": "Write content to a file",
                    "parameters": {
                        "type": "object",
                        "properties": {
                            "path": {"type": "string", "description": "Path to the file"},
                            "content": {"type": "string", "description": "Content to write"}
                        },
                        "required": ["path", "content"]
                    }
                }
            },
            {
                "type": "function",
                "function": {
                    "name": "edit",
                    "description": "Edit a file by replacing text",
                    "parameters": {
                        "type": "object",
                        "properties": {
                            "path": {"type": "string", "description": "Path to the file"},
                            "old_string": {"type": "string", "description": "Text to replace"},
                            "new_string": {"type": "string", "description": "Replacement text"}
                        },
                        "required": ["path", "old_string", "new_string"]
                    }
                }
            },
            {
                "type": "function",
                "function": {
                    "name": "run",
                    "description": "Run a shell command",
                    "parameters": {
                        "type": "object",
                        "properties": {
                            "command": {"type": "string", "description": "Shell command to execute"}
                        },
                        "required": ["command"]
                    }
                }
            },
            {
                "type": "function",
                "function": {
                    "name": "search",
                    "description": "Search for files in the workspace",
                    "parameters": {
                        "type": "object",
                        "properties": {
                            "query": {"type": "string", "description": "Search query"}
                        },
                        "required": ["query"]
                    }
                }
            },
            {
                "type": "function",
                "function": {
                    "name": "grep",
                    "description": "Search content of files",
                    "parameters": {
                        "type": "object",
                        "properties": {
                            "pattern": {"type": "string", "description": "Regex pattern"},
                            "include": {"type": "string", "description": "File pattern to filter"}
                        },
                        "required": ["pattern"]
                    }
                }
            },
            {
                "type": "function",
                "function": {
                    "name": "ls",
                    "description": "List directory contents",
                    "parameters": {
                        "type": "object",
                        "properties": {
                            "path": {"type": "string", "description": "Directory path"}
                        },
                        "required": ["path"]
                    }
                }
            },
            {
                "type": "function",
                "function": {
                    "name": "web_fetch",
                    "description": "Fetch content from a URL",
                    "parameters": {
                        "type": "object",
                        "properties": {
                            "url": {"type": "string", "description": "URL to fetch"}
                        },
                        "required": ["url"]
                    }
                }
            },
            {
                "type": "function",
                "function": {
                    "name": "web_search",
                    "description": "Search the web",
                    "parameters": {
                        "type": "object",
                        "properties": {
                            "query": {"type": "string", "description": "Search query"}
                        },
                        "required": ["query"]
                    }
                }
            },
            {
                "type": "function",
                "function": {
                    "name": "git",
                    "description": "Run a git command",
                    "parameters": {
                        "type": "object",
                        "properties": {
                            "args": {"type": "string", "description": "Git arguments"}
                        },
                        "required": ["args"]
                    }
                }
            }
        ])
    }

    pub fn format_cost_summary(&self) -> String {
        let u = &self.total_usage;
        let duration = self.session_start.elapsed();
        let mins = duration.as_secs() / 60;
        format!(
            "Session: {}m | Tokens: {} in / {} out / {} total | Cost: ${:.4}",
            mins, u.prompt_tokens, u.completion_tokens, u.total_tokens, u.cost
        )
    }

    #[allow(dead_code)]
    pub fn reset_usage(&mut self) {
        self.total_usage = TokenUsage::default();
        self.session_start = Instant::now();
    }
}
