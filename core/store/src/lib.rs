//! Projects, cards and their files on disk. The only package that knows the folder layout.

use std::collections::{BTreeMap, HashMap};
use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub working_dir: Option<PathBuf>,
    /// Optional saved folder path for the project's Media Viewer card.
    #[serde(default)]
    pub media_dir: Option<PathBuf>,
    #[serde(default)]
    pub remote: Option<String>,
    #[serde(default)]
    pub lead_can_add_cards: bool,
    pub limits: Limits,
    #[serde(default)]
    pub devices: Vec<Device>,
    pub cards: Vec<Card>,
}

/// One message inside a project-scoped assistant chat thread.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectChatMessage {
    pub role: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinking: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
    pub at_ms: u64,
}

/// A saved project-scoped assistant chat thread stored in `<project>/chats/<id>.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectChat {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub thinking: Option<String>,
    pub created_ms: u64,
    pub updated_ms: u64,
    #[serde(default)]
    pub messages: Vec<ProjectChatMessage>,
}

/// Summary row for listing project chat threads without loading all messages.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectChatSummary {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub thinking: Option<String>,
    pub created_ms: u64,
    pub updated_ms: u64,
    pub message_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Limits {
    pub max_cards: u32,
    pub max_running: u32,
}

/// Another machine that cards can run on, reached over SSH.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub host: String,
    /// "linux" or "windows".
    pub os: String,
    #[serde(default)]
    pub engine_command: Option<Vec<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CardPosition {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Card {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub kind: CardKind,
    pub engine: String,
    /// "local", or the id of a device in the project.
    pub device: String,
    #[serde(default)]
    pub working_dir: Option<PathBuf>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub tools: Option<Vec<String>>,
    /// The engine's reasoning effort, or none for the engine's default.
    #[serde(default)]
    pub thinking: Option<String>,
    /// The card that manages this one, if any.
    #[serde(default)]
    pub parent: Option<String>,
    /// "human" or "lead".
    pub created_by: String,
    /// Optional saved canvas coordinates for free/auto-arranged layout.
    #[serde(default)]
    pub position: Option<CardPosition>,
    /// Optional IDs of cards whose result this card waits on (DAG edges).
    #[serde(default)]
    pub depends_on: Vec<String>,
}

pub type PromptOverrides = BTreeMap<String, String>;

#[derive(Debug, Clone, Default)]
pub struct NewProject {
    pub name: String,
    pub group: Option<String>,
    pub working_dir: Option<PathBuf>,
}

#[derive(Debug, Clone, Default)]
pub struct NewCard {
    pub name: String,
    pub kind: CardKind,
    pub model: Option<String>,
    pub tools: Option<Vec<String>>,
    pub thinking: Option<String>,
    pub parent: Option<String>,
    pub created_by: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardKind {
    #[default]
    Ai,
    Runner,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardFile {
    Prompt,
    Notes,
    NotesDetail,
    Plan,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Script {
    pub name: String,
    pub description: String,
    pub path: PathBuf,
    /// True for a script shared by every card of the project.
    pub shared: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredEvent {
    pub seq: u64,
    pub at_ms: u64,
    pub event: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanState {
    Todo,
    Doing,
    Done,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanItem {
    pub text: String,
    pub state: PlanState,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StoreError {
    #[error("not found: {0}")]
    NotFound(String),
    #[error("the name is already taken: {0}")]
    NameTaken(String),
    #[error("invalid: {0}")]
    Invalid(String),
    #[error("limit reached: {0}")]
    LimitReached(String),
    #[error("not a project folder: {0}")]
    NotAProject(String),
    #[error("in use: {0}")]
    InUse(String),
    #[error("i/o error: {0}")]
    Io(String),
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(1);

pub struct Store {
    root: PathBuf,
    projects_lock: Mutex<()>,
    events_lock: Mutex<()>,
    next_event: Mutex<HashMap<(String, String), u64>>,
}

impl Store {
    pub fn new(root: impl Into<PathBuf>) -> Store {
        Store {
            root: root.into(),
            projects_lock: Mutex::new(()),
            events_lock: Mutex::new(()),
            next_event: Mutex::new(HashMap::new()),
        }
    }

    /// `AIC_HOME` when set, otherwise `.aic` in the user's home folder.
    pub fn default_root() -> PathBuf {
        if let Some(path) = env::var_os("AIC_HOME") {
            return PathBuf::from(path);
        }

        #[cfg(windows)]
        let home = env::var_os("USERPROFILE");
        #[cfg(not(windows))]
        let home = env::var_os("HOME");

        match home {
            Some(path) => PathBuf::from(path).join(".aic"),
            None => PathBuf::from(".aic"),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn project_dir(&self, project: &str) -> PathBuf {
        self.root.join("projects").join(project)
    }

    pub fn card_dir(&self, project: &str, card: &str) -> PathBuf {
        self.project_dir(project).join("cards").join(card)
    }

    pub fn chat_dir(&self, project: &str, card: &str) -> PathBuf {
        self.project_dir(project).join("chats").join(card)
    }

    pub fn list_projects(&self) -> Result<Vec<Project>, StoreError> {
        let projects_dir = self.root.join("projects");
        let entries = match fs::read_dir(&projects_dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(StoreError::Io(error.to_string())),
        };

        let mut projects = Vec::new();
        for entry in entries.flatten() {
            if !entry.path().is_dir() {
                continue;
            }
            let file = entry.path().join("project.json");
            let Ok(bytes) = fs::read(file) else {
                continue;
            };
            if let Ok(project) = serde_json::from_slice::<Project>(&bytes) {
                projects.push(project);
            }
        }
        projects.sort_by(|a, b| {
            let a_name = a.name.to_lowercase();
            let b_name = b.name.to_lowercase();
            a_name.cmp(&b_name).then_with(|| a.name.cmp(&b.name))
        });
        Ok(projects)
    }

    pub fn create_project(&self, new: NewProject) -> Result<Project, StoreError> {
        let _guard = self
            .projects_lock
            .lock()
            .unwrap_or_else(|error| error.into_inner());

        let id = slug(&new.name);
        if id.is_empty() {
            return Err(StoreError::Invalid(new.name));
        }

        let dir = self.project_dir(&id);
        if dir.exists() {
            return Err(StoreError::NameTaken(id));
        }

        let cpus = std::thread::available_parallelism()
            .map(|count| count.get())
            .unwrap_or(1);
        let project = Project {
            id: id.clone(),
            name: new.name,
            group: new.group,
            working_dir: new.working_dir,
            remote: None,
            lead_can_add_cards: false,
            limits: recommended_limits(cpus),
            devices: Vec::new(),
            media_dir: None,
            cards: vec![Card {
                id: "main".to_string(),
                name: "Main".to_string(),
                kind: CardKind::Ai,
                engine: "pi".to_string(),
                device: "local".to_string(),
                working_dir: None,
                model: None,
                tools: None,
                thinking: None,
                parent: None,
                created_by: "human".to_string(),
                position: None,
                depends_on: Vec::new(),
            }],
        };

        fs::create_dir_all(dir.join("cards").join("main"))
            .map_err(|error| StoreError::Io(error.to_string()))?;
        fs::create_dir_all(dir.join("chats")).map_err(|error| StoreError::Io(error.to_string()))?;
        fs::create_dir_all(dir.join("scripts"))
            .map_err(|error| StoreError::Io(error.to_string()))?;
        fs::create_dir_all(dir.join("work")).map_err(|error| StoreError::Io(error.to_string()))?;
        fs::write(
            dir.join(".gitignore"),
            "chats/\nwork/\ncards/*/system-prompt.md\ntasks.db\ntasks.db-wal\ntasks.db-shm\n",
        )
        .map_err(|error| StoreError::Io(error.to_string()))?;
        write_project_json(&dir.join("project.json"), &project)?;

        Ok(project)
    }

    pub fn import_project(&self, source: &Path) -> Result<Project, StoreError> {
        let _guard = self
            .projects_lock
            .lock()
            .unwrap_or_else(|error| error.into_inner());

        let source_project = source.join("project.json");
        if !source_project.is_file() {
            return Err(StoreError::NotAProject(source.display().to_string()));
        }
        let bytes = fs::read(&source_project)
            .map_err(|error| StoreError::NotAProject(error.to_string()))?;
        let project: Project = serde_json::from_slice(&bytes)
            .map_err(|_| StoreError::NotAProject(source.display().to_string()))?;

        let destination = self.project_dir(&project.id);
        if destination.exists() {
            return Err(StoreError::NameTaken(project.id));
        }
        fs::create_dir_all(&destination).map_err(|error| StoreError::Io(error.to_string()))?;

        if let Err(error) = copy_project_contents(source, &destination) {
            return Err(error);
        }
        ensure_task_gitignore_in(&destination)?;
        fs::create_dir_all(destination.join("chats"))
            .map_err(|error| StoreError::Io(error.to_string()))?;
        fs::create_dir_all(destination.join("work"))
            .map_err(|error| StoreError::Io(error.to_string()))?;

        Ok(project)
    }

    pub fn load_global_prompts(&self) -> Result<PromptOverrides, StoreError> {
        read_prompt_file(&self.root.join("prompts.json"))
    }

    pub fn save_global_prompts(&self, prompts: &PromptOverrides) -> Result<(), StoreError> {
        write_prompt_file(&self.root.join("prompts.json"), prompts)
    }

    pub fn load_project_prompts(&self, project: &str) -> Result<PromptOverrides, StoreError> {
        let dir = self.project_dir(project);
        if !dir.join("project.json").is_file() {
            return Err(StoreError::NotFound(project.to_string()));
        }
        read_prompt_file(&dir.join("prompts.json"))
    }

    pub fn save_project_prompts(
        &self,
        project: &str,
        prompts: &PromptOverrides,
    ) -> Result<(), StoreError> {
        let dir = self.project_dir(project);
        if !dir.join("project.json").is_file() {
            return Err(StoreError::NotFound(project.to_string()));
        }
        write_prompt_file(&dir.join("prompts.json"), prompts)
    }

    pub fn load_project(&self, project: &str) -> Result<Project, StoreError> {
        let file = self.project_dir(project).join("project.json");
        let bytes = fs::read(&file).map_err(|_| StoreError::NotFound(project.to_string()))?;
        let project_data = serde_json::from_slice(&bytes)
            .map_err(|_| StoreError::NotFound(project.to_string()))?;
        let _ = ensure_task_gitignore_in(&self.project_dir(project));
        Ok(project_data)
    }

    pub fn ensure_task_gitignore(&self, project: &str) -> Result<(), StoreError> {
        let dir = self.project_dir(project);
        if !dir.join("project.json").is_file() {
            return Err(StoreError::NotFound(project.to_string()));
        }
        ensure_task_gitignore_in(&dir)
    }

    pub fn save_project(&self, project: &Project) -> Result<(), StoreError> {
        let _guard = self
            .projects_lock
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let dir = self.project_dir(&project.id);
        if !dir.is_dir() {
            return Err(StoreError::NotFound(project.id.clone()));
        }
        let file = dir.join("project.json");
        if !file.is_file() {
            return Err(StoreError::NotFound(project.id.clone()));
        }
        write_project_json(&file, project)
    }

    /// Removes the whole project folder: config, prompts, cards, chats, scripts,
    /// work, the task database and any git history inside it. The working folder
    /// is never touched, wherever it is. There is no undo.
    pub fn delete_project(&self, project: &str) -> Result<(), StoreError> {
        let _guard = self
            .projects_lock
            .lock()
            .unwrap_or_else(|error| error.into_inner());

        // Loading first gives the NotFound for an unknown project before anything is removed.
        self.load_project(project)?;
        // Callers that can race a live engine or chat turn (the delete route) wait
        // for those first; a sharing violation here is a real failure to report.
        fs::remove_dir_all(self.project_dir(project))
            .map_err(|error| StoreError::Io(error.to_string()))
    }

    /// Saves the project's Media Viewer folder path in `project.json`.
    pub fn set_media_dir(
        &self,
        project_id: &str,
        dir: Option<PathBuf>,
    ) -> Result<Project, StoreError> {
        let mut project = self.load_project(project_id)?;
        project.media_dir = dir;
        self.save_project(&project)?;
        Ok(project)
    }

    /// Saves a card's canvas position (`x`, `y`) in `project.json`.
    pub fn set_card_position(
        &self,
        project_id: &str,
        card_id: &str,
        position: CardPosition,
    ) -> Result<Card, StoreError> {
        if !position.x.is_finite() || !position.y.is_finite() {
            return Err(StoreError::Invalid(
                "position must be finite numbers".to_string(),
            ));
        }
        let mut project = self.load_project(project_id)?;
        let card = project
            .cards
            .iter_mut()
            .find(|card| card.id == card_id)
            .ok_or_else(|| StoreError::NotFound(card_id.to_string()))?;
        card.position = Some(position);
        let updated = card.clone();
        self.save_project(&project)?;
        Ok(updated)
    }

    /// Clones an existing project's cards, prompts, positions, and dependencies
    /// into a new project *without* copying chat logs, notes, or plans.
    pub fn clone_project_template(
        &self,
        source_project: &str,
        new_name: &str,
    ) -> Result<Project, StoreError> {
        let source = self.load_project(source_project)?;
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return Err(StoreError::Invalid(
                "project name cannot be empty".to_string(),
            ));
        }
        let created = self.create_project(NewProject {
            name: trimmed.to_string(),
            group: source.group.clone(),
            working_dir: None,
        })?;
        let mut cloned = self.load_project(&created.id)?;
        cloned.lead_can_add_cards = source.lead_can_add_cards;
        cloned.limits = source.limits.clone();
        cloned.cards = source.cards.clone();

        for card in &cloned.cards {
            let dir = self.card_dir(&cloned.id, &card.id);
            fs::create_dir_all(&dir).map_err(|err| StoreError::Io(err.to_string()))?;
            if let Ok(prompt) = self.read_card_file(source_project, &card.id, CardFile::Prompt) {
                let _ = self.write_card_file(&cloned.id, &card.id, CardFile::Prompt, &prompt);
            }
        }
        let source_prompts = self.project_dir(source_project).join("prompts.json");
        if source_prompts.is_file() {
            fs::copy(
                &source_prompts,
                self.project_dir(&cloned.id).join("prompts.json"),
            )
            .map_err(|error| StoreError::Io(error.to_string()))?;
        }
        self.save_project(&cloned)?;
        Ok(cloned)
    }

    fn chats_dir(&self, project: &str) -> PathBuf {
        self.project_dir(project).join("chats")
    }

    fn chat_file(&self, project: &str, chat_id: &str) -> PathBuf {
        self.chats_dir(project).join(format!("{chat_id}.json"))
    }

    fn chat_lock(path: &Path) -> Arc<Mutex<()>> {
        static LOCKS: OnceLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = OnceLock::new();
        let mut locks = LOCKS
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        locks
            .entry(path.to_path_buf())
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
    }

    fn safe_chat_id(chat_id: &str) -> Result<(), StoreError> {
        let valid = !chat_id.is_empty()
            && chat_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        if valid {
            Ok(())
        } else {
            Err(StoreError::Invalid(format!("invalid chat id: {chat_id}")))
        }
    }

    /// Lists all saved assistant chat threads for a project, newest updated first.
    pub fn list_project_chats(&self, project: &str) -> Result<Vec<ProjectChatSummary>, StoreError> {
        let _ = self.load_project(project)?;
        let dir = self.chats_dir(project);
        let mut out = Vec::new();
        let Ok(entries) = fs::read_dir(&dir) else {
            return Ok(out);
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            if let Ok(bytes) = fs::read(&path) {
                if let Ok(chat) = serde_json::from_slice::<ProjectChat>(&bytes) {
                    out.push(ProjectChatSummary {
                        id: chat.id,
                        title: chat.title,
                        model: chat.model,
                        thinking: chat.thinking,
                        created_ms: chat.created_ms,
                        updated_ms: chat.updated_ms,
                        message_count: chat.messages.len(),
                    });
                }
            }
        }
        out.sort_by(|a, b| {
            b.updated_ms
                .cmp(&a.updated_ms)
                .then_with(|| b.id.cmp(&a.id))
        });
        Ok(out)
    }

    /// Creates a new saved assistant chat thread in `<project>/chats/<id>.json`.
    pub fn create_project_chat(
        &self,
        project: &str,
        title: Option<&str>,
    ) -> Result<ProjectChat, StoreError> {
        let _ = self.load_project(project)?;
        let now = now_ms();
        let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let id = format!("chat-{now}-{seq}");
        let title = title
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("New chat")
            .to_string();
        let chat = ProjectChat {
            id: id.clone(),
            title,
            model: None,
            thinking: None,
            created_ms: now,
            updated_ms: now,
            messages: Vec::new(),
        };
        let dir = self.chats_dir(project);
        fs::create_dir_all(&dir).map_err(|err| StoreError::Io(err.to_string()))?;
        let path = self.chat_file(project, &id);
        let lock = Self::chat_lock(&path);
        let _guard = lock.lock().unwrap_or_else(|error| error.into_inner());
        write_project_chat_json(&path, &chat)?;
        Ok(chat)
    }

    /// Loads one saved assistant chat thread.
    pub fn load_project_chat(
        &self,
        project: &str,
        chat_id: &str,
    ) -> Result<ProjectChat, StoreError> {
        let _ = self.load_project(project)?;
        Self::safe_chat_id(chat_id)?;
        let file = self.chat_file(project, chat_id);
        let bytes = fs::read(&file).map_err(|_| StoreError::NotFound(chat_id.to_string()))?;
        serde_json::from_slice(&bytes).map_err(|_| StoreError::NotFound(chat_id.to_string()))
    }

    /// Loads one saved assistant chat thread with only its newest `limit` messages.
    pub fn load_project_chat_tail(
        &self,
        project: &str,
        chat_id: &str,
        limit: usize,
    ) -> Result<ProjectChat, StoreError> {
        let mut chat = self.load_project_chat(project, chat_id)?;
        if chat.messages.len() > limit {
            chat.messages = chat.messages.split_off(chat.messages.len() - limit);
        }
        Ok(chat)
    }

    /// Appends a message to a saved assistant chat thread and updates `updated_ms`.
    pub fn append_project_chat_message(
        &self,
        project: &str,
        chat_id: &str,
        role: &str,
        text: &str,
    ) -> Result<ProjectChat, StoreError> {
        self.append_project_chat_message_with_thinking(project, chat_id, role, text, None)
    }

    /// Appends a message (with optional assistant thinking text) to a saved assistant chat thread.
    pub fn append_project_chat_message_with_thinking(
        &self,
        project: &str,
        chat_id: &str,
        role: &str,
        text: &str,
        thinking: Option<&str>,
    ) -> Result<ProjectChat, StoreError> {
        self.append_project_chat_message_with_thinking_and_outcome(
            project, chat_id, role, text, thinking, None,
        )
    }

    /// Appends a message with optional thinking and terminal outcome.
    pub fn append_project_chat_message_with_thinking_and_outcome(
        &self,
        project: &str,
        chat_id: &str,
        role: &str,
        text: &str,
        thinking: Option<&str>,
        outcome: Option<&str>,
    ) -> Result<ProjectChat, StoreError> {
        let path = self.chat_file(project, chat_id);
        let lock = Self::chat_lock(&path);
        let _guard = lock.lock().unwrap_or_else(|error| error.into_inner());
        let mut chat = self.load_project_chat(project, chat_id)?;
        let now = now_ms();
        let thinking = thinking
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        chat.messages.push(ProjectChatMessage {
            role: role.to_string(),
            text: text.to_string(),
            thinking,
            outcome: outcome.map(str::to_string),
            at_ms: now,
        });
        chat.updated_ms = now;
        write_project_chat_json(&path, &chat)?;
        Ok(chat)
    }

    /// Renames a saved assistant chat thread.
    pub fn rename_project_chat(
        &self,
        project: &str,
        chat_id: &str,
        title: &str,
    ) -> Result<ProjectChat, StoreError> {
        let trimmed = title.trim();
        if trimmed.is_empty() {
            return Err(StoreError::Invalid(
                "chat title cannot be empty".to_string(),
            ));
        }
        let path = self.chat_file(project, chat_id);
        let lock = Self::chat_lock(&path);
        let _guard = lock.lock().unwrap_or_else(|error| error.into_inner());
        let mut chat = self.load_project_chat(project, chat_id)?;
        chat.title = trimmed.to_string();
        chat.updated_ms = now_ms();
        write_project_chat_json(&path, &chat)?;
        Ok(chat)
    }

    /// Sets or clears the selected model for a saved assistant chat thread.
    pub fn set_project_chat_model(
        &self,
        project: &str,
        chat_id: &str,
        model: Option<String>,
    ) -> Result<ProjectChat, StoreError> {
        let path = self.chat_file(project, chat_id);
        let lock = Self::chat_lock(&path);
        let _guard = lock.lock().unwrap_or_else(|error| error.into_inner());
        let mut chat = self.load_project_chat(project, chat_id)?;
        chat.model = model
            .map(|m| m.trim().to_string())
            .filter(|m| !m.is_empty());
        chat.updated_ms = now_ms();
        write_project_chat_json(&path, &chat)?;
        Ok(chat)
    }

    /// Sets or clears the reasoning effort (`thinking`) for a saved assistant chat thread.
    pub fn set_project_chat_thinking(
        &self,
        project: &str,
        chat_id: &str,
        thinking: Option<String>,
    ) -> Result<ProjectChat, StoreError> {
        let thinking = thinking
            .map(|level| level.trim().to_string())
            .filter(|level| !level.is_empty());
        if let Some(level) = &thinking {
            if !is_thinking_level(level) {
                return Err(StoreError::Invalid(format!(
                    "unknown thinking level: {level}"
                )));
            }
        }
        let path = self.chat_file(project, chat_id);
        let lock = Self::chat_lock(&path);
        let _guard = lock.lock().unwrap_or_else(|error| error.into_inner());
        let mut chat = self.load_project_chat(project, chat_id)?;
        chat.thinking = thinking;
        chat.updated_ms = now_ms();
        write_project_chat_json(&path, &chat)?;
        Ok(chat)
    }

    /// Deletes a saved assistant chat thread.
    pub fn delete_project_chat(&self, project: &str, chat_id: &str) -> Result<(), StoreError> {
        let _ = self.load_project(project)?;
        Self::safe_chat_id(chat_id)?;
        let file = self.chat_file(project, chat_id);
        let lock = Self::chat_lock(&file);
        let _guard = lock.lock().unwrap_or_else(|error| error.into_inner());
        if !file.is_file() {
            return Err(StoreError::NotFound(chat_id.to_string()));
        }
        fs::remove_file(&file).map_err(|err| StoreError::Io(err.to_string()))
    }

    pub fn add_card(&self, project: &str, new: NewCard) -> Result<Card, StoreError> {
        let _guard = self
            .projects_lock
            .lock()
            .unwrap_or_else(|error| error.into_inner());

        let mut saved = self.load_project(project)?;
        let id = slug(&new.name);
        if id.is_empty() {
            return Err(StoreError::Invalid(new.name));
        }
        if saved.cards.iter().any(|card| card.id == id) {
            return Err(StoreError::NameTaken(id));
        }
        if let Some(parent) = &new.parent {
            if !saved.cards.iter().any(|card| &card.id == parent) {
                return Err(StoreError::NotFound(parent.clone()));
            }
        }
        if saved.cards.len() as u32 >= saved.limits.max_cards {
            return Err(StoreError::LimitReached(project.to_string()));
        }
        if new.kind == CardKind::Runner
            && (new.model.is_some() || new.tools.is_some() || new.thinking.is_some())
        {
            return Err(StoreError::Invalid(
                "runner cards cannot have a model, tools, or thinking".to_string(),
            ));
        }

        let card = Card {
            id,
            name: new.name,
            kind: new.kind,
            engine: match new.kind {
                CardKind::Ai => "pi".to_string(),
                CardKind::Runner => String::new(),
            },
            device: "local".to_string(),
            working_dir: None,
            model: new.model,
            tools: new.tools,
            thinking: new.thinking,
            parent: new.parent,
            created_by: new.created_by,
            position: None,
            depends_on: Vec::new(),
        };
        fs::create_dir_all(self.card_dir(project, &card.id))
            .map_err(|error| StoreError::Io(error.to_string()))?;
        saved.cards.push(card.clone());
        write_project_json(&self.project_dir(project).join("project.json"), &saved)?;
        Ok(card)
    }

    pub fn update_card(&self, project: &str, card: Card) -> Result<(), StoreError> {
        let _guard = self
            .projects_lock
            .lock()
            .unwrap_or_else(|error| error.into_inner());

        let mut saved = self.load_project(project)?;
        let Some(index) = saved
            .cards
            .iter()
            .position(|existing| existing.id == card.id)
        else {
            return Err(StoreError::NotFound(card.id));
        };
        if saved.cards[index].kind != card.kind {
            return Err(StoreError::Invalid(
                "a card's kind cannot be changed".to_string(),
            ));
        }
        if card.kind == CardKind::Runner
            && (!card.engine.is_empty()
                || card.model.is_some()
                || card.tools.is_some()
                || card.thinking.is_some())
        {
            return Err(StoreError::Invalid(
                "runner cards cannot have an engine, model, tools, or thinking".to_string(),
            ));
        }
        saved.cards[index] = card;
        write_project_json(&self.project_dir(project).join("project.json"), &saved)
    }

    pub fn remove_card(&self, project: &str, card: &str) -> Result<(), StoreError> {
        let _guard = self
            .projects_lock
            .lock()
            .unwrap_or_else(|error| error.into_inner());

        let mut saved = self.load_project(project)?;
        let Some(index) = saved.cards.iter().position(|existing| existing.id == card) else {
            return Err(StoreError::NotFound(card.to_string()));
        };
        if saved.cards.len() == 1 {
            return Err(StoreError::InUse(card.to_string()));
        }
        if saved
            .cards
            .iter()
            .any(|existing| existing.parent.as_deref() == Some(card))
        {
            return Err(StoreError::InUse(card.to_string()));
        }
        saved.cards.remove(index);
        write_project_json(&self.project_dir(project).join("project.json"), &saved)
    }

    pub fn card_file_path(&self, project: &str, card: &str, file: CardFile) -> PathBuf {
        self.card_dir(project, card).join(card_file_name(file))
    }

    pub fn read_card_file(
        &self,
        project: &str,
        card: &str,
        file: CardFile,
    ) -> Result<String, StoreError> {
        let saved = self.load_project(project)?;
        if !saved.cards.iter().any(|existing| existing.id == card) {
            return Err(StoreError::NotFound(card.to_string()));
        }
        let path = self.card_file_path(project, card, file);
        match fs::read_to_string(path) {
            Ok(text) => Ok(text),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
            Err(error) => Err(StoreError::Io(error.to_string())),
        }
    }

    pub fn write_card_file(
        &self,
        project: &str,
        card: &str,
        file: CardFile,
        text: &str,
    ) -> Result<(), StoreError> {
        let saved = self.load_project(project)?;
        let saved_card = saved
            .cards
            .iter()
            .find(|existing| existing.id == card)
            .ok_or_else(|| StoreError::NotFound(card.to_string()))?;
        if saved_card.kind == CardKind::Runner && file == CardFile::Prompt {
            return Err(StoreError::Invalid(
                "runner cards cannot have an engine prompt".to_string(),
            ));
        }
        let dir = self.card_dir(project, card);
        fs::create_dir_all(&dir).map_err(|error| StoreError::Io(error.to_string()))?;
        fs::write(dir.join(card_file_name(file)), text)
            .map_err(|error| StoreError::Io(error.to_string()))
    }

    pub fn script_dirs(&self, project: &str, card: &str) -> Vec<PathBuf> {
        vec![
            self.project_dir(project).join("scripts"),
            self.card_dir(project, card).join("scripts"),
        ]
    }

    pub fn list_scripts(&self, project: &str, card: &str) -> Result<Vec<Script>, StoreError> {
        let saved = self.load_project(project)?;
        if !saved.cards.iter().any(|existing| existing.id == card) {
            return Err(StoreError::NotFound(card.to_string()));
        }

        let shared_dir = self.project_dir(project).join("scripts");
        let private_dir = self.card_dir(project, card).join("scripts");
        let mut scripts = Vec::new();
        scripts.extend(read_script_dir(&shared_dir, true)?);
        scripts.extend(read_script_dir(&private_dir, false)?);
        Ok(scripts)
    }

    pub fn append_event(
        &self,
        project: &str,
        card: &str,
        event: &Value,
    ) -> Result<StoredEvent, StoreError> {
        let saved = self.load_project(project)?;
        if !saved.cards.iter().any(|existing| existing.id == card) {
            return Err(StoreError::NotFound(card.to_string()));
        }

        let _guard = self
            .events_lock
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let key = (project.to_string(), card.to_string());
        if !self
            .next_event
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .contains_key(&key)
        {
            let file = self.chat_dir(project, card).join("events.jsonl");
            let max = read_event_max(&file);
            self.next_event
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .insert(key.clone(), max + 1);
        }

        let mut next = self
            .next_event
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let seq = *next.get(&key).unwrap_or(&1);
        let at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        let stored = StoredEvent {
            seq,
            at_ms,
            event: event.clone(),
        };

        let dir = self.chat_dir(project, card);
        fs::create_dir_all(&dir).map_err(|error| StoreError::Io(error.to_string()))?;
        let file = dir.join("events.jsonl");
        let line =
            serde_json::to_string(&stored).map_err(|error| StoreError::Io(error.to_string()))?;
        let mut options = OpenOptions::new();
        options.create(true).append(true);
        let mut handle = options
            .open(&file)
            .map_err(|error| StoreError::Io(error.to_string()))?;
        handle
            .write_all(format!("{line}\n").as_bytes())
            .map_err(|error| StoreError::Io(error.to_string()))?;
        handle
            .flush()
            .map_err(|error| StoreError::Io(error.to_string()))?;

        next.insert(key, seq + 1);
        Ok(stored)
    }

    pub fn read_events(
        &self,
        project: &str,
        card: &str,
        since: u64,
    ) -> Result<Vec<StoredEvent>, StoreError> {
        let saved = self.load_project(project)?;
        if !saved.cards.iter().any(|existing| existing.id == card) {
            return Err(StoreError::NotFound(card.to_string()));
        }

        let _guard = self
            .events_lock
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let file = self.chat_dir(project, card).join("events.jsonl");
        let text = match fs::read_to_string(&file) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(StoreError::Io(error.to_string())),
        };
        let mut events = Vec::new();
        for line in text.lines() {
            if let Ok(event) = serde_json::from_str::<StoredEvent>(line) {
                if event.seq > since {
                    events.push(event);
                }
            }
        }
        Ok(events)
    }
}

pub fn slug(name: &str) -> String {
    let mut result = String::new();
    let mut pending_dash = false;

    for ch in name.chars() {
        if ch.is_alphanumeric() {
            if pending_dash && !result.is_empty() {
                result.push('-');
            }
            pending_dash = false;
            result.extend(ch.to_lowercase());
        } else {
            pending_dash = !result.is_empty();
        }
    }
    result
}

pub fn recommended_limits(cpus: usize) -> Limits {
    let max_running = cpus.clamp(2, 8) as u32;
    Limits {
        max_cards: max_running * 2,
        max_running,
    }
}

/// True for the reasoning-effort words a card may carry as its `thinking` level.
pub fn is_thinking_level(level: &str) -> bool {
    matches!(
        level,
        "off" | "minimal" | "low" | "medium" | "high" | "xhigh" | "max"
    )
}

pub fn parse_plan(text: &str) -> Vec<PlanItem> {
    let mut items = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        let rest = if let Some(rest) = trimmed.strip_prefix("- ") {
            rest
        } else if let Some(rest) = trimmed.strip_prefix("* ") {
            rest
        } else {
            continue;
        };

        let (state, rest) = if let Some(rest) = rest.strip_prefix("[ ]") {
            (PlanState::Todo, rest)
        } else if let Some(rest) = rest.strip_prefix("[~]") {
            (PlanState::Doing, rest)
        } else if let Some(rest) = rest.strip_prefix("[x]") {
            (PlanState::Done, rest)
        } else if let Some(rest) = rest.strip_prefix("[X]") {
            (PlanState::Done, rest)
        } else {
            continue;
        };
        let item_text = rest.trim();
        if !item_text.is_empty() {
            items.push(PlanItem {
                text: item_text.to_string(),
                state,
            });
        }
    }
    items
}

fn card_file_name(file: CardFile) -> &'static str {
    match file {
        CardFile::Prompt => "prompt.md",
        CardFile::Notes => "notes.md",
        CardFile::NotesDetail => "notes-detail.md",
        CardFile::Plan => "plan.md",
    }
}

fn read_prompt_file(path: &Path) -> Result<PromptOverrides, StoreError> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(PromptOverrides::new());
        }
        Err(error) => {
            return Err(StoreError::Io(format!(
                "cannot read {}: {error}",
                path.display()
            )));
        }
    };
    serde_json::from_slice(&bytes).map_err(|error| {
        StoreError::Io(format!(
            "cannot read prompt JSON {}: {error}",
            path.display()
        ))
    })
}

fn write_prompt_file(path: &Path, prompts: &PromptOverrides) -> Result<(), StoreError> {
    let Some(parent) = path.parent() else {
        return Err(StoreError::Io(format!(
            "prompt path {} has no parent",
            path.display()
        )));
    };
    fs::create_dir_all(parent).map_err(|error| StoreError::Io(error.to_string()))?;
    let bytes =
        serde_json::to_vec_pretty(prompts).map_err(|error| StoreError::Io(error.to_string()))?;
    let serial = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("prompts.json");
    let temp = parent.join(format!(
        ".{file_name}.tmp-{}-{}",
        std::process::id(),
        serial
    ));
    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .map_err(|error| StoreError::Io(error.to_string()))?;
        file.write_all(&bytes)
            .map_err(|error| StoreError::Io(error.to_string()))?;
        file.flush()
            .map_err(|error| StoreError::Io(error.to_string()))?;
        file.sync_all()
            .map_err(|error| StoreError::Io(error.to_string()))?;
        drop(file);
        fs::rename(&temp, path).map_err(|error| StoreError::Io(error.to_string()))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

fn write_project_json(path: &Path, project: &Project) -> Result<(), StoreError> {
    let Some(parent) = path.parent() else {
        return Err(StoreError::Io("project path has no parent".to_string()));
    };
    fs::create_dir_all(parent).map_err(|error| StoreError::Io(error.to_string()))?;
    let bytes =
        serde_json::to_vec_pretty(project).map_err(|error| StoreError::Io(error.to_string()))?;
    let serial = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let temp = parent.join(format!(
        ".project.json.tmp-{}-{}",
        std::process::id(),
        serial
    ));
    fs::write(&temp, bytes).map_err(|error| StoreError::Io(error.to_string()))?;
    match fs::rename(&temp, path) {
        Ok(()) => Ok(()),
        Err(error) => {
            if path.is_file() {
                fs::remove_file(path)
                    .map_err(|remove_error| StoreError::Io(format!("{error}; {remove_error}")))?;
                if fs::rename(&temp, path).is_ok() {
                    Ok(())
                } else {
                    let _ = fs::remove_file(&temp);
                    Err(StoreError::Io(error.to_string()))
                }
            } else {
                let _ = fs::remove_file(&temp);
                Err(StoreError::Io(error.to_string()))
            }
        }
    }
}

fn write_project_chat_json(path: &Path, chat: &ProjectChat) -> Result<(), StoreError> {
    let Some(parent) = path.parent() else {
        return Err(StoreError::Io("chat path has no parent".to_string()));
    };
    fs::create_dir_all(parent).map_err(|error| StoreError::Io(error.to_string()))?;
    let bytes =
        serde_json::to_vec_pretty(chat).map_err(|error| StoreError::Io(error.to_string()))?;
    let serial = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let temp = parent.join(format!(".chat.json.tmp-{}-{}", std::process::id(), serial));
    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .map_err(|error| StoreError::Io(error.to_string()))?;
        file.write_all(&bytes)
            .map_err(|error| StoreError::Io(error.to_string()))?;
        file.flush()
            .map_err(|error| StoreError::Io(error.to_string()))?;
        file.sync_all()
            .map_err(|error| StoreError::Io(error.to_string()))?;
        drop(file);
        fs::rename(&temp, path).map_err(|error| StoreError::Io(error.to_string()))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

fn read_event_max(file: &Path) -> u64 {
    let Ok(text) = fs::read_to_string(file) else {
        return 0;
    };
    text.lines()
        .filter_map(|line| serde_json::from_str::<StoredEvent>(line).ok())
        .map(|event| event.seq)
        .max()
        .unwrap_or(0)
}

fn read_script_dir(dir: &Path, shared: bool) -> Result<Vec<Script>, StoreError> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(StoreError::Io(error.to_string())),
    };

    let mut folders = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() && path.join("SKILL.md").is_file() {
            folders.push(path);
        }
    }
    folders.sort_by(|a, b| {
        let a_name = a
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        let b_name = b
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        a_name.cmp(&b_name).then_with(|| {
            a.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .cmp(&b.file_name().unwrap_or_default().to_string_lossy())
        })
    });

    let mut scripts = Vec::new();
    for path in folders {
        let folder_name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let skill_path = path.join("SKILL.md");
        let text =
            fs::read_to_string(&skill_path).map_err(|error| StoreError::Io(error.to_string()))?;
        scripts.push(script_from_skill(&folder_name, path, &text, shared));
    }
    Ok(scripts)
}

fn trim_script_value(value: &str) -> String {
    let value = value.trim();
    if value.len() >= 2 {
        let bytes = value.as_bytes();
        if (bytes[0] == b'"' && bytes[value.len() - 1] == b'"')
            || (bytes[0] == b'\'' && bytes[value.len() - 1] == b'\'')
        {
            return value[1..value.len() - 1].trim().to_string();
        }
    }
    value.to_string()
}

fn copy_project_contents(source: &Path, destination: &Path) -> Result<(), StoreError> {
    for entry in fs::read_dir(source).map_err(|error| StoreError::Io(error.to_string()))? {
        let entry = entry.map_err(|error| StoreError::Io(error.to_string()))?;
        let name = entry.file_name();
        if name == "chats"
            || name == "work"
            || name == ".git"
            || name == "tasks.db"
            || name == "tasks.db-wal"
            || name == "tasks.db-shm"
        {
            continue;
        }
        let source_path = entry.path();
        let destination_path = destination.join(&name);
        if source_path.is_dir() {
            copy_dir_recursive(&source_path, &destination_path)?;
        } else if source_path.is_file() {
            if let Some(parent) = destination_path.parent() {
                fs::create_dir_all(parent).map_err(|error| StoreError::Io(error.to_string()))?;
            }
            fs::copy(&source_path, &destination_path)
                .map_err(|error| StoreError::Io(error.to_string()))?;
        }
    }
    Ok(())
}

fn ensure_task_gitignore_in(project_dir: &Path) -> Result<(), StoreError> {
    const TASK_LINES: [&str; 3] = ["tasks.db", "tasks.db-wal", "tasks.db-shm"];

    let path = project_dir.join(".gitignore");
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => {
            return Err(StoreError::Io(format!(
                "cannot read {}: {error}",
                path.display()
            )));
        }
    };
    let missing: Vec<&str> = TASK_LINES
        .into_iter()
        .filter(|required| !text.lines().any(|line| line.trim() == *required))
        .collect();
    if missing.is_empty() {
        return Ok(());
    }

    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut addition = String::new();
    if !text.is_empty() && !text.ends_with('\n') {
        addition.push_str(newline);
    }
    for line in missing {
        addition.push_str(line);
        addition.push_str(newline);
    }
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|error| StoreError::Io(format!("cannot append {}: {error}", path.display())))?;
    file.write_all(addition.as_bytes())
        .and_then(|()| file.flush())
        .map_err(|error| StoreError::Io(format!("cannot append {}: {error}", path.display())))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn copy_dir_recursive(source: &Path, destination: &Path) -> Result<(), StoreError> {
    fs::create_dir_all(destination).map_err(|error| StoreError::Io(error.to_string()))?;
    for entry in fs::read_dir(source).map_err(|error| StoreError::Io(error.to_string()))? {
        let entry = entry.map_err(|error| StoreError::Io(error.to_string()))?;
        let source_path = entry.path();
        let destination_path = destination.join(entry.file_name());
        if source_path.is_dir() {
            copy_dir_recursive(&source_path, &destination_path)?;
        } else if source_path.is_file() {
            fs::copy(&source_path, &destination_path)
                .map_err(|error| StoreError::Io(error.to_string()))?;
        }
    }
    Ok(())
}

/// Describes one script from its folder name and the text of its `SKILL.md`.
pub fn script_from_skill(folder: &str, path: PathBuf, skill_text: &str, shared: bool) -> Script {
    let mut name = None;
    let mut description = None;
    let mut lines = skill_text.lines();

    if lines.next().map(|line| line.trim()) == Some("---") {
        for line in lines {
            let line = line.trim();
            if line == "---" {
                break;
            }
            if let Some(value) = line.strip_prefix("name:") {
                name = Some(trim_script_value(value));
            } else if let Some(value) = line.strip_prefix("description:") {
                description = Some(trim_script_value(value));
            }
        }
    }

    Script {
        name: name
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| folder.to_string()),
        description: description.unwrap_or_default(),
        path,
        shared,
    }
}
