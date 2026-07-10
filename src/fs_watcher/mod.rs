use crate::events::{EventBus, SystemEvent};
use crate::utils::FileChangeType;
use anyhow::Result;
use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;

pub struct FsWatcher {
    event_bus: Arc<EventBus>,
    watcher: Arc<Mutex<Option<RecommendedWatcher>>>,
    watched_paths: Arc<Mutex<Vec<PathBuf>>>,
    running: Arc<Mutex<bool>>,
}

#[allow(dead_code)]
impl FsWatcher {
    pub fn new(event_bus: Arc<EventBus>) -> Self {
        Self {
            event_bus,
            watcher: Arc::new(Mutex::new(None)),
            watched_paths: Arc::new(Mutex::new(Vec::new())),
            running: Arc::new(Mutex::new(false)),
        }
    }

    pub async fn start(&self) -> Result<()> {
        if *self.running.lock().await {
            return Ok(());
        }

        *self.running.lock().await = true;
        let event_bus = self.event_bus.clone();
        let running = self.running.clone();

        let (tx, rx) = mpsc::channel::<notify::Result<Event>>();

        let mut watcher = RecommendedWatcher::new(
            move |res: notify::Result<Event>| {
                let _ = tx.send(res);
            },
            Config::default().with_poll_interval(Duration::from_secs(2)),
        )?;

        let paths = self.watched_paths.lock().await.clone();
        for path in &paths {
            if path.exists() {
                watcher.watch(path, RecursiveMode::Recursive)?;
            }
        }

        *self.watcher.lock().await = Some(watcher);

        tokio::spawn(async move {
            while *running.lock().await {
                match rx.recv_timeout(Duration::from_millis(100)) {
                    Ok(Ok(event)) => {
                        for path in &event.paths {
                            let change_type = match event.kind {
                                EventKind::Create(_) => FileChangeType::Created,
                                EventKind::Modify(_) => FileChangeType::Modified,
                                EventKind::Remove(_) => FileChangeType::Deleted,
                                _ => continue,
                            };
                            event_bus.emit(SystemEvent::FileChange(
                                path.to_string_lossy().to_string(),
                                change_type,
                            )).await;
                        }
                    }
                    Ok(Err(_)) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
            }
        });

        Ok(())
    }

    pub async fn stop(&self) -> Result<()> {
        *self.running.lock().await = false;
        if let Some(_watcher) = self.watcher.lock().await.take() {
            // Drop the watcher
        }
        Ok(())
    }

    pub async fn add_watch(&self, path: &PathBuf) -> Result<()> {
        let mut watched = self.watched_paths.lock().await;
        if !watched.contains(path) {
            watched.push(path.clone());
            if let Some(watcher) = self.watcher.lock().await.as_mut() {
                if path.exists() {
                    watcher.watch(path, RecursiveMode::Recursive)?;
                }
            }
        }
        Ok(())
    }

    pub async fn remove_watch(&self, path: &PathBuf) -> Result<()> {
        let mut watched = self.watched_paths.lock().await;
        watched.retain(|p| p != path);
        Ok(())
    }

    pub async fn watched_paths(&self) -> Vec<PathBuf> {
        self.watched_paths.lock().await.clone()
    }

    pub async fn is_running(&self) -> bool {
        *self.running.lock().await
    }
}
