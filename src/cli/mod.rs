use crate::config::{Config, CONFIG_PATH, PROVIDERS_PATH};
use anyhow::Result;
use clap::Parser;

#[derive(Parser, Debug)]
#[command(name = "rustcli", about = "Ultra-advanced AI-powered coding agent CLI", version = "1.0.0")]
pub struct CliArgs {
    #[arg(short, long, help = "Provider to use (openai, anthropic, google, deepseek, ollama, bluesminds)")]
    pub provider: Option<String>,

    #[arg(short, long, help = "Model name to use")]
    pub model: Option<String>,

    #[arg(short = 'k', long, help = "API key for the provider")]
    pub api_key: Option<String>,

    #[arg(long, help = "Set API key for a provider (format: provider=key)")]
    pub set_key: Option<String>,

    #[arg(short = 't', long, help = "Temperature for generation (0.0-2.0)")]
    pub temperature: Option<f64>,

    #[arg(short = 'x', long = "max-tokens", help = "Maximum tokens to generate")]
    pub max_tokens: Option<u32>,

    #[arg(long, help = "Disable auto mode")]
    pub no_auto: bool,

    #[arg(long, help = "Disable streaming")]
    pub no_stream: bool,

    #[arg(short = 'P', long, help = "Initial prompt to process")]
    pub prompt: Option<String>,

    #[arg(long, help = "Reset config to defaults")]
    pub reset_config: bool,

    #[arg(long, help = "Print config path and exit")]
    pub config_path: bool,

    #[arg(long = "show-version", help = "Print version and exit")]
    pub show_version: bool,

    #[arg(short = 'd', long = "workdir", help = "Working directory")]
    pub workdir: Option<String>,

    #[arg(long, help = "Enable verbose logging")]
    pub verbose: bool,

    #[arg(short, long, help = "Execute a command non-interactively")]
    pub execute: Option<String>,

    #[arg(long, help = "Non-interactive mode (pipe input)")]
    pub non_interactive: bool,

    #[arg(help = "Prompt (positional)")]
    pub positional_prompt: Option<String>,
}

impl CliArgs {
    pub fn parse_args() -> Self {
        Self::parse()
    }

    pub fn apply_config(&self, config: &mut Config) -> Result<()> {
        if let Some(provider) = &self.provider {
            config.llm.default_provider = provider.clone();
            config.general.default_model = provider.clone();
        }

        if let Some(model) = &self.model {
            config.general.default_model = model.clone();
        }

        if let Some(temp) = self.temperature {
            config.llm.temperature = temp;
        }

        if let Some(tokens) = self.max_tokens {
            config.llm.max_tokens = tokens;
        }

        if self.no_auto {
            config.general.auto_mode = false;
        }

        if self.no_stream {
            config.llm.stream = false;
        }

        if let Some(dir) = &self.workdir {
            let path = std::fs::canonicalize(dir)?;
            std::env::set_current_dir(&path)?;
        }

        if self.verbose {
            std::env::set_var("RUST_LOG", "debug");
        }

        if self.reset_config {
            let path = CONFIG_PATH.as_path();
            if path.exists() {
                std::fs::remove_file(path)?;
            }
            let pc_path = PROVIDERS_PATH.as_path();
            if pc_path.exists() {
                std::fs::remove_file(pc_path)?;
            }
        }

        Ok(())
    }

    pub fn handle_set_key(&self) -> Result<()> {
        if let Some(set_key) = &self.set_key {
            let parts: Vec<&str> = set_key.splitn(2, '=').collect();
            if parts.len() == 2 {
                let provider = parts[0];
                let key = parts[1];
                let mut pc = crate::config::ProviderConfig::load();
                pc.set_api_key(provider, key)?;
                println!("API key set for provider '{}'", provider);
            } else {
                anyhow::bail!("Invalid format. Use: provider=key");
            }
        }
        Ok(())
    }

    pub fn should_run_interactive(&self) -> bool {
        !self.non_interactive && self.execute.is_none() && self.prompt.is_none() && self.positional_prompt.is_none()
    }
}
