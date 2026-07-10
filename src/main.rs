mod agent;
mod cli;
mod commands;
mod config;
mod events;
mod file_ops;
mod fs_watcher;
mod git;
mod llm;
mod shell;
mod syntax;
mod tools;
mod tui;
mod utils;

use agent::Agent;
use cli::CliArgs;
use commands::Commands;
use config::{Config, ProviderConfig, CONFIG_PATH, PROVIDERS_PATH};
use events::{create_event_bus, SystemEvent, SystemState};
use file_ops::FileOps;
use fs_watcher::FsWatcher;
use llm::LLMManager;
use shell::ShellManager;
use tools::ToolRegistry;
use tui::DevinCli;
use utils::*;

use std::sync::Arc;
use tokio::sync::Mutex;

fn init_logging() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"))
        )
        .with_target(false)
        .compact()
        .init();
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Parse CLI arguments
    let cli_args = CliArgs::parse_args();

    // Handle special flags
    if cli_args.config_path {
        println!("Config: {}", CONFIG_PATH.display());
        println!("Providers: {}", PROVIDERS_PATH.display());
        println!("Data: {}", DATA_DIR.display());
        return Ok(());
    }

    if cli_args.show_version {
        println!("RustCLI v{}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    // Handle set-key
    if cli_args.set_key.is_some() {
        return cli_args.handle_set_key();
    }

    // Initialize logging
    if cli_args.verbose {
        std::env::set_var("RUST_LOG", "debug");
    }
    init_logging();

    // Load config
    let mut config = Config::load();
    cli_args.apply_config(&mut config)?;
    config.save()?;

    let config = Arc::new(Mutex::new(config));
    let provider_config = Arc::new(Mutex::new(ProviderConfig::load()));

    // Apply CLI provider/model overrides
    let current_provider;
    let current_model;
    {
        let mut pc = provider_config.lock().await;
        if let Some(provider) = &cli_args.provider {
            if pc.providers.contains_key(provider) {
                pc.active_provider = provider.clone();
            }
        }
        if let Some(api_key) = &cli_args.api_key {
            let active = pc.active_provider.clone();
            pc.set_api_key(&active, api_key).ok();
        }
        if let Some(model) = &cli_args.model {
            if let Some(provider) = pc.get_active_provider_mut() {
                provider.default_model = model.clone();
            }
        }
        current_provider = pc.active_provider.clone();
        current_model = pc.get_active_provider()
            .map(|p| p.default_model.clone())
            .unwrap_or_else(|| "gpt-4o".to_string());
        pc.save()?;
    }

    // Create core services
    let event_bus = create_event_bus();
    let tool_registry = Arc::new(ToolRegistry::new());
    let file_ops = Arc::new(FileOps::new());
    let shell = Arc::new(ShellManager::new());
    let llm_manager = Arc::new(Mutex::new(LLMManager::new(
        provider_config.clone(),
        current_provider.clone(),
        current_model.clone(),
    )));
    let commands = Arc::new(Commands::new());
    let fs_watcher = Arc::new(FsWatcher::new(event_bus.clone()));

    // Start file watcher if enabled
    let watcher_enabled = config.lock().await.general.enable_file_watcher;
    if watcher_enabled {
        let wd = std::env::current_dir().unwrap_or_default();
        fs_watcher.add_watch(&wd).await?;
        fs_watcher.start().await?;
    }

    // Handle non-interactive mode
    if !cli_args.should_run_interactive() || cli_args.non_interactive {
        let prompt = cli_args.prompt
            .or(cli_args.positional_prompt)
            .or(cli_args.execute)
            .unwrap_or_default();

        if !prompt.is_empty() {
            let mut agent = Agent::new(
                llm_manager.clone(),
                tool_registry.clone(),
                shell.clone(),
                file_ops.clone(),
                config.clone(),
                event_bus.clone(),
            ).await;
            let result = agent.run_non_interactive(&prompt).await?;
            println!("{}", result);
            return Ok(());
        }

        // Read from stdin if in pipe mode
        let mut input = String::new();
        use std::io::Read;
        let mut stdin = std::io::stdin();
        stdin.read_to_string(&mut input)?;
        if !input.trim().is_empty() {
            let mut agent = Agent::new(
                llm_manager.clone(),
                tool_registry.clone(),
                shell.clone(),
                file_ops.clone(),
                config.clone(),
                event_bus.clone(),
            ).await;
            let result = agent.run_non_interactive(input.trim()).await?;
            println!("{}", result);
            return Ok(());
        }
    }

    // Interactive CLI mode
    let mut app = DevinCli::new(
        event_bus.clone(),
        config.clone(),
        provider_config.clone(),
        tool_registry.clone(),
        llm_manager.clone(),
        commands.clone(),
        current_provider,
        current_model,
    ).await;

    // Emit startup event
    event_bus.emit(SystemEvent::Info("RustCLI started".to_string())).await;
    event_bus.emit(SystemEvent::StateChange(SystemState::Idle)).await;

    // Run the TUI
    let result = app.run().await;

    // Cleanup
    fs_watcher.stop().await?;

    // Print cost summary on exit
    let llm = llm_manager.lock().await;
    let cost = llm.format_cost_summary();
    drop(llm);
    eprintln!("{}", cost);

    result
}
