use crate::file_ops::FileOps;
use crate::shell::ShellManager;
use crate::utils::*;
use anyhow::Result;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub parameters: Vec<ToolParameter>,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ToolParameter {
    pub name: String,
    pub param_type: ParamType,
    pub description: String,
    pub required: bool,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum ParamType {
    String,
    Integer,
    Float,
    Boolean,
    Array,
    Object,
}

#[async_trait::async_trait]
pub trait Tool: Send + Sync {
    fn name(&self) -> &str;
    #[allow(dead_code)]
    fn description(&self) -> &str;
    #[allow(dead_code)]
    fn definition(&self) -> ToolDefinition;
    async fn execute(&self, args: &str) -> Result<String>;
}

pub struct ReadTool {
    file_ops: Arc<FileOps>,
}

#[async_trait::async_trait]
impl Tool for ReadTool {
    fn name(&self) -> &str { "read" }
    fn description(&self) -> &str { "Read the contents of a file" }
    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: "read".to_string(),
            description: "Read file contents".to_string(),
            parameters: vec![ToolParameter {
                name: "path".to_string(),
                param_type: ParamType::String,
                description: "Path to the file".to_string(),
                required: true,
            }],
        }
    }
    async fn execute(&self, args: &str) -> Result<String> {
        let path = args.trim();
        if path.is_empty() {
            anyhow::bail!("Usage: read <path>");
        }
        let content = self.file_ops.read_file(path).await?;
        let line_count = content.lines().count();
        Ok(format!("File: {} ({} lines)\n```\n{}\n```", path, line_count, content))
    }
}

pub struct WriteTool {
    file_ops: Arc<FileOps>,
}

#[async_trait::async_trait]
impl Tool for WriteTool {
    fn name(&self) -> &str { "write" }
    fn description(&self) -> &str { "Write content to a file" }
    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: "write".to_string(),
            description: "Write to a file".to_string(),
            parameters: vec![
                ToolParameter { name: "path".to_string(), param_type: ParamType::String, description: "File path".to_string(), required: true },
                ToolParameter { name: "content".to_string(), param_type: ParamType::String, description: "Content to write".to_string(), required: true },
            ],
        }
    }
    async fn execute(&self, args: &str) -> Result<String> {
        let parts: Vec<&str> = args.splitn(2, '|').collect();
        if parts.len() < 2 {
            anyhow::bail!("Usage: write <path>|<content>");
        }
        let path = parts[0].trim();
        let content = parts[1];
        self.file_ops.write_file(path, content).await?;
        Ok(format!("Written {} bytes to {}", content.len(), path))
    }
}

pub struct EditTool {
    file_ops: Arc<FileOps>,
}

#[async_trait::async_trait]
impl Tool for EditTool {
    fn name(&self) -> &str { "edit" }
    fn description(&self) -> &str { "Edit a file by replacing text" }
    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: "edit".to_string(),
            description: "Edit a file".to_string(),
            parameters: vec![
                ToolParameter { name: "path".to_string(), param_type: ParamType::String, description: "File path".to_string(), required: true },
                ToolParameter { name: "old_string".to_string(), param_type: ParamType::String, description: "Text to replace".to_string(), required: true },
                ToolParameter { name: "new_string".to_string(), param_type: ParamType::String, description: "Replacement text".to_string(), required: true },
            ],
        }
    }
    async fn execute(&self, args: &str) -> Result<String> {
        let parts: Vec<&str> = args.splitn(3, '|').collect();
        if parts.len() < 3 {
            anyhow::bail!("Usage: edit <path>|<old_string>|<new_string>");
        }
        let path = parts[0].trim();
        let old = parts[1];
        let new_str = parts[2];
        let diff = self.file_ops.edit_file(path, old, new_str).await?;
        Ok(format!("Edited {}\n{}", path, diff))
    }
}

pub struct RunTool {
    shell: Arc<ShellManager>,
}

#[async_trait::async_trait]
impl Tool for RunTool {
    fn name(&self) -> &str { "run" }
    fn description(&self) -> &str { "Run a shell command" }
    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: "run".to_string(),
            description: "Execute shell command".to_string(),
            parameters: vec![ToolParameter {
                name: "command".to_string(), param_type: ParamType::String, description: "Command to run".to_string(), required: true,
            }],
        }
    }
    async fn execute(&self, args: &str) -> Result<String> {
        if args.trim().is_empty() {
            anyhow::bail!("Usage: run <command>");
        }
        let result = self.shell.execute(args).await?;
        let output = if !result.stdout.is_empty() {
            format!("{}\n", result.stdout)
        } else {
            String::new()
        };
        let err = if !result.stderr.is_empty() {
            format!("stderr:\n{}\n", result.stderr)
        } else {
            String::new()
        };
        Ok(format!("$ {}\n[exit: {} | {}ms]\n{}{}", args, result.exit_code, result.duration_ms, output, err))
    }
}

pub struct LsTool;

#[async_trait::async_trait]
impl Tool for LsTool {
    fn name(&self) -> &str { "ls" }
    fn description(&self) -> &str { "List directory contents" }
    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: "ls".to_string(),
            description: "List directory".to_string(),
            parameters: vec![ToolParameter {
                name: "path".to_string(), param_type: ParamType::String, description: "Directory path".to_string(), required: false,
            }],
        }
    }
    async fn execute(&self, args: &str) -> Result<String> {
        let path = if args.trim().is_empty() { "." } else { args.trim() };
        let file_ops = FileOps::new();
        let files = file_ops.list_directory(path).await?;
        let mut output = format!("Directory: {}\n", std::fs::canonicalize(path).unwrap_or_else(|_| PathBuf::from(path)).display());
        for f in &files {
            let icon = if f.is_dir { "📁" } else { "📄" };
            let name = f.path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
            let suffix = if f.is_dir { "/" } else { "" };
            output.push_str(&format!("{} {:>8} {}{}\n", icon, format_bytes(f.size), name, suffix));
        }
        Ok(output)
    }
}

pub struct SearchTool;

#[async_trait::async_trait]
impl Tool for SearchTool {
    fn name(&self) -> &str { "search" }
    fn description(&self) -> &str { "Search files in workspace by pattern" }
    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: "search".to_string(),
            description: "Search workspace".to_string(),
            parameters: vec![ToolParameter {
                name: "query".to_string(), param_type: ParamType::String, description: "Search query".to_string(), required: true,
            }],
        }
    }
    async fn execute(&self, args: &str) -> Result<String> {
        let query = args.trim();
        if query.is_empty() {
            anyhow::bail!("Usage: search <query>");
        }
        let file_ops = FileOps::new();
        let results = file_ops.search_content(query, ".", 20).await?;
        if results.is_empty() {
            return Ok(format!("No results found for '{}'", query));
        }
        let mut output = format!("Search results for '{}':\n", query);
        for (path, lines) in &results {
            let line_str: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
            output.push_str(&format!("  {}:{}:{}", path.display(), lines.first().unwrap_or(&0), line_str.join(",")));
            output.push('\n');
        }
        Ok(output)
    }
}

pub struct GrepTool;

#[async_trait::async_trait]
impl Tool for GrepTool {
    fn name(&self) -> &str { "grep" }
    fn description(&self) -> &str { "Search file contents by regex pattern" }
    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: "grep".to_string(),
            description: "Grep file contents".to_string(),
            parameters: vec![
                ToolParameter { name: "pattern".to_string(), param_type: ParamType::String, description: "Regex pattern".to_string(), required: true },
                ToolParameter { name: "include".to_string(), param_type: ParamType::String, description: "File pattern filter".to_string(), required: false },
            ],
        }
    }
    async fn execute(&self, args: &str) -> Result<String> {
        let parts: Vec<&str> = args.splitn(2, '|').collect();
        let pattern = parts[0].trim();
        if pattern.is_empty() {
            anyhow::bail!("Usage: grep <pattern> [|file_filter]");
        }
        let file_ops = FileOps::new();
        let results = file_ops.search_content(pattern, ".", 30).await?;
        if results.is_empty() {
            return Ok(format!("No matches for '{}'", pattern));
        }
        let mut output = String::new();
        for (i, (path, lines)) in results.iter().enumerate() {
            if i >= 20 {
                output.push_str(&format!("... and {} more files\n", results.len() - 20));
                break;
            }
            let first_line = lines.first().unwrap_or(&0);
            let path_str = path.display();
            output.push_str(&format!("{}:{}", path_str, first_line));
            if lines.len() > 1 {
                output.push_str(&format!(" (+{} more lines)", lines.len() - 1));
            }
            output.push('\n');
        }
        Ok(output)
    }
}

pub struct GitTool;

#[async_trait::async_trait]
impl Tool for GitTool {
    fn name(&self) -> &str { "git" }
    fn description(&self) -> &str { "Run git commands" }
    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: "git".to_string(),
            description: "Git operations".to_string(),
            parameters: vec![ToolParameter {
                name: "args".to_string(), param_type: ParamType::String, description: "Git arguments".to_string(), required: true,
            }],
        }
    }
    async fn execute(&self, args: &str) -> Result<String> {
        if args.trim().is_empty() {
            anyhow::bail!("Usage: git <args>");
        }
        let shell = ShellManager::new();
        let result = shell.execute(&format!("git {}", args.trim())).await?;
        let output = if !result.stdout.is_empty() { result.stdout } else { result.stderr };
        Ok(format!("$ git {}\n{}", args.trim(), output))
    }
}

pub struct WebFetchTool;

#[async_trait::async_trait]
impl Tool for WebFetchTool {
    fn name(&self) -> &str { "web_fetch" }
    fn description(&self) -> &str { "Fetch content from a URL" }
    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: "web_fetch".to_string(),
            description: "Fetch URL".to_string(),
            parameters: vec![ToolParameter {
                name: "url".to_string(), param_type: ParamType::String, description: "URL to fetch".to_string(), required: true,
            }],
        }
    }
    async fn execute(&self, args: &str) -> Result<String> {
        let url = args.trim();
        if url.is_empty() {
            anyhow::bail!("Usage: web_fetch <url>");
        }
        let client = reqwest::Client::new();
        let response = client.get(url).send().await?;
        let text = response.text().await?;
        let preview = if text.len() > 10000 {
            format!("{}...\n[Truncated: {} total chars]", &text[..10000], text.len())
        } else {
            text
        };
        Ok(format!("Content from {}:\n{}", url, preview))
    }
}

pub struct WebSearchTool;

#[async_trait::async_trait]
impl Tool for WebSearchTool {
    fn name(&self) -> &str { "web_search" }
    fn description(&self) -> &str { "Search the web" }
    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: "web_search".to_string(),
            description: "Web search".to_string(),
            parameters: vec![ToolParameter {
                name: "query".to_string(), param_type: ParamType::String, description: "Search query".to_string(), required: true,
            }],
        }
    }
    async fn execute(&self, args: &str) -> Result<String> {
        let query = args.trim();
        if query.is_empty() {
            anyhow::bail!("Usage: web_search <query>");
        }
        let url = format!("https://www.google.com/search?q={}", urlencoding(query));
        let client = reqwest::Client::builder()
            .user_agent("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36")
            .build()?;
        let response = client.get(&url).send().await?;
        let html = response.text().await?;
        let document = scraper::Html::parse_document(&html);
        let selector = scraper::Selector::parse("h3").unwrap();
        let mut results = Vec::new();
        for element in document.select(&selector) {
            if let Some(text) = element.text().next() {
                results.push(text.to_string());
                if results.len() >= 10 {
                    break;
                }
            }
        }
        if results.is_empty() {
            Ok(format!("No search results for '{}'", query))
        } else {
            Ok(format!("Search results for '{}':\n{}", query, results.iter().enumerate().map(|(i, r)| format!("  {}. {}", i+1, r)).collect::<Vec<_>>().join("\n")))
        }
    }
}

fn urlencoding(input: &str) -> String {
    input.chars().map(|c| match c {
        'A'..='Z' | 'a'..='z' | '0'..='9' | '-' | '_' | '.' | '~' => c.to_string(),
        ' ' => "+".to_string(),
        _ => format!("%{:02X}", c as u8),
    }).collect()
}

pub struct ToolRegistry {
    tools: HashMap<String, Box<dyn Tool>>,
}

impl ToolRegistry {
    pub fn new() -> Self {
        let mut registry = Self {
            tools: HashMap::new(),
        };
        registry.register_defaults();
        registry
    }

    fn register_defaults(&mut self) {
        let file_ops = Arc::new(FileOps::new());
        let shell = Arc::new(ShellManager::new());

        self.register(Box::new(ReadTool { file_ops: file_ops.clone() }));
        self.register(Box::new(WriteTool { file_ops: file_ops.clone() }));
        self.register(Box::new(EditTool { file_ops: file_ops.clone() }));
        self.register(Box::new(RunTool { shell: shell.clone() }));
        self.register(Box::new(LsTool));
        self.register(Box::new(SearchTool));
        self.register(Box::new(GrepTool));
        self.register(Box::new(GitTool));
        self.register(Box::new(WebFetchTool));
        self.register(Box::new(WebSearchTool));
    }

    pub fn register(&mut self, tool: Box<dyn Tool>) {
        let name = tool.name().to_string();
        self.tools.insert(name, tool);
    }

    pub fn get_tool(&self, name: &str) -> Option<&dyn Tool> {
        self.tools.get(name).map(|t| t.as_ref())
    }

    #[allow(dead_code)]
    pub fn list_tools(&self) -> Vec<ToolDefinition> {
        self.tools.values().map(|t| t.definition()).collect()
    }

    pub fn tool_names(&self) -> Vec<String> {
        self.tools.keys().cloned().collect()
    }

    #[allow(dead_code)]
    pub fn has_tool(&self, name: &str) -> bool {
        self.tools.contains_key(name)
    }

    pub async fn execute_tool(&self, name: &str, args: &str) -> Result<String> {
        match self.tools.get(name) {
            Some(tool) => tool.execute(args).await,
            None => anyhow::bail!("Tool '{}' not found. Available: {}", name, self.tool_names().join(", ")),
        }
    }
}
