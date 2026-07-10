use crate::utils::prelude::*;
use std::sync::Arc;
use tokio::sync::broadcast;
use tokio::sync::Mutex;

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum SystemEvent {
    Input(String),
    Output(String),
    Error(String),
    Warning(String),
    Info(String),
    Success(String),
    Command(String, Vec<String>),
    ModelSwitch(String, String),
    ProviderSwitch(String),
    AgentStep(AgentStepInfo),
    ToolCall(String, String),
    ToolResult(String, bool),
    ModeChange(String),
    FileChange(String, FileChangeType),
    FileRead(String),
    FileWrite(String),
    FileDelete(String),
    TerminalCommand(String, i32),
    SearchResult(String, usize),
    StateChange(SystemState),
    Heartbeat,
    Shutdown,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum SystemState {
    Idle,
    Processing,
    WaitingApprove,
    Executing,
    Error(String),
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct AgentStepInfo {
    pub step: u32,
    pub action: String,
    pub status: String,
}

#[derive(Debug, Clone)]
pub struct EventBus {
    sender: broadcast::Sender<SystemEvent>,
    history: Arc<Mutex<Vec<SystemEvent>>>,
}

impl EventBus {
    pub fn new(capacity: usize) -> Self {
        let (sender, _) = broadcast::channel(capacity);
        Self {
            sender,
            history: Arc::new(Mutex::new(Vec::with_capacity(capacity))),
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<SystemEvent> {
        self.sender.subscribe()
    }

    pub async fn emit(&self, event: SystemEvent) {
        let _ = self.sender.send(event.clone());
        let mut history = self.history.lock().await;
        if history.len() >= 10000 {
            history.remove(0);
        }
        history.push(event);
    }

    pub async fn emit_info(&self, msg: String) {
        self.emit(SystemEvent::Info(msg)).await;
    }

    #[allow(dead_code)]
    pub async fn emit_success(&self, msg: String) {
        self.emit(SystemEvent::Success(msg)).await;
    }

    #[allow(dead_code)]
    pub async fn emit_error(&self, msg: String) {
        self.emit(SystemEvent::Error(msg)).await;
    }

    #[allow(dead_code)]
    pub async fn emit_warning(&self, msg: String) {
        self.emit(SystemEvent::Warning(msg)).await;
    }

    #[allow(dead_code)]
    pub async fn emit_output(&self, msg: String) {
        self.emit(SystemEvent::Output(msg)).await;
    }

    #[allow(dead_code)]
    pub async fn get_history(&self) -> Vec<SystemEvent> {
        self.history.lock().await.clone()
    }
}

#[allow(dead_code)]
pub struct EventLoop {
    event_bus: Arc<EventBus>,
    subscribers: Vec<(String, Box<dyn EventHandler + Send>)>,
    running: Arc<Mutex<bool>>,
}

#[allow(dead_code)]
pub trait EventHandler {
    fn handle(&mut self, event: &SystemEvent);
    fn name(&self) -> &str;
}

#[allow(dead_code)]
impl EventLoop {
    pub fn new(event_bus: Arc<EventBus>) -> Self {
        Self {
            event_bus,
            subscribers: Vec::new(),
            running: Arc::new(Mutex::new(false)),
        }
    }

    pub fn add_subscriber(&mut self, name: String, handler: Box<dyn EventHandler + Send>) {
        self.subscribers.push((name, handler));
    }

    pub async fn start(&self) {
        let running = self.running.clone();
        *running.lock().await = true;

        let mut rx = self.event_bus.subscribe();

        tokio::spawn(async move {
            while let Ok(event) = rx.recv().await {
                if matches!(event, SystemEvent::Shutdown) {
                    break;
                }
                if !*running.lock().await {
                    break;
                }
            }
        });
    }

    pub async fn stop(&self) {
        let mut running = self.running.lock().await;
        *running = false;
    }
}

pub fn create_event_bus() -> Arc<EventBus> {
    Arc::new(EventBus::new(10000))
}
