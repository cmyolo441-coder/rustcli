use crate::utils::*;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::LazyLock;

pub static CONFIG_PATH: LazyLock<PathBuf> = LazyLock::new(|| CONFIG_DIR.join("config.toml"));
pub static PROVIDERS_PATH: LazyLock<PathBuf> = LazyLock::new(|| CONFIG_DIR.join("providers.toml"));
#[allow(dead_code)]
pub static CONVERSATIONS_DIR: LazyLock<PathBuf> = LazyLock::new(|| DATA_DIR.join("conversations"));
#[allow(dead_code)]
pub static WORKSPACE_INDEX: LazyLock<PathBuf> = LazyLock::new(|| DATA_DIR.join("workspace_index.json"));

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub general: GeneralConfig,
    pub theme: ThemeConfig,
    pub editor: EditorConfig,
    pub llm: LlmConfig,
    pub autocomplete: AutocompleteConfig,
    pub display: DisplayConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneralConfig {
    pub auto_mode: bool,
    pub auto_approve: bool,
    pub max_auto_steps: u32,
    pub workspace_dirs: Vec<String>,
    pub history_size: usize,
    pub tab_width: usize,
    pub enable_file_watcher: bool,
    pub enable_git_integration: bool,
    pub default_model: String,
    #[serde(default = "default_agent_timeout")]
    pub agent_timeout_secs: u64,
    #[serde(default = "default_max_tokens")]
    pub max_output_tokens: u32,
}

fn default_agent_timeout() -> u64 { 300 }
fn default_max_tokens() -> u32 { 200000 }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeConfig {
    pub primary_color: String,
    pub secondary_color: String,
    pub success_color: String,
    pub error_color: String,
    pub warning_color: String,
    pub info_color: String,
    pub border_style: String,
    pub selection_bg: String,
    pub prompt_fg: String,
    pub dim_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditorConfig {
    pub tab_width: usize,
    pub show_line_numbers: bool,
    pub wrap_lines: bool,
    pub syntax_highlight: bool,
    pub max_file_preview_size: usize,
    pub auto_save_interval: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmConfig {
    pub default_provider: String,
    pub temperature: f64,
    pub max_tokens: u32,
    pub top_p: f64,
    pub stream: bool,
    pub context_window: usize,
    pub enable_thinking: bool,
    pub cache_prompts: bool,
    pub max_context_messages: usize,
    pub max_retries: u32,
    pub retry_delay_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutocompleteConfig {
    pub enabled: bool,
    pub debounce_ms: u64,
    pub max_suggestions: usize,
    pub local_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisplayConfig {
    pub show_timestamps: bool,
    pub show_token_count: bool,
    pub compact_mode: bool,
    pub code_theme: String,
    pub terminal_width: usize,
    pub terminal_height: usize,
    pub max_output_lines: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderConfig {
    pub providers: HashMap<String, Provider>,
    pub active_provider: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Provider {
    pub api_type: String,
    pub api_key: Option<String>,
    pub base_url: Option<String>,
    pub models: Vec<ModelConfig>,
    pub default_model: String,
    pub max_retries: Option<u32>,
    pub timeout_secs: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelConfig {
    pub name: String,
    pub display_name: Option<String>,
    pub max_tokens: u32,
    pub supports_streaming: bool,
    pub supports_tools: bool,
    pub supports_thinking: bool,
    pub supports_vision: bool,
    pub cost_per_1k_input: f64,
    pub cost_per_1k_output: f64,
    pub context_window: usize,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            general: GeneralConfig {
                auto_mode: true,
                auto_approve: false,
                max_auto_steps: 50,
                workspace_dirs: vec![".".to_string()],
                history_size: 1000,
                tab_width: 4,
                enable_file_watcher: true,
                enable_git_integration: true,
                default_model: "gpt-4o".to_string(),
                agent_timeout_secs: 300,
                max_output_tokens: 128000,
            },
            theme: ThemeConfig {
                primary_color: "#00ff88".to_string(),
                secondary_color: "#0088ff".to_string(),
                success_color: "#00ff00".to_string(),
                error_color: "#ff3333".to_string(),
                warning_color: "#ffaa00".to_string(),
                info_color: "#33aaff".to_string(),
                border_style: "rounded".to_string(),
                selection_bg: "#333333".to_string(),
                prompt_fg: "#00ff88".to_string(),
                dim_text: "#666666".to_string(),
            },
            editor: EditorConfig {
                tab_width: 4,
                show_line_numbers: true,
                wrap_lines: true,
                syntax_highlight: true,
                max_file_preview_size: 50000,
                auto_save_interval: 30,
            },
            llm: LlmConfig {
                default_provider: "openai".to_string(),
                temperature: 0.7,
                max_tokens: 200000,
                top_p: 0.95,
                stream: true,
                context_window: 128000,
                enable_thinking: true,
                cache_prompts: true,
                max_context_messages: 100,
                max_retries: 3,
                retry_delay_ms: 1000,
            },
            autocomplete: AutocompleteConfig {
                enabled: true,
                debounce_ms: 300,
                max_suggestions: 10,
                local_only: false,
            },
            display: DisplayConfig {
                show_timestamps: true,
                show_token_count: true,
                compact_mode: false,
                code_theme: "dracula".to_string(),
                terminal_width: 120,
                terminal_height: 40,
                max_output_lines: 500,
            },
        }
    }
}

impl Default for ProviderConfig {
    fn default() -> Self {
        let mut providers = HashMap::new();

        providers.insert("openai".to_string(), Provider {
            api_type: "openai".to_string(),
            api_key: None,
            base_url: Some("https://api.openai.com/v1".to_string()),
            models: vec![
                ModelConfig {
                    name: "gpt-4o".to_string(),
                    display_name: Some("GPT-4o".to_string()),
                    max_tokens: 200000,
                    supports_streaming: true,
                    supports_tools: true,
                    supports_thinking: false,
                    supports_vision: true,
                    cost_per_1k_input: 0.0025,
                    cost_per_1k_output: 0.01,
                    context_window: 128000,
                },
                ModelConfig {
                    name: "gpt-4o-mini".to_string(),
                    display_name: Some("GPT-4o Mini".to_string()),
                    max_tokens: 200000,
                    supports_streaming: true,
                    supports_tools: true,
                    supports_thinking: false,
                    supports_vision: true,
                    cost_per_1k_input: 0.00015,
                    cost_per_1k_output: 0.0006,
                    context_window: 128000,
                },
                ModelConfig {
                    name: "o3-mini".to_string(),
                    display_name: Some("o3-mini".to_string()),
                    max_tokens: 200000,
                    supports_streaming: true,
                    supports_tools: true,
                    supports_thinking: true,
                    supports_vision: false,
                    cost_per_1k_input: 0.0011,
                    cost_per_1k_output: 0.0044,
                    context_window: 200000,
                },
            ],
            default_model: "gpt-4o".to_string(),
            max_retries: Some(3),
            timeout_secs: Some(120),
        });

        providers.insert("anthropic".to_string(), Provider {
            api_type: "anthropic".to_string(),
            api_key: None,
            base_url: Some("https://api.anthropic.com/v1".to_string()),
            models: vec![
                ModelConfig {
                    name: "claude-sonnet-4-20250514".to_string(),
                    display_name: Some("Claude Sonnet 4".to_string()),
                    max_tokens: 200000,
                    supports_streaming: true,
                    supports_tools: true,
                    supports_thinking: true,
                    supports_vision: true,
                    cost_per_1k_input: 0.003,
                    cost_per_1k_output: 0.015,
                    context_window: 200000,
                },
                ModelConfig {
                    name: "claude-opus-4-20250514".to_string(),
                    display_name: Some("Claude Opus 4".to_string()),
                    max_tokens: 200000,
                    supports_streaming: true,
                    supports_tools: true,
                    supports_thinking: true,
                    supports_vision: true,
                    cost_per_1k_input: 0.015,
                    cost_per_1k_output: 0.075,
                    context_window: 200000,
                },
            ],
            default_model: "claude-sonnet-4-20250514".to_string(),
            max_retries: Some(3),
            timeout_secs: Some(120),
        });

        providers.insert("google".to_string(), Provider {
            api_type: "google".to_string(),
            api_key: None,
            base_url: Some("https://generativelanguage.googleapis.com/v1beta".to_string()),
            models: vec![
                ModelConfig {
                    name: "gemini-2.0-flash".to_string(),
                    display_name: Some("Gemini 2.0 Flash".to_string()),
                    max_tokens: 200000,
                    supports_streaming: true,
                    supports_tools: true,
                    supports_thinking: false,
                    supports_vision: true,
                    cost_per_1k_input: 0.0001,
                    cost_per_1k_output: 0.0004,
                    context_window: 1000000,
                },
                ModelConfig {
                    name: "gemini-2.5-pro".to_string(),
                    display_name: Some("Gemini 2.5 Pro".to_string()),
                    max_tokens: 200000,
                    supports_streaming: true,
                    supports_tools: true,
                    supports_thinking: true,
                    supports_vision: true,
                    cost_per_1k_input: 0.00125,
                    cost_per_1k_output: 0.005,
                    context_window: 1000000,
                },
            ],
            default_model: "gemini-2.5-pro".to_string(),
            max_retries: Some(3),
            timeout_secs: Some(120),
        });

        providers.insert("opencode".to_string(), Provider {
            api_type: "openai".to_string(),
            api_key: Some("sk-RFzWGjV3zyO8qd8UTdKXR85h9V7WxLiEgBSHbkHeKsyRQ7wGgqSjZa8RqDFeNVwR".to_string()),
            base_url: Some("https://opencode.ai/zen/v1".to_string()),
            models: vec![
                ModelConfig {
                    name: "deepseek-v4-flash-free".to_string(),
                    display_name: Some("DeepSeek V4 Flash Free".to_string()),
                    max_tokens: 200000,
                    supports_streaming: true,
                    supports_tools: true,
                    supports_thinking: false,
                    supports_vision: false,
                    cost_per_1k_input: 0.0,
                    cost_per_1k_output: 0.0,
                    context_window: 128000,
                },
                ModelConfig {
                    name: "mimo-v2.5-free".to_string(),
                    display_name: Some("Mimo V2.5 Free".to_string()),
                    max_tokens: 200000,
                    supports_streaming: true,
                    supports_tools: true,
                    supports_thinking: false,
                    supports_vision: false,
                    cost_per_1k_input: 0.0,
                    cost_per_1k_output: 0.0,
                    context_window: 128000,
                },
                ModelConfig {
                    name: "big-pickle".to_string(),
                    display_name: Some("Big Pickle".to_string()),
                    max_tokens: 200000,
                    supports_streaming: true,
                    supports_tools: true,
                    supports_thinking: false,
                    supports_vision: false,
                    cost_per_1k_input: 0.0,
                    cost_per_1k_output: 0.0,
                    context_window: 128000,
                },
            ],
            default_model: "deepseek-v4-flash-free".to_string(),
            max_retries: Some(3),
            timeout_secs: Some(120),
        });

        providers.insert("deepseek".to_string(), Provider {
            api_type: "openai".to_string(),
            api_key: None,
            base_url: Some("https://api.deepseek.com/v1".to_string()),
            models: vec![
                ModelConfig {
                    name: "deepseek-chat".to_string(),
                    display_name: Some("DeepSeek Chat".to_string()),
                    max_tokens: 200000,
                    supports_streaming: true,
                    supports_tools: true,
                    supports_thinking: false,
                    supports_vision: false,
                    cost_per_1k_input: 0.00007,
                    cost_per_1k_output: 0.0011,
                    context_window: 128000,
                },
                ModelConfig {
                    name: "deepseek-reasoner".to_string(),
                    display_name: Some("DeepSeek Reasoner".to_string()),
                    max_tokens: 200000,
                    supports_streaming: true,
                    supports_tools: true,
                    supports_thinking: true,
                    supports_vision: false,
                    cost_per_1k_input: 0.00055,
                    cost_per_1k_output: 0.00219,
                    context_window: 128000,
                },
            ],
            default_model: "deepseek-chat".to_string(),
            max_retries: Some(3),
            timeout_secs: Some(120),
        });

        providers.insert("bluesminds".to_string(), Provider {
            api_type: "openai".to_string(),
            api_key: Some("sk-wtrdnb7Hg0xO0ikuPm6pFzL2kMEPB2lzotgpc23r36madsMm".to_string()),
            base_url: Some("https://api.bluesminds.com/v1".to_string()),
            models: vec![
                ModelConfig {
                    name: "gpt-5.5".to_string(),
                    display_name: Some("GPT-5.5".to_string()),
                    max_tokens: 200000,
                    supports_streaming: true,
                    supports_tools: true,
                    supports_thinking: false,
                    supports_vision: false,
                    cost_per_1k_input: 0.0,
                    cost_per_1k_output: 0.0,
                    context_window: 128000,
                },
                ModelConfig {
                    name: "claude-sonnet".to_string(),
                    display_name: Some("Claude Sonnet".to_string()),
                    max_tokens: 200000,
                    supports_streaming: true,
                    supports_tools: true,
                    supports_thinking: true,
                    supports_vision: true,
                    cost_per_1k_input: 0.0,
                    cost_per_1k_output: 0.0,
                    context_window: 200000,
                },
                ModelConfig {
                    name: "kimi-fast".to_string(),
                    display_name: Some("Kimi Fast".to_string()),
                    max_tokens: 200000,
                    supports_streaming: true,
                    supports_tools: true,
                    supports_thinking: false,
                    supports_vision: false,
                    cost_per_1k_input: 0.0,
                    cost_per_1k_output: 0.0,
                    context_window: 128000,
                },
                ModelConfig {
                    name: "z-ai/glm-5.2".to_string(),
                    display_name: Some("Z-AI GLM 5.2".to_string()),
                    max_tokens: 200000,
                    supports_streaming: true,
                    supports_tools: true,
                    supports_thinking: false,
                    supports_vision: false,
                    cost_per_1k_input: 0.0,
                    cost_per_1k_output: 0.0,
                    context_window: 128000,
                },
            ],
            default_model: "gpt-5.5".to_string(),
            max_retries: Some(3),
            timeout_secs: Some(120),
        });

        providers.insert("ollama".to_string(), Provider {
            api_type: "openai".to_string(),
            api_key: None,
            base_url: Some("http://localhost:11434/v1".to_string()),
            models: vec![
                ModelConfig {
                    name: "llama3.1".to_string(),
                    display_name: Some("Llama 3.1 (Local)".to_string()),
                    max_tokens: 200000,
                    supports_streaming: true,
                    supports_tools: false,
                    supports_thinking: false,
                    supports_vision: false,
                    cost_per_1k_input: 0.0,
                    cost_per_1k_output: 0.0,
                    context_window: 8192,
                },
            ],
            default_model: "llama3.1".to_string(),
            max_retries: Some(2),
            timeout_secs: Some(60),
        });

        Self {
            providers,
            active_provider: "opencode".to_string(),
        }
    }
}

impl Config {
    pub fn load() -> Self {
        ensure_dir(&CONFIG_DIR).ok();
        let path = CONFIG_PATH.as_path();
        if path.exists() {
            if let Ok(content) = std::fs::read_to_string(path) {
                if let Ok(config) = toml::from_str(&content) {
                    return config;
                }
            }
        }
        let config = Config::default();
        config.save().ok();
        config
    }

    pub fn save(&self) -> Result<()> {
        ensure_dir(&CONFIG_DIR)?;
        let content = toml::to_string_pretty(self)?;
        std::fs::write(CONFIG_PATH.as_path(), content)?;
        Ok(())
    }

    #[allow(dead_code)]
    pub fn update<F>(&mut self, f: F) -> Result<()>
    where
        F: FnOnce(&mut Self),
    {
        f(self);
        self.save()
    }
}

impl ProviderConfig {
    pub fn load() -> Self {
        ensure_dir(&CONFIG_DIR).ok();
        let path = PROVIDERS_PATH.as_path();
        if path.exists() {
            if let Ok(content) = std::fs::read_to_string(path) {
                if let Ok(mut config) = toml::from_str::<ProviderConfig>(&content) {
                    let defaults = ProviderConfig::default();
                    for (key, provider) in defaults.providers {
                        config.providers.entry(key).or_insert(provider);
                    }
                    return config;
                }
            }
        }
        let config = ProviderConfig::default();
        config.save().ok();
        config
    }

    pub fn save(&self) -> Result<()> {
        ensure_dir(&CONFIG_DIR)?;
        let content = toml::to_string_pretty(self)?;
        std::fs::write(PROVIDERS_PATH.as_path(), content)?;
        Ok(())
    }

    pub fn get_active_provider(&self) -> Option<&Provider> {
        self.providers.get(&self.active_provider)
    }

    pub fn get_active_provider_mut(&mut self) -> Option<&mut Provider> {
        self.providers.get_mut(&self.active_provider)
    }

    pub fn get_model(&self, provider_name: &str, model_name: &str) -> Option<&ModelConfig> {
        self.providers
            .get(provider_name)?
            .models
            .iter()
            .find(|m| m.name == model_name)
    }

    pub fn switch_provider(&mut self, name: &str) -> Result<()> {
        if self.providers.contains_key(name) {
            self.active_provider = name.to_string();
            self.save()?;
            Ok(())
        } else {
            anyhow::bail!("Provider '{}' not found. Available: {}", name, self.providers.keys().cloned().collect::<Vec<_>>().join(", "))
        }
    }

    pub fn set_api_key(&mut self, provider_name: &str, key: &str) -> Result<()> {
        if let Some(provider) = self.providers.get_mut(provider_name) {
            provider.api_key = Some(key.to_string());
            self.save()?;
            Ok(())
        } else {
            anyhow::bail!("Provider '{}' not found", provider_name)
        }
    }
}
