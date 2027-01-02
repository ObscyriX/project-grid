use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use aic_agent::{AgentError, GatewaySpec, ProviderAdministration, ProviderStatus};
use async_trait::async_trait;
use serde_json::{Map, Value};
use tokio::sync::Mutex;

use crate::gateway;

const BUILTIN_PROVIDERS: &[(&str, &str)] = &[
    ("anthropic", "Anthropic"),
    ("openai", "OpenAI"),
    ("google", "Gemini"),
    ("openrouter", "OpenRouter"),
    ("github-copilot", "GitHub Copilot"),
];

pub struct PiProviderAdministration {
    root: PathBuf,
    mutation: Arc<Mutex<()>>,
}

impl PiProviderAdministration {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            mutation: Arc::new(Mutex::new(())),
        }
    }

    pub(crate) fn agent_dir(&self) -> PathBuf {
        self.root.join("engine").join("agent")
    }

    pub(crate) fn mutation(&self) -> Arc<Mutex<()>> {
        self.mutation.clone()
    }

    fn ensure_portable_ready(&self) -> Result<(), AgentError> {
        if self.root.join("engine").join("runtime").is_dir() {
            return Ok(());
        }
        Err(AgentError::ProviderUnavailable(
            "download the portable engine before changing provider sign-in".into(),
        ))
    }
}

#[async_trait]
impl ProviderAdministration for PiProviderAdministration {
    async fn list(&self) -> Result<Vec<ProviderStatus>, AgentError> {
        let _guard = self.mutation.lock().await;
        let auth = read_object(&self.agent_dir().join("auth.json"), "credential")?;
        let models = read_object(&self.agent_dir().join("models.json"), "provider")?;
        let mut rows = Vec::new();
        for (id, name) in BUILTIN_PROVIDERS {
            rows.push(ProviderStatus {
                id: (*id).into(),
                name: (*name).into(),
                kind: "builtin".into(),
                signed_in: has_token(&auth, id),
                address: None,
                model_count: None,
            });
        }
        rows.extend(gateway::list_gateways(&models, &auth)?);
        Ok(rows)
    }

    async fn save_token(&self, id: &str, token: &str) -> Result<ProviderStatus, AgentError> {
        let (id, name) = builtin_provider(id)
            .ok_or_else(|| AgentError::ProviderNotFound("unknown provider".into()))?;
        let token = trimmed_token(token)?;
        self.ensure_portable_ready()?;
        let _guard = self.mutation.lock().await;
        let path = self.agent_dir().join("auth.json");
        let mut auth = read_object(&path, "credential")?;
        auth.insert(
            id.into(),
            serde_json::json!({"type": "api_key", "key": token}),
        );
        write_json_atomic(&path, Value::Object(auth))?;
        Ok(ProviderStatus {
            id: id.into(),
            name: name.into(),
            kind: "builtin".into(),
            signed_in: true,
            address: None,
            model_count: None,
        })
    }

    async fn remove_token(&self, id: &str) -> Result<(), AgentError> {
        let _ = builtin_provider(id)
            .ok_or_else(|| AgentError::ProviderNotFound("unknown provider".into()))?;
        self.ensure_portable_ready()?;
        let _guard = self.mutation.lock().await;
        let path = self.agent_dir().join("auth.json");
        if !path.exists() {
            return Ok(());
        }
        let mut auth = read_object(&path, "credential")?;
        auth.remove(id);
        write_json_atomic(&path, Value::Object(auth))
    }

    async fn create_gateway(&self, spec: GatewaySpec) -> Result<ProviderStatus, AgentError> {
        self.ensure_portable_ready()?;
        gateway::create(self, spec).await
    }

    async fn update_gateway(
        &self,
        id: &str,
        spec: GatewaySpec,
    ) -> Result<ProviderStatus, AgentError> {
        self.ensure_portable_ready()?;
        gateway::update(self, id, spec).await
    }

    async fn refresh_gateway(&self, id: &str) -> Result<ProviderStatus, AgentError> {
        self.ensure_portable_ready()?;
        gateway::refresh(self, id).await
    }

    async fn remove_gateway(&self, id: &str) -> Result<(), AgentError> {
        self.ensure_portable_ready()?;
        gateway::remove(self, id).await
    }
}

pub(crate) fn builtin_provider(id: &str) -> Option<(&'static str, &'static str)> {
    BUILTIN_PROVIDERS
        .iter()
        .copied()
        .find(|(provider_id, _)| *provider_id == id)
}

pub(crate) fn builtin_provider_exists(id: &str) -> bool {
    builtin_provider(id).is_some()
}

pub(crate) fn trimmed_token(token: &str) -> Result<&str, AgentError> {
    let token = token.trim();
    if token.is_empty() {
        return Err(AgentError::ProviderInvalid("token is required".into()));
    }
    Ok(token)
}

pub(crate) fn has_token(auth: &Map<String, Value>, id: &str) -> bool {
    auth.get(id)
        .and_then(Value::as_object)
        .and_then(|entry| entry.get("key"))
        .and_then(Value::as_str)
        .is_some_and(|key| !key.trim().is_empty())
}

pub(crate) fn read_object(path: &Path, label: &str) -> Result<Map<String, Value>, AgentError> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(_) => {
            return Err(AgentError::ProviderStorage(format!(
                "could not read {label} file"
            )))
        }
    };
    let value: Value = serde_json::from_slice(&bytes)
        .map_err(|_| AgentError::ProviderStorage(format!("{label} file contains invalid JSON")))?;
    value.as_object().cloned().ok_or_else(|| {
        AgentError::ProviderStorage(format!("{label} file must contain a JSON object"))
    })
}

pub(crate) fn write_json_atomic(path: &Path, value: Value) -> Result<(), AgentError> {
    let bytes = serde_json::to_vec_pretty(&value)
        .map_err(|_| AgentError::ProviderStorage("could not encode provider data".into()))?;
    publish_pair(&[(path.to_path_buf(), bytes)])
}

pub(crate) fn publish_pair(files: &[(PathBuf, Vec<u8>)]) -> Result<(), AgentError> {
    if files.is_empty() {
        return Ok(());
    }
    let mut prepared = Vec::with_capacity(files.len());
    for (path, bytes) in files {
        let parent = path
            .parent()
            .ok_or_else(|| AgentError::ProviderStorage("invalid provider path".into()))?;
        fs::create_dir_all(parent)
            .map_err(|_| AgentError::ProviderStorage("could not prepare provider folder".into()))?;
        let temp = unique_path(parent, path, "tmp");
        let mut file = open_private_new(&temp)?;
        file.write_all(bytes)
            .and_then(|_| file.sync_all())
            .map_err(|_| {
                let _ = fs::remove_file(&temp);
                AgentError::ProviderStorage("could not write provider data".into())
            })?;
        prepared.push(Prepared {
            target: path.clone(),
            temp,
            backup: unique_path(parent, path, "bak"),
            backed_up: false,
            published: false,
        });
    }

    let result = (|| {
        for item in &mut prepared {
            if item.target.exists() {
                fs::rename(&item.target, &item.backup).map_err(|_| storage_failure())?;
                item.backed_up = true;
            }
        }
        for item in &mut prepared {
            fs::rename(&item.temp, &item.target).map_err(|_| storage_failure())?;
            item.published = true;
        }
        Ok(())
    })();

    if result.is_err() {
        for item in prepared.iter_mut().rev() {
            if item.published {
                let _ = fs::remove_file(&item.target);
            }
            if item.backed_up {
                let _ = fs::rename(&item.backup, &item.target);
            }
        }
    }
    for item in &prepared {
        let _ = fs::remove_file(&item.temp);
        let _ = fs::remove_file(&item.backup);
    }
    result
}

fn storage_failure() -> AgentError {
    AgentError::ProviderStorage("could not update provider files".into())
}

struct Prepared {
    target: PathBuf,
    temp: PathBuf,
    backup: PathBuf,
    backed_up: bool,
    published: bool,
}

static NEXT_FILE: AtomicU64 = AtomicU64::new(1);

fn unique_path(parent: &Path, target: &Path, suffix: &str) -> PathBuf {
    loop {
        let serial = NEXT_FILE.fetch_add(1, Ordering::Relaxed);
        let name = target
            .file_name()
            .map(|name| name.to_string_lossy())
            .unwrap_or_default();
        let path = parent.join(format!(".{name}.{}.{serial}.{suffix}", std::process::id()));
        if !path.exists() {
            return path;
        }
    }
}

fn open_private_new(path: &Path) -> Result<File, AgentError> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .open(path)
        .map_err(|_| AgentError::ProviderStorage("could not prepare provider data".into()))
}
