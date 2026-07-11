use crate::commands::Commands;
use crate::config::{Config, ProviderConfig};
use crate::events::{EventBus, SystemState};
use crate::llm::LLMManager;
use crate::tools::ToolRegistry;
use crate::utils::HOME_DIR;
use anyhow::Result;
use chrono::Local;
use crossterm::cursor::{DisableBlinking, EnableBlinking};
use crossterm::event::{
    DisableBracketedPaste, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind, KeyModifiers,
};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph};
use ratatui::Frame;
use ratatui::Terminal;
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

const HISTORY_FILE: &str = "history.txt";

#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub enum InputMode {
    Normal,
    Insert,
    Command,
    Help,
    History,
    SelectModel,
    SelectProvider,
    CommandPalette,
    Recording,
}

#[derive(Debug, Clone)]
pub struct PromptInput {
    pub text: String,
    pub cursor_pos: usize,
}

impl PromptInput {
    fn new() -> Self {
        Self {
            text: String::new(),
            cursor_pos: 0,
        }
    }

    fn insert_char(&mut self, c: char) {
        self.text.insert(self.cursor_pos, c);
        self.cursor_pos += 1;
    }

    fn delete_char(&mut self) {
        if self.cursor_pos > 0 {
            self.cursor_pos -= 1;
            self.text.remove(self.cursor_pos);
        }
    }

    fn move_cursor_left(&mut self) {
        if self.cursor_pos > 0 {
            self.cursor_pos -= 1;
        }
    }

    fn move_cursor_right(&mut self) {
        if self.cursor_pos < self.text.len() {
            self.cursor_pos += 1;
        }
    }

    fn move_home(&mut self) {
        self.cursor_pos = 0;
    }

    fn move_end(&mut self) {
        self.cursor_pos = self.text.len();
    }

    fn clear(&mut self) {
        self.text.clear();
        self.cursor_pos = 0;
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct Message {
    pub role: MessageRole,
    pub content: String,
    pub timestamp: i64,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum MessageRole {
    User,
    Assistant,
    System,
    Error,
    Tool,
}

impl MessageRole {
    fn label(&self) -> &str {
        match self {
            MessageRole::User => "you",
            MessageRole::Assistant => "devin",
            MessageRole::System => "system",
            MessageRole::Error => "error",
            MessageRole::Tool => "tool",
        }
    }

    fn color(&self) -> Color {
        match self {
            MessageRole::User => Color::Cyan,
            MessageRole::Assistant => Color::Green,
            MessageRole::System => Color::DarkGray,
            MessageRole::Error => Color::Red,
            MessageRole::Tool => Color::Yellow,
        }
    }
}

#[allow(dead_code)]
pub struct DevinCli {
    pub event_bus: Arc<EventBus>,
    pub config: Arc<Mutex<Config>>,
    pub provider_config: Arc<Mutex<ProviderConfig>>,
    pub tool_registry: Arc<ToolRegistry>,
    pub llm_manager: Arc<Mutex<LLMManager>>,
    pub commands: Arc<Commands>,

    pub input: PromptInput,
    pub input_history: VecDeque<String>,
    pub history_index: Option<usize>,
    pub mode: InputMode,
    pub messages: VecDeque<Message>,
    pub state: SystemState,

    // Status
    pub status_message: String,
    pub status_time: Instant,

    // Auto mode
    pub auto_mode: bool,
    pub auto_steps: u32,
    pub max_auto_steps: u32,

    // Processing
    pub processing: bool,

    // Current model/provider
    pub current_model: String,
    pub current_provider: String,

    // Terminal
    pub terminal_size: (u16, u16),
    pub scroll_offset: usize,

    // Selection state
    pub selection_items: Vec<String>,
    pub selection_index: usize,
    pub selection_title: String,

    // Slash commands
    pub slash_commands: Vec<(String, String)>,
    pub show_commands: bool,

    // Streaming state
    pub stream_rx: Option<tokio::sync::mpsc::UnboundedReceiver<String>>,
    pub stream_handle: Option<tokio::task::JoinHandle<anyhow::Result<String>>>,
    pub stream_msg_idx: Option<usize>,
    pub stream_buffer: String,

    // Session recording
    pub recording: bool,
    pub recorded_commands: Vec<String>,

    // Activity tracking
    pub activity_log: Vec<(String, Instant)>,
    pub show_dashboard: bool,
    pub zen_mode: bool,
    pub command_timeline: Vec<(String, String, Instant)>, // (command, result, time)
    pub show_timeline: bool,
    pub thinking_tree: Vec<String>,
    pub confidence_scores: Vec<f32>,
    pub session_start: Instant,
}

impl DevinCli {
    #[allow(clippy::too_many_arguments)]
    pub async fn new(
        event_bus: Arc<EventBus>,
        config: Arc<Mutex<Config>>,
        provider_config: Arc<Mutex<ProviderConfig>>,
        tool_registry: Arc<ToolRegistry>,
        llm_manager: Arc<Mutex<LLMManager>>,
        commands: Arc<Commands>,
        current_provider: String,
        current_model: String,
    ) -> Self {
        let slash_commands = vec![
            ("/help".to_string(), "Show this help message".to_string()),
            ("/clear".to_string(), "Clear conversation history".to_string()),
            ("/model".to_string(), "Switch AI model".to_string()),
            ("/provider".to_string(), "Switch provider".to_string()),
            ("/auto".to_string(), "Toggle auto mode".to_string()),
            ("/cost".to_string(), "Show token usage and cost".to_string()),
            ("/record".to_string(), "Toggle command recording".to_string()),
            ("/save".to_string(), "Save recorded commands".to_string()),
            ("/dashboard".to_string(), "Toggle live dashboard".to_string()),
            ("/zen".to_string(), "Toggle zen mode".to_string()),
            ("/timeline".to_string(), "Show command timeline".to_string()),
            ("/tree".to_string(), "Show AI thinking tree".to_string()),
            ("/doc".to_string(), "Save command documentation".to_string()),
            ("/stats".to_string(), "Show session statistics".to_string()),
            ("/exit".to_string(), "Exit the application".to_string()),
        ];

        Self {
            event_bus,
            config,
            provider_config,
            tool_registry,
            llm_manager,
            commands,
            input: PromptInput::new(),
            input_history: load_history(),
            history_index: None,
            mode: InputMode::Insert,
            messages: VecDeque::new(),
            state: SystemState::Idle,
            status_message: String::new(),
            status_time: Instant::now(),
            auto_mode: true,
            auto_steps: 0,
            max_auto_steps: 50,
            processing: false,
            current_model,
            current_provider,
            terminal_size: (120, 40),
            scroll_offset: 0,
            selection_items: Vec::new(),
            selection_index: 0,
            selection_title: String::new(),
            slash_commands,
            show_commands: false,
            stream_rx: None,
            stream_handle: None,
            stream_msg_idx: None,
            stream_buffer: String::new(),
            recording: false,
            recorded_commands: Vec::new(),
            activity_log: Vec::new(),
            show_dashboard: false,
            zen_mode: false,
            command_timeline: Vec::new(),
            show_timeline: false,
            thinking_tree: Vec::new(),
            confidence_scores: Vec::new(),
            session_start: Instant::now(),
        }
    }

    pub async fn run(&mut self) -> Result<()> {
        enable_raw_mode()?;
        let mut stdout = std::io::stdout();
        execute!(stdout, EnterAlternateScreen, EnableMouseCapture, EnableBlinking)?;
        let backend = ratatui::backend::CrosstermBackend::new(stdout);
        let mut terminal = Terminal::new(backend)?;
        terminal.clear()?;

        // Show welcome banner
        self.show_welcome();

        let mut last_tick = Instant::now();
        let tick_rate = Duration::from_millis(50);

        loop {
            let size = terminal.size()?;
            self.terminal_size = (size.width, size.height);

            terminal.draw(|f| self.ui(f))?;

            // Poll streaming updates on every frame
            self.poll_stream().await;

            let timeout = tick_rate
                .checked_sub(last_tick.elapsed())
                .unwrap_or(Duration::ZERO);

            if self.stream_rx.is_some() {
                // During streaming, don't block on events — poll briefly
                if crossterm::event::poll(Duration::from_millis(10))? {
                    let event = crossterm::event::read()?;
                    if let Event::Key(key) = event {
                        if key.kind == KeyEventKind::Press && !self.handle_key_event(key).await? {
                            break;
                        }
                    }
                }
            } else if crossterm::event::poll(timeout)? {
                let event = crossterm::event::read()?;
                if let Event::Key(key) = event {
                    if key.kind == KeyEventKind::Press && !self.handle_key_event(key).await? {
                        break;
                    }
                } else if let Event::Mouse(mouse) = event {
                    self.handle_mouse_event(mouse).await;
                } else if let Event::Resize(w, h) = event {
                    self.terminal_size = (w, h);
                }
            }

            if last_tick.elapsed() >= tick_rate {
                last_tick = Instant::now();
            }
        }

        disable_raw_mode()?;
        execute!(
            terminal.backend_mut(),
            LeaveAlternateScreen,
            DisableMouseCapture,
            DisableBracketedPaste,
            DisableBlinking,
        )?;
        terminal.show_cursor()?;

        Ok(())
    }

    fn show_welcome(&mut self) {
        let banner = r#"
  ⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀
  ⠀⠀⠀⠀⠀⠀⣀⣤⣴⣶⣶⣶⣶⣤⣀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀
  ⠀⠀⠀⠀⣠⣴⣿⣿⣿⣿⣿⣿⣿⣿⣿⣷⣄⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀
  ⠀⠀⠀⣴⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣷⡀⠀⠀⠀⠀⠀⠀⠀⠀
  ⠀⠀⣼⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣧⠀⠀⠀⠀⠀⠀⠀⠀
  ⠀⢸⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⡇⠀⠀⠀⠀⠀⠀⠀⠀
  ⠀⠘⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⠃⠀⠀⠀⠀⠀⠀⠀⠀
  ⠀⠀⠈⠛⢿⣿⣿⣿⣿⣿⣿⣿⣿⣿⡿⠿⠛⠁⠀⠀⠀⠀⠀⠀⠀⠀⠀
  ⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀"#;

        self.messages.push_back(Message {
            role: MessageRole::System,
            content: banner.to_string(),
            timestamp: Local::now().timestamp_millis(),
        });

        // Gradient-like welcome messages
        self.messages.push_back(Message {
            role: MessageRole::System,
            content: format!(" Devin CLI v{} ", env!("CARGO_PKG_VERSION")),
            timestamp: Local::now().timestamp_millis(),
        });

        self.messages.push_back(Message {
            role: MessageRole::System,
            content: " AI-Powered Coding Agent - Ultra Level ".to_string(),
            timestamp: Local::now().timestamp_millis(),
        });

        self.messages.push_back(Message {
            role: MessageRole::System,
            content: format!(" {} | {} | Type /help for commands ", self.current_model, self.current_provider),
            timestamp: Local::now().timestamp_millis(),
        });
    }

    fn ui(&mut self, f: &mut Frame) {
        let size = f.area();

        // Dashboard mode
        if self.show_dashboard {
            self.render_dashboard(f, size);
            return;
        }

        // Zen mode - minimal UI
        if self.zen_mode {
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Min(5),     // Messages
                    Constraint::Length(1),   // Input (minimal)
                ])
                .split(size);

            self.render_messages(f, chunks[0]);
            self.render_input_minimal(f, chunks[1]);
            return;
        }

        // Check if we're in selection mode
        if self.mode == InputMode::SelectModel || self.mode == InputMode::SelectProvider || self.mode == InputMode::CommandPalette {
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Min(5),     // Messages
                    Constraint::Length(1),   // Status
                ])
                .split(size);

            self.render_messages(f, chunks[0]);
            self.render_selection(f, chunks[0]);
            self.render_status_bar(f, chunks[1]);
        } else if self.show_timeline {
            // Timeline view
            let chunks = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([
                    Constraint::Percentage(60),  // Messages
                    Constraint::Percentage(40),  // Timeline
                ])
                .split(size);

            let v_chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Min(5),     // Messages
                    Constraint::Length(3),   // Input
                    Constraint::Length(1),   // Status
                ])
                .split(chunks[0]);

            self.render_messages(f, v_chunks[0]);
            self.render_input(f, v_chunks[1]);
            self.render_status_bar(f, v_chunks[2]);
            self.render_timeline(f, chunks[1]);
        } else if self.processing {
            // Show thinking tree while processing
            let chunks = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([
                    Constraint::Percentage(60),  // Messages
                    Constraint::Percentage(40),  // Thinking tree
                ])
                .split(size);

            let v_chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Min(5),     // Messages
                    Constraint::Length(3),   // Input
                    Constraint::Length(1),   // Status
                ])
                .split(chunks[0]);

            self.render_messages(f, v_chunks[0]);
            self.render_input(f, v_chunks[1]);
            self.render_status_bar(f, v_chunks[2]);
            self.render_thinking_tree(f, chunks[1]);
        } else {
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Min(5),     // Messages
                    Constraint::Length(3),   // Input
                    Constraint::Length(1),   // Status
                ])
                .split(size);

            self.render_messages(f, chunks[0]);
            self.render_input(f, chunks[1]);
            self.render_status_bar(f, chunks[2]);
        }
    }

    fn render_input_minimal(&self, f: &mut Frame, area: Rect) {
        let input = if self.input.text.is_empty() {
            Span::styled(" _", Style::default().fg(Color::DarkGray))
        } else {
            Span::styled(&self.input.text, Style::default().fg(Color::White))
        };

        let paragraph = Paragraph::new(Line::from(input));
        f.render_widget(paragraph, area);

        // Show cursor
        let cursor_x = 1 + self.input.cursor_pos as u16;
        f.set_cursor_position((cursor_x, area.y));
    }

    fn render_messages(&self, f: &mut Frame, area: Rect) {
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::DarkGray));

        let inner = block.inner(area);

        if self.messages.is_empty() {
            f.render_widget(block, area);
            return;
        }

        let max_lines = inner.height as usize;
        let total_messages = self.messages.len();
        let start_idx = total_messages.saturating_sub(max_lines);

        let items: Vec<ListItem> = self.messages
            .iter()
            .skip(start_idx)
            .map(|msg| {
                let role_color = msg.role.color();
                let role_label = msg.role.label();

                let header = Line::from(vec![
                    Span::styled(
                        format!(" {} ", role_label),
                        Style::default().fg(role_color).add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        "│ ",
                        Style::default().fg(Color::DarkGray),
                    ),
                ]);

                // Color content based on confidence if available
                let content_lines: Vec<Line> = if !self.confidence_scores.is_empty() && msg.role == MessageRole::Assistant {
                    // Apply confidence coloring
                    msg.content.lines().enumerate().map(|(i, line)| {
                        let confidence = self.confidence_scores.get(i).copied().unwrap_or(0.8);
                        let color = if confidence >= 0.9 {
                            Color::Green
                        } else if confidence >= 0.7 {
                            Color::Yellow
                        } else {
                            Color::Red
                        };
                        Line::from(vec![
                            Span::raw("  "),
                            Span::styled(line.to_string(), Style::default().fg(color)),
                        ])
                    }).collect()
                } else {
                    // Default white coloring
                    msg.content.lines().map(|line| {
                        Line::from(vec![
                            Span::raw("  "),
                            Span::styled(line.to_string(), Style::default().fg(Color::White)),
                        ])
                    }).collect()
                };

                let mut lines = vec![header];
                lines.extend(content_lines);

                // Add empty line between messages for readability
                lines.push(Line::from(""));

                ListItem::new(lines)
            })
            .collect();

        let list = List::new(items);
        f.render_widget(block, area);
        f.render_stateful_widget(list, inner, &mut ListState::default());
    }

    fn render_input(&self, f: &mut Frame, area: Rect) {
        let border_color = if self.processing {
            Color::Yellow
        } else if self.show_commands {
            Color::Cyan
        } else {
            Color::Green
        };

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(border_color));

        let inner = block.inner(area);

        // Show slash commands if user typed /
        if self.show_commands && self.input.text.starts_with('/') {
            let filtered: Vec<&(String, String)> = self.slash_commands
                .iter()
                .filter(|(cmd, _)| cmd.starts_with(&self.input.text))
                .collect();

            if !filtered.is_empty() {
                let items: Vec<ListItem> = filtered.iter().map(|(cmd, desc)| {
                    ListItem::new(Line::from(vec![
                        Span::styled(format!("  {:<20}", cmd), Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
                        Span::styled(desc.as_str(), Style::default().fg(Color::DarkGray)),
                    ]))
                }).collect();

                let list = List::new(items)
                    .block(Block::default().borders(Borders::TOP).border_style(Style::default().fg(Color::DarkGray)));
                
                // Show commands in a popup above input
                let cmd_area = Rect {
                    x: inner.x,
                    y: inner.y.saturating_sub(filtered.len() as u16 + 1),
                    width: inner.width,
                    height: filtered.len() as u16 + 1,
                };
                f.render_widget(list, cmd_area);
            }
        }

        let prompt = Span::styled("> ", Style::default().fg(Color::Green).add_modifier(Modifier::BOLD));
        let input = Span::raw(&self.input.text);

        let paragraph = Paragraph::new(Line::from(vec![prompt, input]))
            .block(Block::default());

        f.render_widget(block, area);
        f.render_widget(paragraph, inner);

        // Show cursor
        if self.mode == InputMode::Insert || self.mode == InputMode::Command {
            let cursor_x = inner.x + 2 + self.input.cursor_pos as u16;
            f.set_cursor_position((cursor_x, inner.y));
        }
    }

    fn render_selection(&self, f: &mut Frame, area: Rect) {
        let block = Block::default()
            .title(Line::from(Span::styled(
                format!(" {} ", self.selection_title),
                Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
            )))
            .borders(Borders::ALL)
            .border_type(ratatui::widgets::BorderType::Rounded)
            .border_style(Style::default().fg(Color::Cyan));

        let inner = block.inner(area);

        let items: Vec<ListItem> = self.selection_items.iter().enumerate().map(|(i, item)| {
            let prefix = if i == self.selection_index {
                " ▸ "
            } else {
                "   "
            };
            let style = if i == self.selection_index {
                Style::default().fg(Color::Cyan).bg(Color::DarkGray).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::White)
            };
            ListItem::new(Line::from(Span::styled(format!("{}{}", prefix, item), style)))
        }).collect();

        let list = List::new(items);
        let mut state = ListState::default().with_selected(Some(self.selection_index));
        f.render_widget(block, area);
        f.render_stateful_widget(list, inner, &mut state);
    }

    fn render_status_bar(&self, f: &mut Frame, area: Rect) {
        let mode_str = match self.mode {
            InputMode::Normal => "NORMAL",
            InputMode::Insert => "INSERT",
            InputMode::Command => "CMD",
            InputMode::Help => "HELP",
            InputMode::History => "HISTORY",
            InputMode::SelectModel => "MODEL",
            InputMode::SelectProvider => "PROVIDER",
            InputMode::CommandPalette => "COMMANDS",
            InputMode::Recording => "REC",
        };

        let state_str = match &self.state {
            SystemState::Idle => "idle",
            SystemState::Processing => "processing...",
            SystemState::WaitingApprove => "waiting",
            SystemState::Executing => "executing",
            SystemState::Error(_) => "error",
        };

        let auto_str = if self.auto_mode { "auto" } else { "manual" };

        let left = format!(" {} │ {} ", mode_str, state_str);
        let center = format!("{} │ {}", self.current_provider, self.current_model);
        let activity = self.get_activity_sparkline();
        let right = format!("{} {} ", auto_str, activity);

        let line = Line::from(vec![
            Span::styled(left, Style::default().fg(Color::DarkGray)),
            Span::raw(" ".repeat(2)),
            Span::styled(center, Style::default().fg(Color::Cyan)),
            Span::raw(" ".repeat(2)),
            Span::styled(right, Style::default().fg(Color::DarkGray)),
        ]);

        let paragraph = Paragraph::new(line);
        f.render_widget(paragraph, area);
    }

    async fn handle_key_event(&mut self, key: crossterm::event::KeyEvent) -> Result<bool> {
        match self.mode {
            InputMode::Insert => self.handle_insert_mode(key).await,
            InputMode::Command => self.handle_command_mode(key).await,
            InputMode::Help | InputMode::History => {
                self.mode = InputMode::Insert;
                Ok(true)
            }
            InputMode::SelectModel => self.handle_select_model(key).await,
            InputMode::SelectProvider => self.handle_select_provider(key).await,
            InputMode::CommandPalette => self.handle_command_palette(key).await,
            _ => {
                self.mode = InputMode::Insert;
                Ok(true)
            }
        }
    }

    async fn handle_mouse_event(&mut self, mouse: crossterm::event::MouseEvent) {
        match mouse.kind {
            crossterm::event::MouseEventKind::ScrollUp => {
                self.scroll_offset = self.scroll_offset.saturating_add(3);
            }
            crossterm::event::MouseEventKind::ScrollDown => {
                self.scroll_offset = self.scroll_offset.saturating_sub(3);
            }
            crossterm::event::MouseEventKind::Down(_) => {
                // Handle click - could be used for selection in future
            }
            _ => {}
        }
    }

    async fn handle_insert_mode(&mut self, key: crossterm::event::KeyEvent) -> Result<bool> {
        match key.code {
            KeyCode::Enter => {
                let text = self.input.text.trim().to_string();
                if !text.is_empty() {
                    // Handle commands
                    if text.starts_with('/') {
                        self.execute_command(&text).await?;
                        // Check if /exit was called
                        if text == "/exit" || text == "/quit" {
                            return Ok(false); // Break the loop
                        }
                    } else {
                        // User message
                        self.messages.push_back(Message {
                            role: MessageRole::User,
                            content: text.clone(),
                            timestamp: Local::now().timestamp_millis(),
                        });
                        self.add_to_history(text.clone());
                        self.process_input(text).await;
                    }
                    self.input.clear();
                    self.show_commands = false;
                }
            }
            // Handle control key combinations BEFORE general char
            KeyCode::Char('c') if key.modifiers == KeyModifiers::CONTROL => {
                // Copy selected text or clear input
                if !self.input.text.is_empty() {
                    if self.copy_to_clipboard(&self.input.text).await {
                        self.set_status("Copied!");
                    } else {
                        self.set_status("Copy: no clipboard tool (install xsel/xclip)");
                    }
                }
            }
            KeyCode::Char('v') if key.modifiers == KeyModifiers::CONTROL => {
                // Paste from clipboard
                if let Some(text) = self.paste_from_clipboard().await {
                    for c in text.chars() {
                        self.input.insert_char(c);
                    }
                    self.show_commands = self.input.text.starts_with('/');
                    self.set_status("Pasted!");
                } else {
                    self.set_status("Paste: no clipboard tool");
                }
            }
            KeyCode::Char('q') if key.modifiers == KeyModifiers::CONTROL => {
                // Exit application
                return Ok(false);
            }
            KeyCode::Char('d') if key.modifiers == KeyModifiers::CONTROL => {
                // Toggle dashboard
                self.show_dashboard = !self.show_dashboard;
                self.zen_mode = false;
            }
            KeyCode::Char('z') if key.modifiers == KeyModifiers::CONTROL => {
                // Toggle zen mode
                self.zen_mode = !self.zen_mode;
                self.show_dashboard = false;
            }
            KeyCode::Char('l') if key.modifiers == KeyModifiers::CONTROL => {
                self.messages.clear();
            }
            KeyCode::Char('p') if key.modifiers == KeyModifiers::CONTROL | KeyModifiers::SHIFT => {
                // Command Palette
                self.mode = InputMode::CommandPalette;
                self.selection_items = self.slash_commands.iter().map(|(cmd, _)| cmd.clone()).collect();
                self.selection_index = 0;
                self.selection_title = "Command Palette".to_string();
            }
            KeyCode::Char('c') if key.modifiers == KeyModifiers::CONTROL | KeyModifiers::SHIFT => {
                // Copy last message
                if let Some(last_msg) = self.messages.iter().rev().find(|m| m.role == MessageRole::Assistant) {
                    if self.copy_to_clipboard(&last_msg.content).await {
                        self.set_status("Copied last response");
                    } else {
                        self.set_status("Copy failed");
                    }
                }
            }
            KeyCode::Char(c) => {
                self.input.insert_char(c);
                // Show commands when user types /
                self.show_commands = self.input.text.starts_with('/');
            }
            KeyCode::Backspace => {
                self.input.delete_char();
                // Update commands visibility
                self.show_commands = self.input.text.starts_with('/');
            }
            KeyCode::Left => {
                self.input.move_cursor_left();
            }
            KeyCode::Right => {
                self.input.move_cursor_right();
            }
            KeyCode::Home => {
                self.input.move_home();
            }
            KeyCode::End => {
                self.input.move_end();
            }
            KeyCode::Up => {
                self.navigate_history(-1);
            }
            KeyCode::Down => {
                self.navigate_history(1);
            }
            KeyCode::PageUp => {
                self.scroll_offset = self.scroll_offset.saturating_add(10);
            }
            KeyCode::PageDown => {
                self.scroll_offset = self.scroll_offset.saturating_sub(10);
            }
            KeyCode::Esc => {
                self.input.clear();
                self.show_commands = false;
            }
            _ => {}
        }
        Ok(true)
    }

    async fn handle_command_mode(&mut self, key: crossterm::event::KeyEvent) -> Result<bool> {
        match key.code {
            KeyCode::Enter => {
                let cmd = self.input.text.trim().to_string();
                self.input.clear();
                self.mode = InputMode::Insert;
                if !cmd.is_empty() {
                    self.execute_command(&cmd).await?;
                }
            }
            KeyCode::Char(c) => {
                self.input.insert_char(c);
            }
            KeyCode::Backspace => {
                self.input.delete_char();
            }
            KeyCode::Esc => {
                self.input.clear();
                self.mode = InputMode::Insert;
            }
            _ => {}
        }
        Ok(true)
    }

    async fn handle_select_model(&mut self, key: crossterm::event::KeyEvent) -> Result<bool> {
        match key.code {
            KeyCode::Esc => {
                self.mode = InputMode::Insert;
            }
            KeyCode::Enter => {
                if let Some(model) = self.selection_items.get(self.selection_index).cloned() {
                    self.switch_to_model(&model).await;
                }
                self.mode = InputMode::Insert;
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if self.selection_index > 0 {
                    self.selection_index -= 1;
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if self.selection_index + 1 < self.selection_items.len() {
                    self.selection_index += 1;
                }
            }
            KeyCode::PageUp => {
                self.selection_index = self.selection_index.saturating_sub(10);
            }
            KeyCode::PageDown => {
                self.selection_index = (self.selection_index + 10).min(self.selection_items.len().saturating_sub(1));
            }
            _ => {}
        }
        Ok(true)
    }

    async fn handle_select_provider(&mut self, key: crossterm::event::KeyEvent) -> Result<bool> {
        match key.code {
            KeyCode::Esc => {
                self.mode = InputMode::Insert;
            }
            KeyCode::Enter => {
                if let Some(provider) = self.selection_items.get(self.selection_index).cloned() {
                    self.switch_to_provider(&provider).await;
                }
                self.mode = InputMode::Insert;
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if self.selection_index > 0 {
                    self.selection_index -= 1;
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if self.selection_index + 1 < self.selection_items.len() {
                    self.selection_index += 1;
                }
            }
            KeyCode::PageUp => {
                self.selection_index = self.selection_index.saturating_sub(10);
            }
            KeyCode::PageDown => {
                self.selection_index = (self.selection_index + 10).min(self.selection_items.len().saturating_sub(1));
            }
            _ => {}
        }
        Ok(true)
    }

    async fn handle_command_palette(&mut self, key: crossterm::event::KeyEvent) -> Result<bool> {
        match key.code {
            KeyCode::Esc => {
                self.mode = InputMode::Insert;
            }
            KeyCode::Enter => {
                if let Some(cmd) = self.selection_items.get(self.selection_index).cloned() {
                    self.input.text = cmd;
                    self.mode = InputMode::Insert;
                    self.execute_command(&self.input.text.clone()).await?;
                    self.input.clear();
                }
                self.mode = InputMode::Insert;
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if self.selection_index > 0 {
                    self.selection_index -= 1;
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if self.selection_index + 1 < self.selection_items.len() {
                    self.selection_index += 1;
                }
            }
            KeyCode::Char(c) => {
                // Filter commands
                self.selection_items = self.slash_commands
                    .iter()
                    .filter(|(cmd, _)| cmd.contains(&c.to_string()))
                    .map(|(cmd, _)| cmd.clone())
                    .collect();
                self.selection_index = 0;
            }
            _ => {}
        }
        Ok(true)
    }

    fn navigate_history(&mut self, direction: i32) {
        if self.input_history.is_empty() {
            return;
        }

        match direction {
            -1 => {
                if let Some(idx) = self.history_index {
                    if idx > 0 {
                        self.history_index = Some(idx - 1);
                    }
                } else if !self.input_history.is_empty() {
                    self.history_index = Some(self.input_history.len() - 1);
                }
            }
            1 => {
                if let Some(idx) = self.history_index {
                    if idx + 1 < self.input_history.len() {
                        self.history_index = Some(idx + 1);
                    } else {
                        self.history_index = None;
                        self.input.clear();
                        return;
                    }
                }
            }
            _ => {}
        }

        if let Some(idx) = self.history_index {
            if let Some(text) = self.input_history.get(idx) {
                self.input.text = text.clone();
                self.input.cursor_pos = self.input.text.len();
            }
        }
    }

    fn add_to_history(&mut self, text: String) {
        if text.trim().is_empty() {
            return;
        }
        if self.input_history.back().map(|l| l == &text).unwrap_or(false) {
            return;
        }
        self.input_history.push_back(text);
        if self.input_history.len() > 1000 {
            self.input_history.pop_front();
        }
        save_history(&self.input_history);
    }

    async fn process_input(&mut self, text: String) {
        self.processing = true;
        self.state = SystemState::Processing;
        self.add_activity("Thinking...");
        self.thinking_tree.clear();
        self.thinking_tree.push("Analyzing request...".to_string());

        let cmd_preview = text.chars().take(50).collect();
        self.command_timeline.push((
            cmd_preview,
            "Processing...".to_string(),
            Instant::now(),
        ));

        let messages = vec![crate::llm::LLMMessage {
            role: "user".to_string(),
            content: text,
        }];

        self.messages.push_back(Message {
            role: MessageRole::Assistant,
            content: String::new(),
            timestamp: Local::now().timestamp_millis(),
        });
        let msg_idx = self.messages.len() - 1;

        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        self.thinking_tree.push("Generating response...".to_string());

        let llm_mgr = self.llm_manager.clone();
        let tool_reg = self.tool_registry.clone();
        let handle = tokio::spawn(async move {
            let llm = llm_mgr.lock().await;
            let tx_cb = tx.clone();
            let result = llm.complete_stream(messages, tool_reg, move |chunk| {
                let _ = tx_cb.send(chunk);
            }).await;
            drop(tx);
            result
        });

        self.stream_rx = Some(rx);
        self.stream_handle = Some(handle);
        self.stream_msg_idx = Some(msg_idx);
        self.stream_buffer = String::new();
    }

    async fn poll_stream(&mut self) {
        let Some(rx) = &mut self.stream_rx else { return };

        while let Ok(chunk) = rx.try_recv() {
            self.stream_buffer.push_str(&chunk);
            if let Some(idx) = self.stream_msg_idx {
                if let Some(msg) = self.messages.get_mut(idx) {
                    msg.content = self.stream_buffer.clone();
                }
            }
        }

        let Some(handle) = &mut self.stream_handle else { return };
        if !handle.is_finished() {
            return;
        }

        let handle = self.stream_handle.take();
        let rx = self.stream_rx.take();
        let msg_idx = self.stream_msg_idx.take();
        let full_response = std::mem::take(&mut self.stream_buffer);

        drop(rx);

        match handle {
            Some(handle) => {
                match handle.await {
                    Ok(Ok(_)) => {
                        if let Some(last) = self.command_timeline.last_mut() {
                            last.1 = "Success".to_string();
                        }
                        self.thinking_tree.push("Response complete".to_string());
                        self.processing = false;
                        self.state = SystemState::Idle;
                        self.add_activity("Ready");

                        if self.auto_mode && full_response.contains("TOOL_CALL:") {
                            self.auto_steps += 1;
                            self.thinking_tree.push("Executing tool...".to_string());
                            if self.auto_steps < self.max_auto_steps {
                                self.process_auto_tool(full_response).await;
                            }
                        }
                    }
                    Ok(Err(e)) => {
                        if let Some(idx) = msg_idx {
                            if idx < self.messages.len() {
                                self.messages.remove(idx);
                            }
                        }
                        self.messages.push_back(Message {
                            role: MessageRole::Error,
                            content: format!("Error: {}", e),
                            timestamp: Local::now().timestamp_millis(),
                        });
                        if let Some(last) = self.command_timeline.last_mut() {
                            last.1 = format!("Error: {}", e);
                        }
                        self.thinking_tree.push(format!("Error: {}", e));
                        self.processing = false;
                        self.state = SystemState::Idle;
                        self.add_activity("Error");
                    }
                    Err(e) => {
                        if let Some(idx) = msg_idx {
                            if idx < self.messages.len() {
                                self.messages.remove(idx);
                            }
                        }
                        self.messages.push_back(Message {
                            role: MessageRole::Error,
                            content: format!("Task error: {}", e),
                            timestamp: Local::now().timestamp_millis(),
                        });
                        self.processing = false;
                        self.state = SystemState::Idle;
                        self.add_activity("Error");
                    }
                }
            }
            None => {
                self.processing = false;
                self.state = SystemState::Idle;
                self.add_activity("Ready");
            }
        }
    }

    async fn process_auto_tool(&mut self, response: String) {
        let tool_registry = self.tool_registry.clone();

        for line in response.lines() {
            if let Some(tool_call) = line.strip_prefix("TOOL_CALL:") {
                let parts: Vec<&str> = tool_call.splitn(2, '|').collect();
                if parts.len() == 2 {
                    let tool_name = parts[0].trim();
                    let tool_args = parts[1].trim();

                    if let Some(tool) = tool_registry.get_tool(tool_name) {
                        let result = tool.execute(tool_args).await;

                        let msg = match result {
                            Ok(output) => format!("Tool {} executed successfully:\n{}", tool_name, output),
                            Err(e) => format!("Tool {} failed: {}", tool_name, e),
                        };

                        self.messages.push_back(Message {
                            role: MessageRole::Tool,
                            content: msg,
                            timestamp: Local::now().timestamp_millis(),
                        });
                    }
                }
            }
        }
    }

    async fn execute_command(&mut self, cmd: &str) -> Result<()> {
        let parts: Vec<&str> = cmd.splitn(2, ' ').collect();
        let command = parts[0].trim_start_matches('/');
        let _args = parts.get(1).unwrap_or(&"");

        match command {
            "help" => {
                self.show_help();
            }
            "clear" => {
                self.messages.clear();
            }
            "model" => {
                self.show_model_selection().await;
            }
            "provider" => {
                self.show_provider_selection().await;
            }
            "auto" => {
                self.auto_mode = !self.auto_mode;
                let msg = if self.auto_mode { "Auto mode enabled" } else { "Auto mode disabled" };
                self.messages.push_back(Message {
                    role: MessageRole::System,
                    content: msg.to_string(),
                    timestamp: Local::now().timestamp_millis(),
                });
            }
            "cost" => {
                let llm = self.llm_manager.lock().await;
                let cost = llm.format_cost_summary();
                drop(llm);
                self.messages.push_back(Message {
                    role: MessageRole::System,
                    content: cost,
                    timestamp: Local::now().timestamp_millis(),
                });
            }
            "record" => {
                self.recording = !self.recording;
                let msg = if self.recording { 
                    "Recording started. Commands will be saved." 
                } else { 
                    "Recording stopped."
                };
                self.messages.push_back(Message {
                    role: MessageRole::System,
                    content: msg.to_string(),
                    timestamp: Local::now().timestamp_millis(),
                });
            }
            "save" => {
                if self.recorded_commands.is_empty() {
                    self.messages.push_back(Message {
                        role: MessageRole::System,
                        content: "No commands recorded yet.".to_string(),
                        timestamp: Local::now().timestamp_millis(),
                    });
                } else {
                    let path = std::env::current_dir().unwrap_or_default().join("recorded_commands.sh");
                    let content = self.recorded_commands.join("\n");
                    if let Err(e) = std::fs::write(&path, format!("#!/bin/bash\n{}", content)) {
                        self.messages.push_back(Message {
                            role: MessageRole::Error,
                            content: format!("Failed to save: {}", e),
                            timestamp: Local::now().timestamp_millis(),
                        });
                    } else {
                        self.messages.push_back(Message {
                            role: MessageRole::System,
                            content: format!("Saved {} commands to {}", self.recorded_commands.len(), path.display()),
                            timestamp: Local::now().timestamp_millis(),
                        });
                    }
                }
            }
            "dashboard" => {
                self.show_dashboard = !self.show_dashboard;
                self.zen_mode = false;
                let msg = if self.show_dashboard { "Dashboard enabled" } else { "Dashboard disabled" };
                self.messages.push_back(Message {
                    role: MessageRole::System,
                    content: msg.to_string(),
                    timestamp: Local::now().timestamp_millis(),
                });
            }
            "zen" => {
                self.zen_mode = !self.zen_mode;
                self.show_dashboard = false;
                let msg = if self.zen_mode { "Zen mode enabled - minimal UI" } else { "Zen mode disabled" };
                self.messages.push_back(Message {
                    role: MessageRole::System,
                    content: msg.to_string(),
                    timestamp: Local::now().timestamp_millis(),
                });
            }
            "timeline" => {
                self.show_timeline = !self.show_timeline;
                let msg = if self.show_timeline { "Timeline enabled" } else { "Timeline disabled" };
                self.messages.push_back(Message {
                    role: MessageRole::System,
                    content: msg.to_string(),
                    timestamp: Local::now().timestamp_millis(),
                });
            }
            "tree" => {
                self.messages.push_back(Message {
                    role: MessageRole::System,
                    content: format!("Thinking tree has {} entries", self.thinking_tree.len()),
                    timestamp: Local::now().timestamp_millis(),
                });
            }
            "doc" => {
                // Auto-document commands
                let mut doc = String::from("# Session Documentation\n\n");
                doc.push_str(&format!("Date: {}\n", Local::now().format("%Y-%m-%d %H:%M:%S")));
                doc.push_str(&format!("Model: {}\n\n", self.current_model));
                
                doc.push_str("## Commands Executed\n\n");
                for (cmd, result, time) in &self.command_timeline {
                    let elapsed = time.elapsed().as_secs();
                    doc.push_str(&format!("### {} ({}s ago)\n", cmd, elapsed));
                    doc.push_str(&format!("Result: {}\n\n", result));
                }
                
                doc.push_str("## Messages\n\n");
                for msg in &self.messages {
                    doc.push_str(&format!("### {:?}\n{}\n\n", msg.role, msg.content));
                }
                
                let path = std::env::current_dir().unwrap_or_default().join("session_docs.md");
                if let Err(e) = std::fs::write(&path, &doc) {
                    self.messages.push_back(Message {
                        role: MessageRole::Error,
                        content: format!("Failed to save docs: {}", e),
                        timestamp: Local::now().timestamp_millis(),
                    });
                } else {
                    self.messages.push_back(Message {
                        role: MessageRole::System,
                        content: format!("Documentation saved to {}", path.display()),
                        timestamp: Local::now().timestamp_millis(),
                    });
                }
            }
            "stats" => {
                let total_cmds = self.command_timeline.len();
                let total_msgs = self.messages.len();
                let total_recorded = self.recorded_commands.len();
                let uptime = self.session_start.elapsed().as_secs();
                
                let stats = format!("Session Statistics:\n  Commands: {}\n  Messages: {}\n  Recorded: {}\n  Uptime: {}s\n  Model: {}\n  Provider: {}",
                    total_cmds, total_msgs, total_recorded, uptime, self.current_model, self.current_provider);
                
                self.messages.push_back(Message {
                    role: MessageRole::System,
                    content: stats,
                    timestamp: Local::now().timestamp_millis(),
                });
            }
            "exit" | "quit" => {
                return Ok(());
            }
            _ => {
                self.messages.push_back(Message {
                    role: MessageRole::Error,
                    content: format!("Unknown command: /{}. Type /help for available commands.", command),
                    timestamp: Local::now().timestamp_millis(),
                });
            }
        }

        // Record command if recording is enabled
        if self.recording && !cmd.is_empty() {
            self.recorded_commands.push(cmd.to_string());
        }

        Ok(())
    }

    fn show_help(&mut self) {
        let help = r#"Available Commands:
  /help       - Show this help message
  /clear      - Clear conversation history
  /model      - Switch AI model
  /provider   - Switch provider
  /auto       - Toggle auto mode
  /cost       - Show token usage and cost
  /record     - Toggle command recording
  /save       - Save recorded commands
  /dashboard  - Toggle live dashboard
  /zen        - Toggle zen mode
  /timeline   - Show command timeline
  /tree       - Show AI thinking tree
  /doc        - Save session documentation
  /stats      - Show session statistics
  /exit       - Exit the application

Keyboard Shortcuts:
  Ctrl+C      - Copy input
  Ctrl+V      - Paste
  Ctrl+Shift+C - Copy last response
  Ctrl+Shift+P - Command Palette
  Ctrl+D      - Toggle dashboard
  Ctrl+Z      - Toggle zen mode
  PgUp/PgDown - Scroll messages
  Esc         - Clear input / Cancel
  Enter       - Send message
  Up/Down     - Navigate history

Mouse:
  Scroll     - Scroll messages"#;

        self.messages.push_back(Message {
            role: MessageRole::System,
            content: help.to_string(),
            timestamp: Local::now().timestamp_millis(),
        });
    }

    fn add_activity(&mut self, activity: &str) {
        self.activity_log.push((activity.to_string(), Instant::now()));
        if self.activity_log.len() > 50 {
            self.activity_log.remove(0);
        }
    }

    fn get_activity_sparkline(&self) -> String {
        let _recent = self.activity_log.iter().rev().take(20).collect::<Vec<_>>();
        let chars = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];
        let idx = (Instant::now().elapsed().as_millis() as usize) % chars.len();
        
        if self.processing {
            format!("{} ", chars[idx])
        } else {
            " ".to_string()
        }
    }

    fn render_timeline(&self, f: &mut Frame, area: Rect) {
        use ratatui::widgets::{Block, Borders, Paragraph, Wrap};
        use ratatui::style::{Style, Color, Modifier};

        let mut lines = vec![
            Line::from(vec![
                Span::styled(" Command Timeline", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
            ]),
            Line::from(""),
        ];

        for (_i, (cmd, result, time)) in self.command_timeline.iter().rev().take(15).enumerate() {
            let elapsed = time.elapsed().as_secs();
            let time_str = if elapsed < 60 {
                format!("{}s", elapsed)
            } else if elapsed < 3600 {
                format!("{}m", elapsed / 60)
            } else {
                format!("{}h", elapsed / 3600)
            };

            let status_color = if result.contains("Error") {
                Color::Red
            } else if result.contains("Success") {
                Color::Green
            } else {
                Color::Yellow
            };

            lines.push(Line::from(vec![
                Span::styled(format!("  {} ", time_str), Style::default().fg(Color::DarkGray)),
                Span::styled(format!("{} ", cmd.chars().take(30).collect::<String>()), Style::default().fg(Color::White)),
                Span::styled("●", Style::default().fg(status_color)),
            ]));
        }

        if self.command_timeline.is_empty() {
            lines.push(Line::from(Span::styled(
                "  No commands yet",
                Style::default().fg(Color::DarkGray),
            )));
        }

        let block = Block::default()
            .title(" Timeline ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Cyan));
        
        let paragraph = Paragraph::new(lines)
            .block(block)
            .wrap(Wrap { trim: true });
        f.render_widget(paragraph, area);
    }

    fn render_thinking_tree(&self, f: &mut Frame, area: Rect) {
        use ratatui::widgets::{Block, Borders, Paragraph, Wrap};
        use ratatui::style::{Style, Color, Modifier};

        let mut lines = vec![
            Line::from(vec![
                Span::styled(" Thinking Process", Style::default().fg(Color::Magenta).add_modifier(Modifier::BOLD)),
            ]),
            Line::from(""),
        ];

        if self.thinking_tree.is_empty() {
            lines.push(Line::from(Span::styled(
                "  Waiting for AI...",
                Style::default().fg(Color::DarkGray),
            )));
        } else {
            for (i, thought) in self.thinking_tree.iter().enumerate() {
                let prefix = if i == self.thinking_tree.len() - 1 {
                    "  └─ "
                } else {
                    "  ├─ "
                };
                lines.push(Line::from(vec![
                    Span::styled(prefix, Style::default().fg(Color::DarkGray)),
                    Span::styled(thought.chars().take(50).collect::<String>(), Style::default().fg(Color::White)),
                ]));
            }
        }

        let block = Block::default()
            .title(" AI Thoughts ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Magenta));
        
        let paragraph = Paragraph::new(lines)
            .block(block)
            .wrap(Wrap { trim: true });
        f.render_widget(paragraph, area);
    }

    fn render_dashboard(&self, f: &mut Frame, area: Rect) {
        use ratatui::widgets::{Block, Borders, Paragraph, Wrap};
        use ratatui::style::{Style, Color, Modifier};

        let chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Percentage(33),
                Constraint::Percentage(33),
                Constraint::Percentage(34),
            ])
            .split(area);

        // Left panel - Stats
        let msg_count = self.messages.len().to_string();
        let cmd_count = self.recorded_commands.len().to_string();
        let recorded_count = self.recorded_commands.len().to_string();
        let auto_status = if self.auto_mode { "ON" } else { "OFF" };
        let uptime = self.session_start.elapsed().as_secs();
        let uptime_str = if uptime < 60 {
            format!("{}s", uptime)
        } else if uptime < 3600 {
            format!("{}m {}s", uptime / 60, uptime % 60)
        } else {
            format!("{}h {}m", uptime / 3600, (uptime % 3600) / 60)
        };
        
        let stats = vec![
            Line::from(vec![
                Span::styled(" Session Stats", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
            ]),
            Line::from(""),
            Line::from(vec![
                Span::styled("  Messages: ", Style::default().fg(Color::Gray)),
                Span::styled(&msg_count, Style::default().fg(Color::Green)),
            ]),
            Line::from(vec![
                Span::styled("  Commands: ", Style::default().fg(Color::Gray)),
                Span::styled(&cmd_count, Style::default().fg(Color::Green)),
            ]),
            Line::from(vec![
                Span::styled("  Recorded: ", Style::default().fg(Color::Gray)),
                Span::styled(&recorded_count, Style::default().fg(Color::Yellow)),
            ]),
            Line::from(vec![
                Span::styled("  Model: ", Style::default().fg(Color::Gray)),
                Span::styled(&self.current_model, Style::default().fg(Color::Yellow)),
            ]),
            Line::from(vec![
                Span::styled("  Provider: ", Style::default().fg(Color::Gray)),
                Span::styled(&self.current_provider, Style::default().fg(Color::Yellow)),
            ]),
            Line::from(vec![
                Span::styled("  Auto Mode: ", Style::default().fg(Color::Gray)),
                Span::styled(
                    auto_status,
                    Style::default().fg(if self.auto_mode { Color::Green } else { Color::Red }),
                ),
            ]),
            Line::from(vec![
                Span::styled("  Uptime: ", Style::default().fg(Color::Gray)),
                Span::styled(&uptime_str, Style::default().fg(Color::Cyan)),
            ]),
        ];

        let stats_block = Block::default()
            .title(" Statistics ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Cyan));
        
        let stats_para = Paragraph::new(stats)
            .block(stats_block)
            .wrap(Wrap { trim: true });
        f.render_widget(stats_para, chunks[0]);

        // Middle panel - Activity Timeline
        let mut timeline = vec![
            Line::from(vec![
                Span::styled(" Activity Timeline", Style::default().fg(Color::Magenta).add_modifier(Modifier::BOLD)),
            ]),
            Line::from(""),
        ];

        for (activity, time) in self.activity_log.iter().rev().take(10) {
            let elapsed = time.elapsed().as_secs();
            let time_str = if elapsed < 60 {
                format!("{}s ago", elapsed)
            } else if elapsed < 3600 {
                format!("{}m ago", elapsed / 60)
            } else {
                format!("{}h ago", elapsed / 3600)
            };
            
            timeline.push(Line::from(vec![
                Span::styled(format!("  {} ", time_str), Style::default().fg(Color::DarkGray)),
                Span::styled(activity, Style::default().fg(Color::White)),
            ]));
        }

        let timeline_block = Block::default()
            .title(" Activity ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Magenta));
        
        let timeline_para = Paragraph::new(timeline)
            .block(timeline_block)
            .wrap(Wrap { trim: true });
        f.render_widget(timeline_para, chunks[1]);

        // Right panel - Quick Actions
        let actions = vec![
            Line::from(vec![
                Span::styled(" Quick Actions", Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)),
            ]),
            Line::from(""),
            Line::from(vec![
                Span::styled("  Ctrl+D ", Style::default().fg(Color::Cyan)),
                Span::styled("Toggle Dashboard", Style::default().fg(Color::White)),
            ]),
            Line::from(vec![
                Span::styled("  Ctrl+Z ", Style::default().fg(Color::Cyan)),
                Span::styled("Toggle Zen Mode", Style::default().fg(Color::White)),
            ]),
            Line::from(vec![
                Span::styled("  Ctrl+C ", Style::default().fg(Color::Cyan)),
                Span::styled("Copy Input", Style::default().fg(Color::White)),
            ]),
            Line::from(vec![
                Span::styled("  Ctrl+V ", Style::default().fg(Color::Cyan)),
                Span::styled("Paste", Style::default().fg(Color::White)),
            ]),
            Line::from(vec![
                Span::styled("  /help  ", Style::default().fg(Color::Cyan)),
                Span::styled("Show Commands", Style::default().fg(Color::White)),
            ]),
            Line::from(vec![
                Span::styled("  /exit  ", Style::default().fg(Color::Cyan)),
                Span::styled("Exit App", Style::default().fg(Color::White)),
            ]),
        ];

        let actions_block = Block::default()
            .title(" Actions ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Yellow));
        
        let actions_para = Paragraph::new(actions)
            .block(actions_block)
            .wrap(Wrap { trim: true });
        f.render_widget(actions_para, chunks[2]);
    }

    pub async fn show_model_selection(&mut self) {
        let pc = self.provider_config.lock().await;
        if let Some(provider) = pc.get_active_provider() {
            self.selection_items = provider.models.iter().map(|m| m.name.clone()).collect();
            self.selection_index = provider.models.iter()
                .position(|m| m.name == self.current_model)
                .unwrap_or(0);
            self.selection_title = format!("Select Model [{}]", self.current_provider);
            drop(pc);
            self.mode = InputMode::SelectModel;
        }
    }

    pub async fn show_provider_selection(&mut self) {
        let pc = self.provider_config.lock().await;
        self.selection_items = pc.providers.keys().cloned().collect();
        self.selection_index = self.selection_items.iter()
            .position(|p| p == &pc.active_provider)
            .unwrap_or(0);
        self.selection_title = "Select Provider".to_string();
        drop(pc);
        self.mode = InputMode::SelectProvider;
    }

    // Public methods for commands module
    #[allow(dead_code)]
    pub fn add_system_message(&mut self, text: &str, _msg_type: &str) {
        self.messages.push_back(Message {
            role: MessageRole::System,
            content: text.to_string(),
            timestamp: Local::now().timestamp_millis(),
        });
    }

    pub fn add_error_message(&mut self, text: &str) {
        self.messages.push_back(Message {
            role: MessageRole::Error,
            content: text.to_string(),
            timestamp: Local::now().timestamp_millis(),
        });
    }

    pub fn add_success_message(&mut self, text: &str) {
        self.messages.push_back(Message {
            role: MessageRole::System,
            content: text.to_string(),
            timestamp: Local::now().timestamp_millis(),
        });
    }

    pub fn add_message(&mut self, role: &str, content: &str) {
        let msg_role = match role {
            "user" => MessageRole::User,
            "assistant" => MessageRole::Assistant,
            "error" => MessageRole::Error,
            "tool" => MessageRole::Tool,
            _ => MessageRole::System,
        };
        self.messages.push_back(Message {
            role: msg_role,
            content: content.to_string(),
            timestamp: Local::now().timestamp_millis(),
        });
    }

    pub fn clear_messages(&mut self) {
        self.messages.clear();
    }

    pub fn show_history(&mut self) {
        if !self.input_history.is_empty() {
            let history: Vec<String> = self.input_history.iter().rev().take(20).cloned().collect();
            let msg = format!("Recent history (last 20):\n{}",
                history.iter().enumerate().map(|(i, h)| format!("  {}. {}", i + 1, h)).collect::<Vec<_>>().join("\n")
            );
            self.add_system_message(&msg, "info");
        } else {
            self.add_system_message("No history available.", "info");
        }
    }

    pub async fn switch_to_model(&mut self, model_name: &str) {
        self.current_model = model_name.to_string();
        let mut llm = self.llm_manager.lock().await;
        llm.set_model(model_name);
        drop(llm);
        self.add_success_message(&format!("Switched to model: {}", model_name));
    }

    pub async fn switch_to_provider(&mut self, provider_name: &str) {
        let ok = {
            let mut pc = self.provider_config.lock().await;
            pc.switch_provider(provider_name).is_ok()
        };
        if ok {
            self.current_provider = provider_name.to_string();
            {
                let pc = self.provider_config.lock().await;
                if let Some(provider) = pc.get_active_provider() {
                    self.current_model = provider.default_model.clone();
                }
            }
            self.add_success_message(&format!("Switched to provider: {}", provider_name));
        } else {
            self.add_error_message(&format!("Provider '{}' not found", provider_name));
        }
    }

    pub async fn set_processing(&mut self, processing: bool, msg: &str) {
        self.processing = processing;
        if processing {
            self.state = SystemState::Processing;
        } else {
            self.state = SystemState::Idle;
        }
        if !msg.is_empty() {
            self.status_message = msg.to_string();
            self.status_time = Instant::now();
        }
    }

    pub fn set_status(&mut self, msg: &str) {
        self.status_message = msg.to_string();
        self.status_time = Instant::now();
    }
}

fn load_history() -> VecDeque<String> {
    let path = HOME_DIR
        .join(".rustcli")
        .join(HISTORY_FILE);

    if path.exists() {
        if let Ok(content) = std::fs::read_to_string(&path) {
            return content.lines().map(|l| l.to_string()).collect();
        }
    }
    VecDeque::new()
}

fn save_history(history: &VecDeque<String>) {
    let path = HOME_DIR
        .join(".rustcli")
        .join(HISTORY_FILE);

    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let lines: Vec<&str> = history.iter().map(|s| s.as_str()).collect();
    let _ = std::fs::write(&path, lines.join("\n"));
}

// Clipboard support
impl DevinCli {
    async fn copy_to_clipboard(&self, text: &str) -> bool {
        // First try system clipboard
        #[cfg(target_os = "macos")]
        {
            if let Ok(mut child) = std::process::Command::new("pbcopy")
                .stdin(std::process::Stdio::piped())
                .spawn() 
            {
                use std::io::Write;
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(text.as_bytes());
                }
                let _ = child.wait();
                return true;
            }
        }
        #[cfg(target_os = "linux")]
        {
            // Try xsel first (even without DISPLAY, it might work with some terminals)
            if let Ok(mut child) = std::process::Command::new("xsel")
                .args(["--clipboard", "--input"])
                .stdin(std::process::Stdio::piped())
                .spawn() 
            {
                use std::io::Write;
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(text.as_bytes());
                }
                let _ = child.wait();
                return true;
            }
            
            // Try xclip with display :0
            if let Ok(mut child) = std::process::Command::new("xclip")
                .args(["-selection", "clipboard"])
                .stdin(std::process::Stdio::piped())
                .env("DISPLAY", ":0")
                .spawn() 
            {
                use std::io::Write;
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(text.as_bytes());
                }
                let _ = child.wait();
                return true;
            }
        }
        #[cfg(target_os = "windows")]
        {
            if let Ok(mut child) = std::process::Command::new("clip")
                .stdin(std::process::Stdio::piped())
                .spawn() 
            {
                use std::io::Write;
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(text.as_bytes());
                }
                let _ = child.wait();
                return true;
            }
        }
        
        // Fallback: Save to temp file for manual copy
        let temp_path = std::env::temp_dir().join("rustcli_clipboard.txt");
        if let Err(_) = std::fs::write(&temp_path, text) {
            return false;
        }
        
        // Try to use xdotool or xclip with x11
        #[cfg(target_os = "linux")]
        {
            // Try setting DISPLAY and retrying
            if let Ok(mut child) = std::process::Command::new("xsel")
                .args(["--clipboard", "--input"])
                .stdin(std::process::Stdio::piped())
                .env("DISPLAY", ":0")
                .spawn() 
            {
                use std::io::Write;
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(text.as_bytes());
                }
                let _ = child.wait();
                return true;
            }
        }
        
        false
    }

    async fn paste_from_clipboard(&self) -> Option<String> {
        #[cfg(target_os = "macos")]
        {
            if let Ok(output) = std::process::Command::new("pbpaste").output() {
                return String::from_utf8(output.stdout).ok();
            }
        }
        #[cfg(target_os = "linux")]
        {
            // Try xsel first
            if let Ok(output) = std::process::Command::new("xsel")
                .args(["--clipboard", "--output"])
                .output() 
            {
                if output.status.success() && !output.stdout.is_empty() {
                    return String::from_utf8(output.stdout).ok();
                }
            }
            
            // Try xclip
            if let Ok(output) = std::process::Command::new("xclip")
                .args(["-selection", "clipboard", "-o"])
                .env("DISPLAY", ":0")
                .output() 
            {
                if output.status.success() && !output.stdout.is_empty() {
                    return String::from_utf8(output.stdout).ok();
                }
            }
            
            // Try xsel with DISPLAY
            if let Ok(output) = std::process::Command::new("xsel")
                .args(["--clipboard", "--output"])
                .env("DISPLAY", ":0")
                .output() 
            {
                if output.status.success() && !output.stdout.is_empty() {
                    return String::from_utf8(output.stdout).ok();
                }
            }
        }
        #[cfg(target_os = "windows")]
        {
            if let Ok(output) = std::process::Command::new("powershell")
                .args(["-command", "Get-Clipboard"])
                .output() 
            {
                return String::from_utf8(output.stdout).ok();
            }
        }
        
        // Fallback: Read from temp file
        let temp_path = std::env::temp_dir().join("rustcli_clipboard.txt");
        if let Ok(content) = std::fs::read_to_string(&temp_path) {
            return Some(content);
        }
        
        None
    }
}
