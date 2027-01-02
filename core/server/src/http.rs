use aic_coord::{PromptSection, PromptSectionKey, PromptSource};
use aic_debug::{Entry, Level};
use aic_store::{
    is_thinking_level, recommended_limits, Card, CardFile, CardKind, Device, Limits, NewCard,
    NewProject, Project, StoreError,
};
use aic_vcs::{Git, VcsError};
use axum::body::{to_bytes, Body, Bytes};
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path as AxumPath, Query, Request, State};
use axum::http::{header, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get, patch, post, put};
use axum::{Json, Router};
use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use sysinfo::{Disks, Networks, Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use tokio::net::TcpListener;
use tokio::sync::{broadcast, watch, Mutex};
use tokio::task::JoinHandle;
use tower_http::services::{ServeDir, ServeFile};

use crate::approvals::ApprovalGate;
use crate::runtime::{CardState, RuntimeError};
use crate::Runtime;
use aic_agent::{ApprovalDecision, ApprovalMode, GatewaySpec, ProviderStatus};
use aic_tasks::{
    AnswerQuestion, CreateGroup, CreateTask, EditTask, QuestionAnswer, QuestionState, Task,
    TaskCommand, TaskError, TaskKind, TaskMutation, TaskPage, TaskQuery, TaskSource, TaskState,
    TaskStore,
};

pub struct ServeOptions {
    /// The address to listen on. Use port 0 to let the system pick one.
    pub addr: SocketAddr,
    /// The access token every API call must carry. None makes a random one.
    pub token: Option<String>,
    /// The folder holding the built UI, served for every path outside `/api`.
    pub ui_dir: Option<PathBuf>,
    /// When set, the address and token are written to `server.json` in this folder.
    pub info_dir: Option<PathBuf>,
    /// Whether other devices on the network may reach the server. None uses the choice saved in
    /// `server-settings.json` in the store's root, which is off in a new install.
    pub lan: Option<bool>,
    /// The addresses to listen on when network access is on. None uses the device's own
    /// IPv4 addresses. Tests set it, so that they need no real network.
    pub lan_addrs: Option<Vec<std::net::IpAddr>>,
}

pub struct ServerHandle {
    pub addr: SocketAddr,
    pub token: String,
    runtime: Arc<Runtime>,
    shutdown: Option<watch::Sender<bool>>,
    task: Option<JoinHandle<Result<(), std::io::Error>>>,
    network: Arc<NetworkAccess>,
    _private: (),
}

impl ServerHandle {
    pub async fn lan_urls(&self) -> Vec<String> {
        self.network.info().await.lan_urls
    }

    /// Stops accepting connections and stops every card.
    pub async fn shutdown(mut self) {
        self.runtime
            .debug()
            .log(Entry::new(Level::Info, "server.stop", "server is stopping"));
        self.network.shutdown().await;
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(true);
        }
        self.runtime.shutdown().await;
        if let Some(task) = self.task.take() {
            let _ = task.await;
        }
    }
}

#[derive(Clone)]
struct AppState {
    runtime: Arc<Runtime>,
    token: Arc<String>,
    shutdown: watch::Receiver<bool>,
    network: Arc<NetworkAccess>,
    resources: Arc<Mutex<ResourceSampler>>,
    approvals: Arc<ApprovalGate>,
}

/// Persistent samplers so CPU and network rates are deltas between polls rather than
/// measurements from a newly created, cold `System`.
struct ResourceSampler {
    system: System,
    networks: Networks,
    last_sample: Instant,
    last_received: u64,
    last_transmitted: u64,
    process_starts: HashMap<u32, u64>,
}

impl ResourceSampler {
    fn new() -> Result<Self, String> {
        let mut system = System::new().map_err(|error| error.to_string())?;
        system.refresh_cpu_usage();
        system.refresh_memory();
        let networks = Networks::new_with_refreshed_list().map_err(|error| error.to_string())?;
        let (received, transmitted) = totals(&networks);
        Ok(Self {
            system,
            networks,
            last_sample: Instant::now(),
            last_received: received,
            last_transmitted: transmitted,
            process_starts: HashMap::new(),
        })
    }
}

struct NetworkAccess {
    port: u16,
    local_url: String,
    lan_addrs: Option<Vec<IpAddr>>,
    settings: PathBuf,
    app: OnceLock<Router>,
    active: Mutex<NetworkListeners>,
}

#[derive(Default)]
struct NetworkListeners {
    lan: bool,
    urls: Vec<String>,
    tasks: Vec<JoinHandle<()>>,
}

impl NetworkAccess {
    async fn set_lan(&self, enabled: bool) -> Result<ServerInfo, Response> {
        let mut active = self.active.lock().await;
        if enabled && active.lan {
            return Ok(self.info_locked(&active));
        }
        if enabled {
            let addresses = self
                .addresses()
                .map_err(|message| error(StatusCode::INTERNAL_SERVER_ERROR, message))?;
            let app = self
                .app
                .get()
                .ok_or_else(|| {
                    error(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "server router is not ready",
                    )
                })?
                .clone();
            let mut tasks = Vec::new();
            let mut urls = Vec::new();
            for address in addresses {
                let listen = SocketAddr::new(address, self.port);
                match TcpListener::bind(listen).await {
                    Ok(listener) => {
                        let app = app.clone();
                        tasks.push(tokio::spawn(async move {
                            let _ = axum::serve(listener, app).await;
                        }));
                        urls.push(format!("http://{listen}"));
                    }
                    Err(_) => {}
                }
            }
            if tasks.is_empty() {
                return Err(error(
                    StatusCode::CONFLICT,
                    "network access could not be enabled on any address",
                ));
            }
            active.tasks = tasks;
            active.urls = urls;
            active.lan = true;
        } else {
            stop_network_tasks(&mut active);
        }
        save_lan_setting(&self.settings, enabled)
            .await
            .map_err(|message| {
                if enabled {
                    stop_network_tasks(&mut active);
                }
                error(StatusCode::INTERNAL_SERVER_ERROR, message)
            })?;
        Ok(self.info_locked(&active))
    }

    async fn info(&self) -> ServerInfo {
        let active = self.active.lock().await;
        self.info_locked(&active)
    }

    fn info_locked(&self, active: &NetworkListeners) -> ServerInfo {
        ServerInfo {
            lan: active.lan,
            port: self.port,
            local_url: self.local_url.clone(),
            lan_urls: active.urls.clone(),
        }
    }

    async fn shutdown(&self) {
        let mut active = self.active.lock().await;
        stop_network_tasks(&mut active);
    }

    fn addresses(&self) -> Result<Vec<IpAddr>, String> {
        if let Some(addresses) = &self.lan_addrs {
            return Ok(addresses.clone());
        }
        let interfaces = if_addrs::get_if_addrs().map_err(|error| error.to_string())?;
        Ok(interfaces
            .into_iter()
            .filter(|interface| !interface.is_loopback())
            .map(|interface| interface.ip())
            .filter(|address| {
                matches!(
                    address,
                    IpAddr::V4(ip) if !ip.is_link_local()
                )
            })
            .collect())
    }
}

fn stop_network_tasks(active: &mut NetworkListeners) {
    for task in active.tasks.drain(..) {
        task.abort();
    }
    active.urls.clear();
    active.lan = false;
}

#[derive(Clone, serde::Serialize)]
struct ServerInfo {
    lan: bool,
    port: u16,
    local_url: String,
    lan_urls: Vec<String>,
}

/// Starts the HTTP and WebSocket server and returns once it is listening.
pub async fn serve(runtime: Arc<Runtime>, options: ServeOptions) -> Result<ServerHandle, String> {
    let listener = TcpListener::bind(options.addr)
        .await
        .map_err(|error| error.to_string())?;
    let addr = listener.local_addr().map_err(|error| error.to_string())?;
    let token = match options.token {
        Some(token) => token,
        None => random_token()?,
    };
    runtime.debug().hide(&token);
    let ui_dir = options
        .ui_dir
        .as_ref()
        .map(|path| path.to_string_lossy().into_owned());
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let settings = runtime.store().root().join("server-settings.json");
    let desired_lan = match options.lan {
        Some(value) => value,
        None => read_lan_setting(&settings).await?.unwrap_or(false),
    };
    let network = Arc::new(NetworkAccess {
        port: addr.port(),
        local_url: format!("http://127.0.0.1:{}", addr.port()),
        lan_addrs: options.lan_addrs,
        settings,
        app: OnceLock::new(),
        active: Mutex::new(NetworkListeners::default()),
    });
    let resources = Arc::new(Mutex::new(ResourceSampler::new()?));
    let approvals = runtime.approvals();
    let state = AppState {
        runtime: runtime.clone(),
        token: Arc::new(token.clone()),
        shutdown: shutdown_rx,
        network: network.clone(),
        resources,
        approvals,
    };

    if let Some(info_dir) = options.info_dir {
        tokio::fs::create_dir_all(&info_dir)
            .await
            .map_err(|error| error.to_string())?;
        let info = json!({
            "url": format!("http://{addr}"),
            "token": token,
        });
        write_server_info(
            &info_dir.join("server.json"),
            &serde_json::to_vec(&info).map_err(|error| error.to_string())?,
        )
        .await
        .map_err(|error| error.to_string())?;
    }

    let api = Router::new()
        .route("/api/health", get(health))
        .route("/api/server", get(server_info).put(set_server_lan))
        .route("/api/limits/recommended", get(recommended))
        .route("/api/system/resources", get(system_resources))
        .route("/api/engine", get(engine_status).delete(remove_engine))
        .route("/api/engine/install", post(install_engine))
        .route("/api/providers", get(list_providers))
        .route(
            "/api/providers/{id}/credential",
            put(save_provider_token).delete(remove_provider_token),
        )
        .route("/api/providers/gateways", post(create_gateway))
        .route(
            "/api/providers/gateways/{id}",
            put(update_gateway).delete(remove_gateway),
        )
        .route(
            "/api/providers/gateways/{id}/refresh",
            post(refresh_gateway),
        )
        .route("/api/approvals", get(list_approvals))
        .route("/api/approvals/{id}/decide", post(decide_approval))
        .route(
            "/api/settings/approval-mode",
            get(get_approval_mode).put(set_approval_mode),
        )
        .route("/api/fs", get(fs_listing))
        .route("/api/prompts", get(get_prompts))
        .route(
            "/api/prompts/{key}",
            put(set_global_prompt).delete(reset_global_prompt),
        )
        .route("/api/projects", get(list_projects).post(create_project))
        .route("/api/running", get(running_snapshot))
        .route(
            "/api/running/processes/{id}/stop",
            post(stop_running_process),
        )
        .route("/api/projects/import", post(import_project))
        .route(
            "/api/projects/{p}",
            get(project_detail)
                .patch(update_project)
                .delete(delete_project),
        )
        .route(
            "/api/projects/{p}/devices/{d}",
            put(put_device).delete(delete_device),
        )
        .route("/api/projects/{p}/devices/{d}/check", post(check_device))
        .route("/api/projects/{p}/prompts", get(get_project_prompts))
        .route(
            "/api/projects/{p}/prompts/{key}",
            put(set_project_prompt).delete(reset_project_prompt),
        )
        .route("/api/projects/{p}/reset-status", post(reset_project_status))
        .route("/api/projects/{p}/reset-chats", post(reset_project_chats))
        .route("/api/projects/{p}/cards", post(create_card))
        .route(
            "/api/projects/{p}/cards/{c}",
            patch(update_card).delete(remove_card),
        )
        .route(
            "/api/projects/{p}/task-groups",
            get(task_groups).post(task_groups_create),
        )
        .route("/api/projects/{p}/task-groups/{g}", get(task_group))
        .route(
            "/api/projects/{p}/task-groups/{g}/archive",
            post(task_group_archive),
        )
        .route(
            "/api/projects/{p}/task-groups/{g}/restore",
            post(task_group_restore),
        )
        .route("/api/projects/{p}/tasks", get(tasks).post(task_create))
        .route(
            "/api/projects/{p}/tasks/{t}",
            get(task_show).patch(task_edit),
        )
        .route(
            "/api/projects/{p}/tasks/{t}/dependencies/{d}",
            post(task_add_dependency).delete(task_remove_dependency),
        )
        .route("/api/projects/{p}/tasks/{t}/cancel", post(task_cancel))
        .route("/api/projects/{p}/tasks/{t}/done", post(task_done))
        .route("/api/projects/{p}/tasks/{t}/retry", post(task_retry))
        .route("/api/projects/{p}/tasks/{t}/skip", post(task_skip))
        .route("/api/projects/{p}/questions", get(questions))
        .route("/api/projects/{p}/questions/{q}", get(question_show))
        .route(
            "/api/projects/{p}/questions/{q}/answer",
            post(answer_question),
        )
        .route("/api/projects/{p}/cards/{c}/start", post(start_card))
        .route("/api/projects/{p}/cards/{c}/stop", post(stop_card))
        .route("/api/projects/{p}/cards/{c}/abort", post(abort_card))
        .route("/api/projects/{p}/cards/{c}/new-session", post(new_session))
        .route("/api/projects/{p}/cards/{c}/message", post(send_message))
        .route("/api/projects/{p}/cards/{c}/status", get(card_status))
        .route("/api/projects/{p}/cards/{c}/events", get(card_events))
        .route(
            "/api/projects/{p}/cards/{c}/files/{name}",
            get(card_file).put(write_card_file),
        )
        .route(
            "/api/projects/{p}/cards/{c}/system-prompt",
            get(system_prompt),
        )
        .route("/api/projects/{p}/cards/{c}/plan", get(card_plan))
        .route("/api/projects/{p}/cards/{c}/scripts", get(card_scripts))
        .route("/api/projects/{p}/cards/{c}/models", get(card_models))
        .route("/api/projects/{p}/cards/{c}/model", put(set_card_model))
        .route(
            "/api/projects/{p}/cards/{c}/thinking",
            put(set_card_thinking),
        )
        .route("/api/projects/{p}/git", get(git_status))
        .route("/api/projects/{p}/git/{action}", post(git_action))
        .route("/api/projects/{p}/memory", get(project_memory))
        .route("/api/projects/{p}/memory/promote", post(promote_memory))
        .route("/api/projects/{p}/resources/{*path}", get(project_resource))
        .route("/api/projects/{p}/media", get(list_project_media))
        .route("/api/projects/{p}/media-dir", put(set_project_media_dir))
        .route(
            "/api/projects/{p}/media/file",
            get(stream_project_media_file)
                .post(write_project_media_file)
                .delete(delete_project_media_file),
        )
        .route(
            "/api/projects/{p}/cards/{c}/attachments",
            post(upload_card_attachment),
        )
        .route("/api/projects/{p}/clone-template", post(clone_template))
        .route(
            "/api/projects/{p}/cards/{c}/position",
            put(set_card_position),
        )
        .route(
            "/api/projects/{p}/chats",
            get(list_project_chats).post(create_project_chat),
        )
        .route(
            "/api/projects/{p}/chats/{t}",
            get(get_project_chat)
                .patch(rename_project_chat)
                .delete(delete_project_chat),
        )
        .route(
            "/api/projects/{p}/chats/{t}/messages",
            post(send_project_chat_message),
        )
        .route(
            "/api/projects/{p}/chats/{t}/messages/stream",
            post(send_project_chat_message_stream),
        )
        .route(
            "/api/projects/{p}/chats/{t}/abort",
            post(abort_project_chat),
        )
        .route(
            "/api/projects/{p}/chats/{t}/context",
            get(get_project_chat_context),
        )
        .route("/api/ws", get(websocket))
        .route("/api", any(api_not_found))
        .route("/api/", any(api_not_found))
        .route("/api/{*rest}", any(api_not_found))
        .layer(middleware::from_fn_with_state(state.clone(), authenticate))
        .layer(middleware::from_fn_with_state(state.clone(), log_request))
        .with_state(state.clone());

    let app = if let Some(ui_dir) = options.ui_dir {
        let index = ui_dir.join("index.html");
        api.fallback_service(ServeDir::new(ui_dir).fallback(ServeFile::new(index)))
    } else {
        api.fallback(not_found_page)
    };
    network
        .app
        .set(app.clone())
        .map_err(|_| "could not initialize network router".to_string())?;
    if desired_lan {
        if network.set_lan(true).await.is_err() {
            save_lan_setting(&network.settings, false).await?;
        }
    } else {
        save_lan_setting(&network.settings, false).await?;
    }

    let mut shutdown_rx = shutdown_tx.subscribe();
    let task = tokio::spawn(async move {
        axum::serve(listener, app)
            .with_graceful_shutdown(async move {
                while !*shutdown_rx.borrow_and_update() {
                    if shutdown_rx.changed().await.is_err() {
                        break;
                    }
                }
            })
            .await
    });
    let started = network.info().await;
    runtime.debug().log(
        Entry::new(Level::Info, "server.start", "server is listening").data(json!({
            "addr": addr.to_string(),
            "lan": started.lan,
            "lan_urls": started.lan_urls,
            "ui_dir": ui_dir,
        })),
    );

    Ok(ServerHandle {
        addr,
        token,
        runtime,
        shutdown: Some(shutdown_tx),
        task: Some(task),
        network,
        _private: (),
    })
}

async fn engine_status(
    State(state): State<AppState>,
) -> Result<Json<aic_agent::EngineStatus>, Response> {
    state
        .runtime
        .engine_status()
        .await
        .map(Json)
        .map_err(map_runtime)
}

async fn install_engine(
    State(state): State<AppState>,
) -> Result<(StatusCode, Json<aic_agent::EngineStatus>), Response> {
    state
        .runtime
        .install_engine()
        .await
        .map(|status| (StatusCode::ACCEPTED, Json(status)))
        .map_err(map_runtime)
}

async fn remove_engine(State(state): State<AppState>) -> Result<StatusCode, Response> {
    state
        .runtime
        .remove_engine()
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_runtime)
}

async fn list_providers(
    State(state): State<AppState>,
) -> Result<Json<Vec<ProviderStatus>>, Response> {
    state
        .runtime
        .providers()
        .await
        .map(Json)
        .map_err(map_runtime)
}

#[derive(Deserialize)]
struct ProviderTokenBody {
    token: String,
}

async fn save_provider_token(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    body: Result<Json<ProviderTokenBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<ProviderStatus>, Response> {
    let Json(body) = body.map_err(bad_json)?;
    let token = body.token.trim();
    if token.is_empty() {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "token is required".to_string(),
        ));
    }
    state.runtime.debug().hide(token);
    state
        .runtime
        .save_provider_token(&id, token)
        .await
        .map(Json)
        .map_err(map_runtime)
}

async fn remove_provider_token(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> Result<StatusCode, Response> {
    state
        .runtime
        .remove_provider_token(&id)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_runtime)
}

#[derive(Deserialize)]
struct GatewayBody {
    name: String,
    address: String,
    token: String,
}

impl GatewayBody {
    fn spec(self) -> Result<GatewaySpec, Response> {
        let name = self.name.trim().to_string();
        let token = self.token.trim().to_string();
        if name.is_empty() {
            return Err(error(
                StatusCode::BAD_REQUEST,
                "gateway name is required".to_string(),
            ));
        }
        if token.is_empty() {
            return Err(error(
                StatusCode::BAD_REQUEST,
                "token is required".to_string(),
            ));
        }
        Ok(GatewaySpec {
            name,
            address: self.address.trim().to_string(),
            token,
        })
    }
}

async fn create_gateway(
    State(state): State<AppState>,
    body: Result<Json<GatewayBody>, axum::extract::rejection::JsonRejection>,
) -> Result<(StatusCode, Json<ProviderStatus>), Response> {
    let Json(body) = body.map_err(bad_json)?;
    let spec = body.spec()?;
    state.runtime.debug().hide(&spec.token);
    state
        .runtime
        .create_gateway(spec)
        .await
        .map(|status| (StatusCode::CREATED, Json(status)))
        .map_err(map_runtime)
}

async fn update_gateway(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    body: Result<Json<GatewayBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<ProviderStatus>, Response> {
    let Json(body) = body.map_err(bad_json)?;
    let spec = body.spec()?;
    state.runtime.debug().hide(&spec.token);
    state
        .runtime
        .update_gateway(&id, spec)
        .await
        .map(Json)
        .map_err(map_runtime)
}

async fn refresh_gateway(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<ProviderStatus>, Response> {
    state
        .runtime
        .refresh_gateway(&id)
        .await
        .map(Json)
        .map_err(map_runtime)
}

async fn remove_gateway(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> Result<StatusCode, Response> {
    state
        .runtime
        .remove_gateway(&id)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_runtime)
}

fn random_token() -> Result<String, String> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).map_err(|error| error.to_string())?;
    let mut token = String::with_capacity(bytes.len() * 2);
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for byte in bytes {
        token.push(HEX[(byte >> 4) as usize] as char);
        token.push(HEX[(byte & 0x0f) as usize] as char);
    }
    Ok(token)
}

#[derive(Deserialize, Default)]
struct LanSetting {
    lan: Option<bool>,
}

async fn read_lan_setting(path: &Path) -> Result<Option<bool>, String> {
    match tokio::fs::read(path).await {
        Ok(bytes) => serde_json::from_slice::<LanSetting>(&bytes)
            .map(|setting| setting.lan)
            .map_err(|error| format!("could not read {}: {error}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

async fn save_lan_setting(path: &Path, lan: bool) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|error| error.to_string())?;
    }
    tokio::fs::write(path, json!({"lan": lan}).to_string())
        .await
        .map_err(|error| error.to_string())
}

#[cfg(unix)]
async fn write_server_info(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    use tokio::io::AsyncWriteExt;

    let mut file = tokio::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
        .await?;
    file.set_permissions(std::fs::Permissions::from_mode(0o600))
        .await?;
    file.write_all(contents).await
}

#[cfg(not(unix))]
async fn write_server_info(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    tokio::fs::write(path, contents).await
}

async fn authenticate(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let header_token = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(str::to_owned);
    let query_token = request.uri().query().and_then(|query| {
        query.split('&').find_map(|part| {
            let (name, value) = part.split_once('=').unwrap_or((part, ""));
            (name == "token").then(|| percent_decode(value))
        })
    });
    let valid = header_token
        .as_deref()
        .is_some_and(|candidate| constant_time_eq(candidate, &state.token))
        || query_token
            .as_deref()
            .is_some_and(|candidate| constant_time_eq(candidate, &state.token));
    if !valid {
        return error(StatusCode::UNAUTHORIZED, "a valid access token is required");
    }
    next.run(request).await
}

async fn log_request(State(state): State<AppState>, request: Request, next: Next) -> Response {
    if !state.runtime.debug().enabled() {
        return next.run(request).await;
    }
    if !request.uri().path().starts_with("/api") {
        return next.run(request).await;
    }
    let started = Instant::now();
    let method = request.method().to_string();
    let path = percent_decode(request.uri().path());
    let response = next.run(request).await;
    let status = response.status();
    let level = if status.as_u16() >= 500 {
        Level::Error
    } else if status.as_u16() >= 400 {
        Level::Warn
    } else if method == "GET" {
        Level::Debug
    } else {
        Level::Info
    };
    let (response, error_text) = if status.as_u16() >= 400 {
        response_with_error(response).await
    } else {
        (response, None)
    };
    let mut data = json!({
        "method": method,
        "path": path,
        "status": status.as_u16(),
        "ms": started.elapsed().as_millis() as u64,
    });
    if let Some(text) = error_text {
        data["error"] = Value::String(text);
    }
    let (project, card) = request_ids(&path);
    let mut entry = Entry::new(
        level,
        "http.request",
        format!("{method} {path} answered {}", status.as_u16()),
    )
    .data(data);
    if let (Some(project), Some(card)) = (&project, &card) {
        entry = entry.card(project, card);
    } else if let Some(project) = &project {
        entry = entry.project(project);
    }
    state.runtime.debug().log(entry);
    response
}

async fn response_with_error(response: Response) -> (Response, Option<String>) {
    let (parts, body) = response.into_parts();
    let Ok(bytes) = to_bytes(body, usize::MAX).await else {
        return (Response::from_parts(parts, Body::empty()), None);
    };
    let error_text = serde_json::from_slice::<Value>(&bytes)
        .ok()
        .and_then(|value| value.get("error")?.as_str().map(str::to_string));
    (Response::from_parts(parts, Body::from(bytes)), error_text)
}

fn request_ids(path: &str) -> (Option<String>, Option<String>) {
    let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    if parts.get(0) != Some(&"api")
        || parts.get(1) != Some(&"projects")
        || parts.get(2) == Some(&"import")
    {
        return (None, None);
    }
    let project = parts.get(2).map(|value| value.to_string());
    let card = if parts.get(3) == Some(&"cards") {
        parts.get(4).map(|value| value.to_string())
    } else {
        None
    };
    (project, card)
}

fn constant_time_eq(left: &str, right: &str) -> bool {
    let left = left.as_bytes();
    let right = right.as_bytes();
    let mut difference = (left.len() ^ right.len()) as u8;
    for index in 0..left.len().max(right.len()) {
        difference |=
            left.get(index).copied().unwrap_or(0) ^ right.get(index).copied().unwrap_or(0);
    }
    difference == 0
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let (Some(high), Some(low)) = (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                decoded.push(high << 4 | low);
                index += 3;
                continue;
            }
        }
        decoded.push(if bytes[index] == b'+' {
            b' '
        } else {
            bytes[index]
        });
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

fn hex(value: u8) -> Option<u8> {
    match value {
        b'0'..=b'9' => Some(value - b'0'),
        b'a'..=b'f' => Some(value - b'a' + 10),
        b'A'..=b'F' => Some(value - b'A' + 10),
        _ => None,
    }
}

async fn health() -> Json<Value> {
    Json(json!({"ok": true}))
}

async fn server_info(State(state): State<AppState>) -> Json<ServerInfo> {
    Json(state.network.info().await)
}

#[derive(Deserialize, Default)]
struct SetLanBody {
    lan: Option<bool>,
}

async fn set_server_lan(
    State(state): State<AppState>,
    body: Result<Json<SetLanBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<ServerInfo>, Response> {
    let Json(body) = body.map_err(bad_json)?;
    let lan = body
        .lan
        .ok_or_else(|| error(StatusCode::BAD_REQUEST, "lan is required"))?;
    let info = state.network.set_lan(lan).await?;
    state.runtime.debug().log(
        Entry::new(Level::Info, "server.lan", "network access changed").data(json!({
            "lan": info.lan,
            "lan_urls": info.lan_urls,
        })),
    );
    Ok(Json(info))
}

async fn recommended() -> Json<Value> {
    let cpus = std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(1);
    Json(serde_json::to_value(recommended_limits(cpus)).expect("limits serialize"))
}

#[derive(Deserialize, Default)]
struct RunningQuery {
    metrics: Option<bool>,
}

async fn running_snapshot(
    State(state): State<AppState>,
    Query(query): Query<RunningQuery>,
) -> Result<Json<Value>, Response> {
    let mut snapshot = state
        .runtime
        .running_snapshot(query.metrics.unwrap_or(false))
        .await
        .map_err(map_runtime)?;
    if query.metrics == Some(true) {
        let identities = snapshot
            .engines
            .iter()
            .flat_map(|row| row.process_members.iter())
            .chain(
                snapshot
                    .background
                    .iter()
                    .flat_map(|row| row.process_members.iter()),
            )
            .map(|member| (member.pid, member.started_ms))
            .collect::<HashMap<_, _>>();
        let resources = state.resources.clone();
        let sample = tokio::task::spawn_blocking(move || {
            let mut sampler = resources.blocking_lock();
            let native_pids = identities
                .keys()
                .map(|pid| Pid::from_u32(*pid))
                .collect::<Vec<_>>();
            let warm = identities
                .iter()
                .filter(|(pid, started)| sampler.process_starts.get(*pid) == Some(started))
                .map(|(pid, _)| *pid)
                .collect::<std::collections::HashSet<_>>();
            sampler.system.refresh_processes_specifics(
                ProcessesToUpdate::Some(&native_pids),
                false,
                ProcessRefreshKind::nothing()
                    .with_cpu()
                    .with_memory()
                    .with_exe(UpdateKind::OnlyIfNotSet),
            );
            sampler.process_starts = identities;
            native_pids
                .into_iter()
                .filter_map(|pid| {
                    sampler.system.process(pid).map(|process| {
                        (
                            pid.as_u32(),
                            (
                                f64::from(process.cpu_usage()),
                                process.memory(),
                                warm.contains(&pid.as_u32()),
                            ),
                        )
                    })
                })
                .collect::<HashMap<_, _>>()
        })
        .await
        .map_err(|caught| error(StatusCode::INTERNAL_SERVER_ERROR, caught.to_string()))?;
        for engine in &mut snapshot.engines {
            let samples = engine
                .process_members
                .iter()
                .filter_map(|member| {
                    sample
                        .get(&member.pid)
                        .map(|(cpu, memory, warm)| (*memory, *cpu, *warm))
                })
                .collect::<Vec<_>>();
            engine.memory_bytes =
                (!samples.is_empty()).then(|| samples.iter().map(|(memory, _, _)| memory).sum());
            engine.cpu_percent = (samples.iter().any(|(_, _, warm)| *warm)).then(|| {
                samples
                    .iter()
                    .filter(|(_, _, warm)| *warm)
                    .map(|(_, cpu, _)| cpu)
                    .sum()
            });
        }
        for process in &mut snapshot.background {
            let samples = process
                .process_members
                .iter()
                .filter_map(|member| {
                    sample
                        .get(&member.pid)
                        .map(|(cpu, memory, warm)| (*memory, *cpu, *warm))
                })
                .collect::<Vec<_>>();
            process.memory_bytes =
                (!samples.is_empty()).then(|| samples.iter().map(|(memory, _, _)| memory).sum());
            process.cpu_percent = (samples.iter().any(|(_, _, warm)| *warm)).then(|| {
                samples
                    .iter()
                    .filter(|(_, _, warm)| *warm)
                    .map(|(_, cpu, _)| cpu)
                    .sum()
            });
        }
    }
    Ok(Json(
        serde_json::to_value(snapshot).expect("running snapshot serializes"),
    ))
}

async fn stop_running_process(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> Result<StatusCode, Response> {
    match state.runtime.stop_background(&id).await {
        Ok(()) => Ok(StatusCode::NO_CONTENT),
        Err(RuntimeError::NotFound(_)) => Err(error(
            StatusCode::NOT_FOUND,
            "process is not tracked".to_string(),
        )),
        Err(RuntimeError::ProcessStillRunning { remaining }) => Err(Response::builder()
            .status(StatusCode::INTERNAL_SERVER_ERROR)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({
                    "error": format!("could not stop {remaining} tracked processes"),
                    "remaining": remaining
                })
                .to_string(),
            ))
            .expect("stop error response")),
        Err(RuntimeError::Agent(text)) => Err(error(StatusCode::INTERNAL_SERVER_ERROR, text)),
        Err(error) => Err(map_runtime(error)),
    }
}

/// A snapshot of this machine for the page: CPU, memory, the disk of the working folder and
/// the network rate, measured over a short window. Works on Windows and Linux.
async fn system_resources(State(state): State<AppState>) -> Result<Json<Value>, Response> {
    let mut sampler = state.resources.lock().await;
    let since_last = sampler.last_sample.elapsed();
    let minimum_gap = Duration::from_millis(250);
    if since_last < minimum_gap {
        tokio::time::sleep(minimum_gap - since_last).await;
    }
    sampler.system.refresh_cpu_usage();
    let cpus = sampler.system.cpus();
    let cpu_percent = if cpus.is_empty() {
        0.0
    } else {
        let mean = cpus.iter().map(|cpu| f64::from(cpu.usage())).sum::<f64>() / cpus.len() as f64;
        if mean.is_finite() {
            mean.clamp(0.0, 100.0)
        } else {
            0.0
        }
    };

    sampler.system.refresh_memory();
    let ram_used = sampler.system.used_memory();
    let ram_total = sampler.system.total_memory();

    let disks = Disks::new_with_refreshed_list()
        .map_err(|caught| error(StatusCode::INTERNAL_SERVER_ERROR, caught.to_string()))?;
    let working_dir = std::env::current_dir().ok();
    let disk = (&disks)
        .into_iter()
        .filter(|disk| disk.total_space() > 0)
        .max_by_key(|disk| {
            let on_working_dir = working_dir
                .as_ref()
                .is_some_and(|dir| holds(disk.mount_point(), dir));
            (on_working_dir, disk.total_space())
        });
    let (disk_used, disk_total) = match disk {
        Some(disk) => (
            disk.total_space().saturating_sub(disk.available_space()),
            disk.total_space(),
        ),
        None => (0, 0),
    };

    // The rate is the change of the cumulative counters since the previous poll.
    sampler.networks.refresh(true);
    let (now_received, now_transmitted) = totals(&sampler.networks);
    let seconds = sampler.last_sample.elapsed().as_secs_f64().max(0.001);
    let rate = |delta: u64| round1(delta as f64 / seconds);
    let net_rx = rate(now_received.saturating_sub(sampler.last_received));
    let net_tx = rate(now_transmitted.saturating_sub(sampler.last_transmitted));
    sampler.last_received = now_received;
    sampler.last_transmitted = now_transmitted;
    sampler.last_sample = Instant::now();

    Ok(Json(json!({
        "cpu_percent": round1(cpu_percent),
        "ram_used_bytes": ram_used,
        "ram_total_bytes": ram_total,
        "disk_used_bytes": disk_used,
        "disk_total_bytes": disk_total,
        "net_rx_bytes_per_sec": net_rx,
        "net_tx_bytes_per_sec": net_tx,
    })))
}

/// The cumulative bytes received and transmitted over every interface.
fn totals(networks: &Networks) -> (u64, u64) {
    networks.values().fold((0, 0), |(rx, tx), data| {
        (rx + data.total_received(), tx + data.total_transmitted())
    })
}

fn round1(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

/// True when `dir` is inside the folder `mount` (case-insensitive, because Windows paths are).
fn holds(mount: &Path, dir: &Path) -> bool {
    let mount = mount.to_string_lossy().to_lowercase();
    let dir = dir.to_string_lossy().to_lowercase();
    let Some(rest) = dir.strip_prefix(&mount) else {
        return false;
    };
    rest.is_empty() || rest.starts_with(['/', '\\'])
}

#[derive(Deserialize)]
struct FsQuery {
    path: Option<String>,
}

async fn fs_listing(Query(query): Query<FsQuery>) -> Result<Json<Value>, Response> {
    let path = match query.path {
        Some(path) => PathBuf::from(path),
        None => home_dir().map_err(|text| error(StatusCode::INTERNAL_SERVER_ERROR, text))?,
    };
    let metadata = std::fs::metadata(&path).map_err(|io_error| io_response(io_error, &path))?;
    if !metadata.is_dir() {
        return Err(error(StatusCode::BAD_REQUEST, "path is not a folder"));
    }
    let entries = std::fs::read_dir(&path).map_err(|io_error| io_response(io_error, &path))?;
    let mut dirs = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|io_error| io_response(io_error, &path))?;
        let metadata = entry
            .file_type()
            .map_err(|io_error| io_response(io_error, &entry.path()))?;
        if metadata.is_dir() {
            dirs.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    dirs.sort_by_key(|name| (name.to_lowercase(), name.clone()));
    let parent = path.parent().map(|parent| parent.to_path_buf());
    Ok(Json(json!({
        "path": path,
        "parent": parent,
        "dirs": dirs,
    })))
}

fn home_dir() -> Result<PathBuf, String> {
    #[cfg(windows)]
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
    #[cfg(not(windows))]
    let home = std::env::var_os("HOME");
    home.map(PathBuf::from)
        .ok_or_else(|| "home folder is not set".to_string())
}

async fn list_projects(State(state): State<AppState>) -> Result<Json<Value>, Response> {
    let projects = state.runtime.store().list_projects().map_err(map_store)?;
    let mut summaries = Vec::new();
    for project in projects {
        let mut running = false;
        let cards = project
            .cards
            .iter()
            .map(|card| {
                let status = state.runtime.status(&project.id, &card.id)?;
                if status.state == CardState::Running {
                    running = true;
                }
                Ok(json!({
                    "id": card.id,
                    "name": card.name,
                    "parent": card.parent,
                    "model": card.model,
                    "state": status.state,
                }))
            })
            .collect::<Result<Vec<_>, RuntimeError>>()
            .map_err(map_runtime)?;
        summaries.push(json!({
            "id": project.id,
            "name": project.name,
            "group": project.group,
            "running": running,
            "cards": cards,
        }));
    }
    Ok(Json(Value::Array(summaries)))
}

#[derive(Default, Deserialize)]
struct CreateProjectBody {
    #[serde(default)]
    name: String,
    group: Option<String>,
    working_dir: Option<PathBuf>,
    git: Option<bool>,
    remote: Option<String>,
}

async fn create_project(
    State(state): State<AppState>,
    body: Result<Json<CreateProjectBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Project>, Response> {
    let Json(body) = body.map_err(bad_json)?;
    if body.name.is_empty() {
        return Err(error(StatusCode::BAD_REQUEST, "name is required"));
    }
    let mut project = state
        .runtime
        .store()
        .create_project(NewProject {
            name: body.name,
            group: body.group,
            working_dir: body.working_dir,
        })
        .map_err(map_store)?;
    let project_dir = state.runtime.store().project_dir(&project.id);
    if body.git.unwrap_or(true) && Git::available() {
        run_git(project_dir.clone(), move |path| Git::new(path).init()).await?;
    }
    if let Some(remote) = body.remote {
        if Git::new(&project_dir).is_repo() {
            let remote_for_git = remote.clone();
            run_git(project_dir, move |path| {
                Git::new(path).set_remote(&remote_for_git)
            })
            .await?;
        }
        project.remote = Some(remote);
        state
            .runtime
            .store()
            .save_project(&project)
            .map_err(map_store)?;
    }
    Ok(Json(project))
}

fn prompt_key(value: &str) -> Result<PromptSectionKey, Response> {
    match value {
        "ask_first" => Ok(PromptSectionKey::AskFirst),
        "memory" => Ok(PromptSectionKey::Memory),
        "notes" => Ok(PromptSectionKey::Notes),
        "scripts" => Ok(PromptSectionKey::Scripts),
        "user_chat" => Ok(PromptSectionKey::UserChat),
        "tools" => Ok(PromptSectionKey::Tools),
        "safety" => Ok(PromptSectionKey::Safety),
        "worker_limits" => Ok(PromptSectionKey::WorkerLimits),
        "handoff" => Ok(PromptSectionKey::Handoff),
        "devices" => Ok(PromptSectionKey::Devices),
        "new_cards" => Ok(PromptSectionKey::NewCards),
        "user_chat_actions" => Ok(PromptSectionKey::UserChatActions),
        _ => Err(not_found(value)),
    }
}

fn prompt_section_json(section: PromptSection) -> Value {
    json!({
        "key": section.key.as_str(),
        "title": section.title,
        "help": section.help,
        "editable": section.editable,
        "placeholders": section.placeholders,
        "default_text": section.default_text,
        "global_text": section.global_text,
        "project_text": section.project_text,
        "source": match section.source {
            PromptSource::Default => "default",
            PromptSource::Global => "global",
            PromptSource::Project => "project",
        },
        "text": section.text,
    })
}

async fn get_prompts(State(state): State<AppState>) -> Result<Json<Value>, Response> {
    let sections = state
        .runtime
        .prompt_sections(None)
        .await
        .map_err(map_runtime)?;
    Ok(Json(json!({
        "sections": sections.into_iter().map(prompt_section_json).collect::<Vec<_>>()
    })))
}

async fn get_project_prompts(
    State(state): State<AppState>,
    AxumPath(project): AxumPath<String>,
) -> Result<Json<Value>, Response> {
    let sections = state
        .runtime
        .prompt_sections(Some(&project))
        .await
        .map_err(map_runtime)?;
    Ok(Json(json!({
        "sections": sections.into_iter().map(prompt_section_json).collect::<Vec<_>>()
    })))
}

#[derive(Deserialize)]
struct PromptTextBody {
    text: String,
}

async fn set_global_prompt(
    State(state): State<AppState>,
    AxumPath(key): AxumPath<String>,
    body: Result<Json<PromptTextBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Value>, Response> {
    let key = prompt_key(&key)?;
    let Json(body) = body.map_err(bad_json)?;
    state
        .runtime
        .set_prompt_section(None, key, &body.text)
        .await
        .map(prompt_section_json)
        .map(Json)
        .map_err(map_runtime)
}

async fn reset_global_prompt(
    State(state): State<AppState>,
    AxumPath(key): AxumPath<String>,
) -> Result<Json<Value>, Response> {
    let key = prompt_key(&key)?;
    state
        .runtime
        .reset_prompt_section(None, key)
        .await
        .map(prompt_section_json)
        .map(Json)
        .map_err(map_runtime)
}

async fn set_project_prompt(
    State(state): State<AppState>,
    AxumPath((project, key)): AxumPath<(String, String)>,
    body: Result<Json<PromptTextBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Value>, Response> {
    let key = prompt_key(&key)?;
    let Json(body) = body.map_err(bad_json)?;
    state
        .runtime
        .set_prompt_section(Some(&project), key, &body.text)
        .await
        .map(prompt_section_json)
        .map(Json)
        .map_err(map_runtime)
}

async fn reset_project_prompt(
    State(state): State<AppState>,
    AxumPath((project, key)): AxumPath<(String, String)>,
) -> Result<Json<Value>, Response> {
    let key = prompt_key(&key)?;
    state
        .runtime
        .reset_prompt_section(Some(&project), key)
        .await
        .map(prompt_section_json)
        .map(Json)
        .map_err(map_runtime)
}

async fn project_detail(
    State(state): State<AppState>,
    AxumPath(project): AxumPath<String>,
) -> Result<Json<Value>, Response> {
    let project = state
        .runtime
        .store()
        .load_project(&project)
        .map_err(map_store)?;
    let status = project
        .cards
        .iter()
        .map(|card| {
            state
                .runtime
                .status(&project.id, &card.id)
                .map(|status| (card.id.clone(), status))
        })
        .collect::<Result<HashMap<_, _>, _>>()
        .map_err(map_runtime)?;
    Ok(Json(json!({
        "project": project,
        "status": status,
        "assignments": state.runtime.assignments(&project.id),
    })))
}

#[derive(Default)]
enum PatchField<T> {
    #[default]
    Missing,
    Present(T),
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for PatchField<T> {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        T::deserialize(deserializer).map(PatchField::Present)
    }
}

#[derive(Deserialize, Default)]
struct UpdateProjectBody {
    #[serde(default)]
    name: PatchField<String>,
    #[serde(default)]
    group: PatchField<Option<String>>,
    #[serde(default)]
    working_dir: PatchField<Option<PathBuf>>,
    #[serde(default)]
    remote: PatchField<Option<String>>,
    #[serde(default)]
    lead_can_add_cards: PatchField<bool>,
    #[serde(default)]
    limits: PatchField<Limits>,
}

async fn update_project(
    State(state): State<AppState>,
    AxumPath(project_id): AxumPath<String>,
    body: Result<Json<UpdateProjectBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Project>, Response> {
    let Json(body) = body.map_err(bad_json)?;
    let mut project = state
        .runtime
        .store()
        .load_project(&project_id)
        .map_err(map_store)?;
    if let PatchField::Present(value) = body.name {
        if value.trim().is_empty() {
            return Err(error(StatusCode::BAD_REQUEST, "name is required"));
        }
        project.name = value;
    }
    if let PatchField::Present(value) = body.group {
        project.group = value;
    }
    if let PatchField::Present(value) = body.working_dir {
        project.working_dir = value;
    }
    if let PatchField::Present(value) = body.lead_can_add_cards {
        project.lead_can_add_cards = value;
    }
    if let PatchField::Present(value) = body.limits {
        project.limits = value;
    }
    if let PatchField::Present(remote) = body.remote {
        if let Some(remote_value) = &remote {
            let dir = state.runtime.store().project_dir(&project_id);
            if Git::new(&dir).is_repo() {
                let remote_value = remote_value.clone();
                run_git(dir, move |path| Git::new(path).set_remote(&remote_value)).await?;
            }
        }
        project.remote = remote;
    }
    state
        .runtime
        .store()
        .save_project(&project)
        .map_err(map_store)?;
    Ok(Json(project))
}

/// Deletes a whole project. Loading first keeps an unknown project a 404 before
/// anything is touched. A User Chat turn can be between starting and registering,
/// so the route aborts registered turns and waits for every in-flight turn
/// handler to finish, then stops every card and the store removes the project
/// folder. The working folder, wherever it is, is never touched. This is
/// irreversible; the page confirms with the project ID typed out.
async fn delete_project(
    State(state): State<AppState>,
    AxumPath(project): AxumPath<String>,
) -> Result<StatusCode, Response> {
    state
        .runtime
        .store()
        .load_project(&project)
        .map_err(map_store)?;
    let deadline = Instant::now() + Duration::from_secs(20);
    while state.runtime.chat_turns_in_flight(&project) > 0 {
        state.runtime.abort_project_chats(&project);
        if Instant::now() >= deadline {
            return Err(error(
                StatusCode::CONFLICT,
                "the project has a User Chat turn that will not stop",
            ));
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    state.runtime.stop_project(&project).await;
    state
        .runtime
        .store()
        .delete_project(&project)
        .map_err(map_store)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, Default)]
struct DeviceBody {
    #[serde(default)]
    host: String,
    #[serde(default)]
    os: String,
    engine_command: Option<Vec<String>>,
}

async fn put_device(
    State(state): State<AppState>,
    AxumPath((project_id, device_id)): AxumPath<(String, String)>,
    body: Result<Json<DeviceBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Project>, Response> {
    let Json(body) = body.map_err(bad_json)?;
    if device_id.is_empty()
        || device_id == "local"
        || !device_id
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
    {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "a device name may use only letters, digits, - and _, and cannot be local",
        ));
    }
    if body.host.is_empty() || body.host.starts_with('-') {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "the SSH host cannot be empty or start with -",
        ));
    }
    if body.os != "linux" && body.os != "windows" {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "the system must be linux or windows",
        ));
    }
    let mut project = state
        .runtime
        .store()
        .load_project(&project_id)
        .map_err(map_store)?;
    let device = Device {
        id: device_id.clone(),
        host: body.host,
        os: body.os,
        engine_command: body.engine_command,
    };
    if let Some(saved) = project
        .devices
        .iter_mut()
        .find(|saved| saved.id == device_id)
    {
        *saved = device;
    } else {
        project.devices.push(device);
    }
    state
        .runtime
        .store()
        .save_project(&project)
        .map_err(map_store)?;
    Ok(Json(project))
}

async fn delete_device(
    State(state): State<AppState>,
    AxumPath((project_id, device_id)): AxumPath<(String, String)>,
) -> Result<StatusCode, Response> {
    let mut project = state
        .runtime
        .store()
        .load_project(&project_id)
        .map_err(map_store)?;
    let Some(index) = project
        .devices
        .iter()
        .position(|device| device.id == device_id)
    else {
        return Err(not_found(&device_id));
    };
    if project.cards.iter().any(|card| card.device == device_id) {
        return Err(error(
            StatusCode::CONFLICT,
            "the device is still used by a card",
        ));
    }
    project.devices.remove(index);
    state
        .runtime
        .store()
        .save_project(&project)
        .map_err(map_store)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn check_device(
    State(state): State<AppState>,
    AxumPath((project, device)): AxumPath<(String, String)>,
) -> Result<Json<Value>, Response> {
    let check = state
        .runtime
        .check_device(&project, &device)
        .await
        .map_err(map_runtime)?;
    Ok(Json(
        serde_json::to_value(check).expect("device check serializes"),
    ))
}

async fn reset_project_status(
    State(state): State<AppState>,
    AxumPath(project): AxumPath<String>,
) -> Result<Json<Value>, Response> {
    let cards = state
        .runtime
        .reset_project_status(&project)
        .await
        .map_err(map_runtime)?;
    Ok(Json(json!({ "ok": true, "cards": cards })))
}

async fn reset_project_chats(
    State(state): State<AppState>,
    AxumPath(project): AxumPath<String>,
) -> Result<Json<Value>, Response> {
    let cards = state
        .runtime
        .reset_project_chats(&project)
        .await
        .map_err(map_runtime)?;
    Ok(Json(json!({ "ok": true, "cards": cards })))
}

#[derive(Deserialize)]
struct CreateCardBody {
    #[serde(default)]
    name: String,
    model: Option<String>,
    tools: Option<Vec<String>>,
    thinking: Option<String>,
    parent: Option<String>,
    device: Option<String>,
}

async fn create_card(
    State(state): State<AppState>,
    AxumPath(project): AxumPath<String>,
    body: Result<Json<CreateCardBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Card>, Response> {
    let Json(body) = body.map_err(bad_json)?;
    if body.name.is_empty() {
        return Err(error(StatusCode::BAD_REQUEST, "name is required"));
    }
    if let Some(level) = &body.thinking {
        if !is_thinking_level(level) {
            return Err(error(
                StatusCode::BAD_REQUEST,
                format!("unknown thinking level: {level}"),
            ));
        }
    }
    if let Some(device) = &body.device {
        require_device(&state, &project, device)?;
    }
    let card = state
        .runtime
        .store()
        .add_card(
            &project,
            NewCard {
                name: body.name,
                kind: CardKind::Ai,
                model: body.model,
                tools: body.tools,
                thinking: body.thinking,
                parent: body.parent,
                created_by: "human".to_string(),
            },
        )
        .map_err(map_store)?;
    let mut card = card;
    if let Some(device) = body.device {
        card.device = device;
        state
            .runtime
            .store()
            .update_card(&project, card.clone())
            .map_err(map_store)?;
    }
    Ok(Json(card))
}

#[derive(Default, Deserialize)]
struct UpdateCardBody {
    #[serde(default)]
    kind: PatchField<CardKind>,
    #[serde(default)]
    name: PatchField<String>,
    #[serde(default)]
    model: PatchField<Option<String>>,
    #[serde(default)]
    tools: PatchField<Option<Vec<String>>>,
    #[serde(default)]
    parent: PatchField<Option<String>>,
    #[serde(default)]
    working_dir: PatchField<Option<PathBuf>>,
    #[serde(default)]
    device: PatchField<String>,
    #[serde(default)]
    replace_system_prompt: PatchField<bool>,
}

async fn update_card(
    State(state): State<AppState>,
    AxumPath((project, card_id)): AxumPath<(String, String)>,
    body: Result<Json<UpdateCardBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Card>, Response> {
    let Json(body) = body.map_err(bad_json)?;
    let saved = state
        .runtime
        .store()
        .load_project(&project)
        .map_err(map_store)?;
    let mut card = saved
        .cards
        .into_iter()
        .find(|card| card.id == card_id)
        .ok_or_else(|| not_found(&card_id))?;
    if matches!(body.kind, PatchField::Present(value) if value != card.kind) {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "a card's kind cannot be changed",
        ));
    }
    if card.kind == CardKind::Runner && matches!(body.replace_system_prompt, PatchField::Present(_))
    {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "runner cards have no engine prompt",
        ));
    }
    if let PatchField::Present(value) = body.name {
        if value.trim().is_empty() {
            return Err(error(StatusCode::BAD_REQUEST, "name is required"));
        }
        card.name = value;
    }
    if let PatchField::Present(value) = body.model {
        card.model = value;
    }
    if let PatchField::Present(value) = body.tools {
        card.tools = value;
    }
    if let PatchField::Present(value) = body.parent {
        if let Some(parent) = &value {
            if !state
                .runtime
                .store()
                .load_project(&project)
                .map_err(map_store)?
                .cards
                .iter()
                .any(|candidate| candidate.id == *parent)
            {
                return Err(not_found(parent));
            }
        }
        card.parent = value;
    }
    if let PatchField::Present(value) = body.working_dir {
        card.working_dir = value;
    }
    if let PatchField::Present(value) = body.device {
        require_device(&state, &project, &value)?;
        if card.device != value {
            if let Some(task_runtime) = state.runtime.task_runtime() {
                task_runtime
                    .set_card_device(&project, &card.id, &value)
                    .await
                    .map_err(map_runtime)?;
            } else {
                let _ = state.runtime.stop_card(&project, &card.id).await;
            }
        }
        card.device = value;
    }
    state
        .runtime
        .store()
        .update_card(&project, card.clone())
        .map_err(map_store)?;
    Ok(Json(card))
}

fn require_device(state: &AppState, project: &str, device: &str) -> Result<(), Response> {
    if device == "local" {
        return Ok(());
    }
    let saved = state
        .runtime
        .store()
        .load_project(project)
        .map_err(map_store)?;
    if saved.devices.iter().any(|saved| saved.id == device) {
        Ok(())
    } else {
        Err(not_found(device))
    }
}

async fn remove_card(
    State(state): State<AppState>,
    AxumPath((project, card)): AxumPath<(String, String)>,
) -> Result<StatusCode, Response> {
    if let Some(task_runtime) = state.runtime.task_runtime() {
        task_runtime.remove_card(&project, &card).await.map_err(
            |runtime_error| match runtime_error {
                RuntimeError::Invalid(message) => error(StatusCode::CONFLICT, message),
                other => map_runtime(other),
            },
        )?;
    } else {
        state
            .runtime
            .store()
            .remove_card(&project, &card)
            .map_err(map_store)?;
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn start_card(
    State(state): State<AppState>,
    AxumPath((project, card)): AxumPath<(String, String)>,
) -> Result<Json<Value>, Response> {
    state
        .runtime
        .start_card(&project, &card)
        .await
        .map_err(map_runtime)?;
    status_json(state, project, card).await
}

async fn stop_card(
    State(state): State<AppState>,
    AxumPath((project, card)): AxumPath<(String, String)>,
) -> Result<Json<Value>, Response> {
    state
        .runtime
        .stop_card(&project, &card)
        .await
        .map_err(map_runtime)?;
    status_json(state, project, card).await
}

async fn abort_card(
    State(state): State<AppState>,
    AxumPath((project, card)): AxumPath<(String, String)>,
) -> Result<Json<Value>, Response> {
    state
        .runtime
        .abort(&project, &card)
        .await
        .map_err(map_runtime)?;
    status_json(state, project, card).await
}

async fn new_session(
    State(state): State<AppState>,
    AxumPath((project, card)): AxumPath<(String, String)>,
) -> Result<Json<Value>, Response> {
    state
        .runtime
        .new_session(&project, &card)
        .await
        .map_err(map_runtime)?;
    status_json(state, project, card).await
}

async fn status_json(
    state: AppState,
    project: String,
    card: String,
) -> Result<Json<Value>, Response> {
    let status = state.runtime.status(&project, &card).map_err(map_runtime)?;
    Ok(Json(
        serde_json::to_value(status).expect("status serializes"),
    ))
}

#[derive(Deserialize)]
struct TextBody {
    #[serde(default)]
    text: String,
}

async fn send_message(
    State(state): State<AppState>,
    AxumPath((project, card)): AxumPath<(String, String)>,
    body: Result<Json<TextBody>, axum::extract::rejection::JsonRejection>,
) -> Result<StatusCode, Response> {
    let Json(body) = body.map_err(bad_json)?;
    if body.text.is_empty() {
        return Err(error(StatusCode::BAD_REQUEST, "text is required"));
    }
    state
        .runtime
        .send(&project, &card, &body.text)
        .await
        .map_err(map_runtime)?;
    Ok(StatusCode::ACCEPTED)
}

async fn card_status(
    State(state): State<AppState>,
    AxumPath((project, card)): AxumPath<(String, String)>,
) -> Result<Json<Value>, Response> {
    status_json(state, project, card).await
}

#[derive(Deserialize, Default)]
struct EventsQuery {
    since: Option<u64>,
    include_deltas: Option<bool>,
    limit: Option<usize>,
}

async fn card_events(
    State(state): State<AppState>,
    AxumPath((project, card)): AxumPath<(String, String)>,
    Query(query): Query<EventsQuery>,
) -> Result<Json<Value>, Response> {
    let mut events = state
        .runtime
        .store()
        .read_events(&project, &card, query.since.unwrap_or(0))
        .map_err(map_store)?;
    if !query.include_deltas.unwrap_or(true) {
        events.retain(|stored| {
            !matches!(
                stored.event.get("type").and_then(Value::as_str),
                Some("thinking_delta" | "text_delta")
            )
        });
    }
    if let Some(limit) = query.limit {
        if events.len() > limit {
            events = events.split_off(events.len() - limit);
        }
    }
    Ok(Json(
        serde_json::to_value(events).expect("events serialize"),
    ))
}

fn card_file_kind(name: &str) -> Option<CardFile> {
    match name {
        "prompt" => Some(CardFile::Prompt),
        "notes" => Some(CardFile::Notes),
        "notes-detail" => Some(CardFile::NotesDetail),
        "plan" => Some(CardFile::Plan),
        _ => None,
    }
}

async fn card_file(
    State(state): State<AppState>,
    AxumPath((project, card, name)): AxumPath<(String, String, String)>,
) -> Result<Json<Value>, Response> {
    let file = card_file_kind(&name).ok_or_else(|| not_found(&name))?;
    let text = state
        .runtime
        .card_file(&project, &card, file)
        .await
        .map_err(map_runtime)?;
    Ok(Json(json!({"text": text})))
}

async fn write_card_file(
    State(state): State<AppState>,
    AxumPath((project, card, name)): AxumPath<(String, String, String)>,
    body: Result<Json<TextBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Value>, Response> {
    if name != "prompt" {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "only the prompt can be written",
        ));
    }
    let Json(body) = body.map_err(bad_json)?;
    state
        .runtime
        .set_prompt(&project, &card, &body.text)
        .await
        .map_err(map_runtime)?;
    Ok(Json(json!({"text": body.text})))
}

async fn system_prompt(
    State(state): State<AppState>,
    AxumPath((project, card)): AxumPath<(String, String)>,
) -> Result<Json<Value>, Response> {
    let text = state
        .runtime
        .system_prompt(&project, &card)
        .await
        .map_err(map_runtime)?;
    Ok(Json(json!({"text": text})))
}

async fn card_plan(
    State(state): State<AppState>,
    AxumPath((project, card)): AxumPath<(String, String)>,
) -> Result<Json<Value>, Response> {
    let text = state
        .runtime
        .card_file(&project, &card, CardFile::Plan)
        .await
        .map_err(map_runtime)?;
    let items = aic_store::parse_plan(&text);
    Ok(Json(json!({"text": text, "items": items})))
}

async fn card_scripts(
    State(state): State<AppState>,
    AxumPath((project, card)): AxumPath<(String, String)>,
) -> Result<Json<Value>, Response> {
    let scripts = state
        .runtime
        .scripts(&project, &card)
        .await
        .map_err(map_runtime)?;
    Ok(Json(
        serde_json::to_value(scripts).expect("scripts serialize"),
    ))
}

async fn card_models(
    State(state): State<AppState>,
    AxumPath((project, card)): AxumPath<(String, String)>,
) -> Result<Json<Value>, Response> {
    let models = state
        .runtime
        .models(&project, &card)
        .await
        .map_err(map_runtime)?;
    Ok(Json(
        serde_json::to_value(models).expect("models serialize"),
    ))
}

#[derive(Deserialize, Default)]
struct ModelBody {
    #[serde(default)]
    provider: String,
    #[serde(default)]
    id: String,
}

async fn set_card_model(
    State(state): State<AppState>,
    AxumPath((project, card)): AxumPath<(String, String)>,
    body: Result<Json<ModelBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Value>, Response> {
    let Json(body) = body.map_err(bad_json)?;
    if body.provider.is_empty() || body.id.is_empty() {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "provider and id are required",
        ));
    }
    state
        .runtime
        .set_model(&project, &card, &body.provider, &body.id)
        .await
        .map_err(map_runtime)?;
    Ok(Json(json!({"ok": true})))
}

#[derive(Deserialize, Default)]
struct ThinkingBody {
    #[serde(default)]
    thinking: PatchField<Option<String>>,
}

async fn set_card_thinking(
    State(state): State<AppState>,
    AxumPath((project, card)): AxumPath<(String, String)>,
    body: Result<Json<ThinkingBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Value>, Response> {
    let Json(body) = body.map_err(bad_json)?;
    let thinking = match body.thinking {
        PatchField::Present(value) => value,
        PatchField::Missing => return Err(error(StatusCode::BAD_REQUEST, "thinking is required")),
    };
    if let Some(level) = &thinking {
        if !is_thinking_level(level) {
            return Err(error(
                StatusCode::BAD_REQUEST,
                format!("unknown thinking level: {level}"),
            ));
        }
    }
    state
        .runtime
        .set_thinking(&project, &card, thinking)
        .await
        .map_err(map_runtime)?;
    Ok(Json(json!({"ok": true})))
}

fn status_value(status: aic_vcs::GitStatus) -> Value {
    let changed = status
        .changed
        .into_iter()
        .map(|file| json!({"path": file.path, "state": file.state}))
        .collect::<Vec<_>>();
    json!({
        "available": Git::available(),
        "is_repo": status.is_repo,
        "branch": status.branch,
        "remote": status.remote,
        "changed": changed,
        "ahead": status.ahead,
        "behind": status.behind,
    })
}

async fn git_status(
    State(state): State<AppState>,
    AxumPath(project): AxumPath<String>,
) -> Result<Json<Value>, Response> {
    state
        .runtime
        .store()
        .load_project(&project)
        .map_err(map_store)?;
    let dir = state.runtime.store().project_dir(&project);
    let status = run_git(dir, move |path| Git::new(path).status()).await?;
    Ok(Json(status_value(status)))
}

#[derive(Deserialize, Default)]
struct CommitBody {
    #[serde(default)]
    message: String,
}

async fn git_action(
    State(state): State<AppState>,
    AxumPath((project, action)): AxumPath<(String, String)>,
    body: Bytes,
) -> Result<Json<Value>, Response> {
    let outcome = git_action_inner(state.clone(), project.clone(), action.clone(), body).await;
    if state.runtime.debug().enabled() {
        match outcome {
            Ok(value) => {
                state.runtime.debug().log(
                    Entry::new(Level::Info, "git.action", "git action completed")
                        .project(&project)
                        .data(json!({"action": action})),
                );
                Ok(value)
            }
            Err(response) => {
                let (response, error) = response_with_error(response).await;
                state.runtime.debug().log(
                    Entry::new(Level::Warn, "git.action", "git action failed")
                        .project(&project)
                        .data(json!({"action": action, "error": error.unwrap_or_else(|| "git action failed".to_string())})),
                );
                Err(response)
            }
        }
    } else {
        outcome
    }
}

async fn git_action_inner(
    state: AppState,
    project: String,
    action: String,
    body: Bytes,
) -> Result<Json<Value>, Response> {
    state
        .runtime
        .store()
        .load_project(&project)
        .map_err(map_store)?;
    let dir = state.runtime.store().project_dir(&project);
    match action.as_str() {
        "init" => {
            run_git(dir.clone(), move |path| Git::new(path).init()).await?;
        }
        "commit" => {
            let body: CommitBody = serde_json::from_slice(&body)
                .map_err(|message| error(StatusCode::BAD_REQUEST, message.to_string()))?;
            if body.message.trim().is_empty() {
                return Err(error(StatusCode::BAD_REQUEST, "commit message is required"));
            }
            let warnings = match state.runtime.sync_remote_files(&project).await {
                Ok(_) => Vec::new(),
                Err(runtime_error) => vec![runtime_error.to_string()],
            };
            let message = body.message;
            let hash = run_git(dir.clone(), move |path| Git::new(path).commit(&message)).await?;
            return Ok(Json(json!({"hash": hash, "warnings": warnings})));
        }
        "push" => {
            run_git(dir.clone(), move |path| Git::new(path).push()).await?;
        }
        "fetch" => {
            run_git(dir.clone(), move |path| Git::new(path).fetch()).await?;
        }
        "pull" => {
            if state.runtime.any_running(&project) {
                return Err(error(
                    StatusCode::CONFLICT,
                    "cannot pull while a project card is running",
                ));
            }
            run_git(dir.clone(), move |path| Git::new(path).pull()).await?;
        }
        _ => return Err(not_found(&action)),
    }
    let status = run_git(dir, move |path| Git::new(path).status()).await?;
    Ok(Json(status_value(status)))
}

async fn run_git<T, F>(dir: PathBuf, operation: F) -> Result<T, Response>
where
    T: Send + 'static,
    F: FnOnce(PathBuf) -> Result<T, VcsError> + Send + 'static,
{
    tokio::task::spawn_blocking(move || operation(dir))
        .await
        .map_err(|_| error(StatusCode::INTERNAL_SERVER_ERROR, "git task failed"))?
        .map_err(map_vcs)
}

#[derive(Deserialize, Default)]
struct ImportBody {
    path: Option<PathBuf>,
    url: Option<String>,
    dest: Option<PathBuf>,
}

async fn import_project(
    State(state): State<AppState>,
    body: Result<Json<ImportBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Project>, Response> {
    let Json(body) = body.map_err(bad_json)?;
    match (body.path, body.url) {
        (Some(path), None) => import_local(state, path).await,
        (None, Some(url)) => import_url(state, url, body.dest).await,
        _ => Err(error(
            StatusCode::BAD_REQUEST,
            "provide exactly one of path or url",
        )),
    }
}

async fn import_local(state: AppState, source: PathBuf) -> Result<Json<Project>, Response> {
    if !source.exists() {
        return Err(error(StatusCode::NOT_FOUND, "path does not exist"));
    }
    if !source.is_dir() {
        return Err(error(StatusCode::BAD_REQUEST, "path is not a folder"));
    }
    if source.join("project.json").is_file() {
        let runtime = state.runtime.clone();
        let imported = tokio::task::spawn_blocking(move || runtime.store().import_project(&source))
            .await
            .map_err(|_| error(StatusCode::INTERNAL_SERVER_ERROR, "import task failed"))?
            .map_err(map_store)?;
        return Ok(Json(imported));
    }
    let name = source
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .ok_or_else(|| error(StatusCode::BAD_REQUEST, "folder has no name"))?;
    let project = state
        .runtime
        .store()
        .create_project(NewProject {
            name: name.clone(),
            group: Some(name),
            working_dir: Some(source),
        })
        .map_err(map_store)?;
    Ok(Json(project))
}

async fn import_url(
    state: AppState,
    url: String,
    requested_dest: Option<PathBuf>,
) -> Result<Json<Project>, Response> {
    static NEXT_IMPORT: AtomicU64 = AtomicU64::new(1);
    let name = repository_name(&url).ok_or_else(|| {
        error(
            StatusCode::BAD_REQUEST,
            "the git address has no project name",
        )
    })?;
    let root = state.runtime.store().root().to_path_buf();
    let temp = root.join(format!(
        ".import-{}-{}",
        std::process::id(),
        NEXT_IMPORT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::create_dir_all(&root);
    if temp.exists() {
        let _ = std::fs::remove_dir_all(&temp);
    }
    let temp_for_clone = temp.clone();
    let url_for_clone = url.clone();
    if let Err(response) = run_git(temp_for_clone, move |path| {
        Git::clone_into(&url_for_clone, &path).map(|_| ())
    })
    .await
    {
        let _ = std::fs::remove_dir_all(&temp);
        return Err(response);
    }

    if temp.join("project.json").is_file() {
        let bytes = std::fs::read(temp.join("project.json"))
            .map_err(|io_error| io_response(io_error, &temp.join("project.json")))?;
        let mut project: Project = serde_json::from_slice(&bytes)
            .map_err(|_| error(StatusCode::BAD_REQUEST, "invalid project.json"))?;
        project.remote = Some(url.clone());
        std::fs::write(
            temp.join("project.json"),
            serde_json::to_vec_pretty(&project)
                .map_err(|error| error.to_string())
                .map_err(|message| error(StatusCode::INTERNAL_SERVER_ERROR, message))?,
        )
        .map_err(|io_error| io_response(io_error, &temp.join("project.json")))?;
        let destination = state.runtime.store().project_dir(&project.id);
        if destination.exists() {
            let _ = std::fs::remove_dir_all(&temp);
            return Err(error(
                StatusCode::CONFLICT,
                "the project name is already taken",
            ));
        }
        std::fs::create_dir_all(destination.parent().unwrap_or(&root))
            .map_err(|io_error| io_response(io_error, &destination))?;
        std::fs::rename(&temp, &destination)
            .map_err(|io_error| io_response(io_error, &destination))?;
        return Ok(Json(project));
    }

    let destination = requested_dest.unwrap_or_else(|| root.join("repos").join(&name));
    if destination.exists() {
        let _ = std::fs::remove_dir_all(&temp);
        return Err(error(
            StatusCode::CONFLICT,
            "the destination already exists",
        ));
    }
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).map_err(|io_error| io_response(io_error, parent))?;
    }
    std::fs::rename(&temp, &destination).map_err(|io_error| io_response(io_error, &destination))?;
    let project = match state.runtime.store().create_project(NewProject {
        name: name.clone(),
        group: Some(name),
        working_dir: Some(destination.clone()),
    }) {
        Ok(mut project) => {
            project.remote = Some(url);
            match state.runtime.store().save_project(&project) {
                Ok(()) => project,
                Err(store_error) => {
                    let _ = std::fs::remove_dir_all(&destination);
                    return Err(map_store(store_error));
                }
            }
        }
        Err(store_error) => {
            let _ = std::fs::remove_dir_all(&destination);
            return Err(map_store(store_error));
        }
    };
    Ok(Json(project))
}

fn repository_name(url: &str) -> Option<String> {
    let without_query = url.split(['?', '#']).next().unwrap_or(url);
    let normalized = without_query.trim_end_matches(['/', '\\']);
    let last = normalized
        .rsplit(['/', '\\', ':'])
        .next()?
        .trim_end_matches(".git");
    (!last.is_empty()).then(|| last.to_string())
}

async fn websocket(State(state): State<AppState>, ws: WebSocketUpgrade) -> Response {
    let receiver = state.runtime.subscribe();
    let shutdown = state.shutdown.clone();
    let debug = state.runtime.debug().clone();
    ws.on_upgrade(move |socket| send_events(socket, receiver, shutdown, debug))
        .into_response()
}

async fn send_events(
    mut socket: WebSocket,
    mut receiver: broadcast::Receiver<crate::Envelope>,
    mut shutdown: watch::Receiver<bool>,
    debug: aic_debug::DebugLog,
) {
    debug.log(Entry::new(
        Level::Debug,
        "http.ws_open",
        "live event connection opened",
    ));
    send_event_stream(&mut socket, &mut receiver, &mut shutdown).await;
    debug.log(Entry::new(
        Level::Debug,
        "http.ws_close",
        "live event connection closed",
    ));
}

async fn send_event_stream(
    socket: &mut WebSocket,
    receiver: &mut broadcast::Receiver<crate::Envelope>,
    shutdown: &mut watch::Receiver<bool>,
) {
    loop {
        let result = tokio::select! {
            event = receiver.recv() => event.map(Some),
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow_and_update() {
                    return;
                }
                continue;
            }
            incoming = socket.next() => {
                match incoming {
                    Some(Ok(Message::Close(_))) | None => return,
                    Some(Ok(_)) => continue,
                    Some(Err(_)) => return,
                }
            }
        };
        match result {
            Ok(Some(envelope)) => {
                let Ok(text) = serde_json::to_string(&envelope) else {
                    continue;
                };
                if socket.send(Message::Text(text.into())).await.is_err() {
                    return;
                }
            }
            Ok(None) => return,
            Err(broadcast::error::RecvError::Lagged(_)) => continue,
            Err(broadcast::error::RecvError::Closed) => return,
        }
    }
}

async fn api_not_found() -> Response {
    not_found("route")
}

async fn not_found_page() -> Response {
    not_found("page")
}

async fn list_approvals(State(state): State<AppState>) -> Json<Value> {
    Json(json!({
        "mode": state.approvals.mode(),
        "items": state.approvals.list_pending(),
    }))
}

async fn get_approval_mode(State(state): State<AppState>) -> Json<Value> {
    Json(json!({ "mode": state.approvals.mode() }))
}

#[derive(Deserialize)]
struct ApprovalModeBody {
    mode: ApprovalMode,
}

async fn set_approval_mode(
    State(state): State<AppState>,
    body: Result<Json<ApprovalModeBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Value>, Response> {
    let Json(body) = body.map_err(bad_json)?;
    state.approvals.set_mode(body.mode);
    Ok(Json(json!({ "mode": state.approvals.mode() })))
}

async fn decide_approval(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<u64>,
    body: Result<Json<ApprovalDecision>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Value>, Response> {
    let Json(decision) = body.map_err(bad_json)?;
    match state.approvals.decide(id, decision) {
        Some(item) => Ok(Json(json!({ "ok": true, "item": item }))),
        None => Err(not_found(&format!("approval {id}"))),
    }
}

async fn project_memory(
    State(state): State<AppState>,
    AxumPath(project_id): AxumPath<String>,
) -> Result<Json<Value>, Response> {
    let project = state
        .runtime
        .store()
        .load_project(&project_id)
        .map_err(map_store)?;
    let path = state
        .runtime
        .store()
        .root()
        .join("projects")
        .join(&project.id)
        .join("memory.md");
    let text = match tokio::fs::read_to_string(&path).await {
        Ok(content) => content,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(err) => return Err(io_response(err, &path)),
    };
    Ok(Json(json!({ "text": text })))
}

#[derive(Deserialize)]
struct PromoteMemoryBody {
    text: String,
    #[serde(default)]
    source_card: Option<String>,
}

async fn promote_memory(
    State(state): State<AppState>,
    AxumPath(project_id): AxumPath<String>,
    body: Result<Json<PromoteMemoryBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Value>, Response> {
    let Json(body) = body.map_err(bad_json)?;
    if body.text.trim().is_empty() {
        return Err(error(StatusCode::BAD_REQUEST, "text cannot be empty"));
    }
    let project = state
        .runtime
        .store()
        .load_project(&project_id)
        .map_err(map_store)?;
    let dir = state
        .runtime
        .store()
        .root()
        .join("projects")
        .join(&project.id);
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|err| error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()))?;
    let path = dir.join("memory.md");
    let existing = tokio::fs::read_to_string(&path).await.unwrap_or_default();
    let label = body
        .source_card
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("note");
    let entry = format!("\n\n---\n**From `{label}`**\n\n{}\n", body.text.trim());
    let updated = format!("{existing}{entry}");
    tokio::fs::write(&path, updated.as_bytes())
        .await
        .map_err(|err| error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()))?;
    Ok(Json(json!({ "ok": true, "text": updated })))
}

fn resource_mime(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        Some("mp3") => "audio/mpeg",
        Some("wav") => "audio/wav",
        Some("ogg") => "audio/ogg",
        Some("mp4") => "video/mp4",
        Some("webm") => "video/webm",
        Some("pdf") => "application/pdf",
        Some("html") | Some("htm") => "text/html; charset=utf-8",
        Some("xlsx") => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        Some("xls") => "application/vnd.ms-excel",
        Some("csv") => "text/csv; charset=utf-8",
        Some("txt") | Some("md") | Some("log") => "text/plain; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        Some("xml") => "application/xml; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn media_kind(path: &Path) -> Option<&'static str> {
    match path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "svg") => Some("image"),
        Some("mp3" | "wav" | "ogg" | "m4a" | "flac") => Some("audio"),
        Some("mp4" | "webm" | "mov" | "mkv") => Some("video"),
        Some("pdf") => Some("pdf"),
        Some("html" | "htm") => Some("html"),
        Some("md" | "txt" | "json" | "csv" | "log" | "xml") => Some("text"),
        _ => None,
    }
}

#[derive(Deserialize)]
struct MediaDirQuery {
    dir: Option<String>,
}

async fn list_project_media(
    State(state): State<AppState>,
    AxumPath(project_id): AxumPath<String>,
    Query(query): Query<MediaDirQuery>,
) -> Result<Json<Value>, Response> {
    let project = state
        .runtime
        .store()
        .load_project(&project_id)
        .map_err(map_store)?;
    let dir = query
        .dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| project.media_dir.clone())
        .or_else(|| project.working_dir.clone())
        .unwrap_or_else(|| {
            state
                .runtime
                .store()
                .root()
                .join("projects")
                .join(&project.id)
                .join("work")
        });

    let mut entries = tokio::fs::read_dir(&dir)
        .await
        .map_err(|err| io_response(err, &dir))?;
    let mut items = Vec::new();
    while let Some(entry) = entries
        .next_entry()
        .await
        .map_err(|err| error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()))?
    {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(kind) = media_kind(&path) else {
            continue;
        };
        let size_bytes = entry.metadata().await.map(|m| m.len()).unwrap_or(0);
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string();
        items.push(json!({
            "name": name,
            "path": path.to_string_lossy(),
            "kind": kind,
            "size_bytes": size_bytes,
        }));
    }
    items.sort_by(|a, b| {
        a["name"]
            .as_str()
            .unwrap_or("")
            .to_ascii_lowercase()
            .cmp(&b["name"].as_str().unwrap_or("").to_ascii_lowercase())
    });
    Ok(Json(json!({
        "dir": dir.to_string_lossy(),
        "items": items,
    })))
}

#[derive(Deserialize)]
struct MediaDirBody {
    dir: Option<String>,
}

async fn set_project_media_dir(
    State(state): State<AppState>,
    AxumPath(project_id): AxumPath<String>,
    body: Result<Json<MediaDirBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Value>, Response> {
    let Json(body) = body.map_err(bad_json)?;
    let dir = body
        .dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let project = state
        .runtime
        .store()
        .set_media_dir(&project_id, dir)
        .map_err(map_store)?;
    Ok(Json(json!({
        "dir": project.media_dir.map(|p| p.to_string_lossy().into_owned()),
    })))
}

#[derive(Deserialize)]
struct MediaFileQuery {
    path: String,
}

async fn stream_project_media_file(
    State(state): State<AppState>,
    AxumPath(project_id): AxumPath<String>,
    Query(query): Query<MediaFileQuery>,
) -> Result<Response, Response> {
    let project = state
        .runtime
        .store()
        .load_project(&project_id)
        .map_err(map_store)?;
    let path = PathBuf::from(&query.path);
    if media_kind(&path).is_none() {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "unsupported media file type",
        ));
    }
    let allowed_roots: Vec<PathBuf> = [
        project.media_dir.clone(),
        project.working_dir.clone(),
        Some(
            state
                .runtime
                .store()
                .root()
                .join("projects")
                .join(&project.id)
                .join("work"),
        ),
    ]
    .into_iter()
    .flatten()
    .filter_map(|p| std::fs::canonicalize(p).ok())
    .collect();
    let canonical = std::fs::canonicalize(&path).map_err(|err| io_response(err, &path))?;
    if !allowed_roots.iter().any(|root| canonical.starts_with(root)) {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "media file is outside allowed project folders",
        ));
    }
    let bytes = tokio::fs::read(&canonical)
        .await
        .map_err(|err| io_response(err, &canonical))?;
    Ok((
        StatusCode::OK,
        [(header::CONTENT_TYPE, resource_mime(&canonical))],
        bytes,
    )
        .into_response())
}

#[derive(Deserialize)]
struct WriteMediaBody {
    name: String,
    content: String,
    dir: Option<String>,
}

async fn write_project_media_file(
    State(state): State<AppState>,
    AxumPath(project_id): AxumPath<String>,
    Json(body): Json<WriteMediaBody>,
) -> Result<Json<Value>, Response> {
    let project = state
        .runtime
        .store()
        .load_project(&project_id)
        .map_err(map_store)?;
    let safe_name = Path::new(&body.name)
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| error(StatusCode::BAD_REQUEST, "invalid file name"))?;
    let target_dir = body
        .dir
        .map(PathBuf::from)
        .or_else(|| project.media_dir.clone())
        .or_else(|| project.working_dir.clone())
        .unwrap_or_else(|| {
            state
                .runtime
                .store()
                .root()
                .join("projects")
                .join(&project.id)
                .join("work")
        });
    if media_kind(Path::new(safe_name)).is_none() {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "unsupported media file type",
        ));
    }
    tokio::fs::create_dir_all(&target_dir)
        .await
        .map_err(|err| io_response(err, &target_dir))?;
    let dest = target_dir.join(safe_name);
    tokio::fs::write(&dest, body.content.as_bytes())
        .await
        .map_err(|err| io_response(err, &dest))?;
    Ok(Json(json!({
        "name": safe_name,
        "path": dest.to_string_lossy(),
        "kind": media_kind(&dest),
        "size_bytes": body.content.len(),
    })))
}

async fn delete_project_media_file(
    State(state): State<AppState>,
    AxumPath(project_id): AxumPath<String>,
    Query(query): Query<MediaFileQuery>,
) -> Result<StatusCode, Response> {
    let project = state
        .runtime
        .store()
        .load_project(&project_id)
        .map_err(map_store)?;
    let path = PathBuf::from(&query.path);
    if media_kind(&path).is_none() {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "unsupported media file type",
        ));
    }
    let allowed_roots: Vec<PathBuf> = [
        project.media_dir.clone(),
        project.working_dir.clone(),
        Some(
            state
                .runtime
                .store()
                .root()
                .join("projects")
                .join(&project.id)
                .join("work"),
        ),
    ]
    .into_iter()
    .flatten()
    .filter_map(|p| std::fs::canonicalize(p).ok())
    .collect();
    let canonical = std::fs::canonicalize(&path).map_err(|err| io_response(err, &path))?;
    if !allowed_roots.iter().any(|root| canonical.starts_with(root)) {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "media file is outside allowed project folders",
        ));
    }
    tokio::fs::remove_file(&canonical)
        .await
        .map_err(|err| io_response(err, &canonical))?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct AttachmentBody {
    name: String,
    content_base64: String,
}

fn decode_base64_simple(input: &str) -> Result<Vec<u8>, String> {
    let clean: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if clean.len() % 4 != 0 {
        return Err("invalid base64 length".to_string());
    }
    let val = |b: u8| -> Result<u8, String> {
        match b {
            b'A'..=b'Z' => Ok(b - b'A'),
            b'a'..=b'z' => Ok(b - b'a' + 26),
            b'0'..=b'9' => Ok(b - b'0' + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err("invalid base64 character".to_string()),
        }
    };
    let mut out = Vec::with_capacity(clean.len() / 4 * 3);
    for chunk in clean.chunks_exact(4) {
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        out.push((a << 2) | (b >> 4));
        if chunk[2] != b'=' {
            let c = val(chunk[2])?;
            out.push((b << 4) | (c >> 2));
            if chunk[3] != b'=' {
                let d = val(chunk[3])?;
                out.push((c << 6) | d);
            }
        }
    }
    Ok(out)
}

const MAX_ATTACHMENT_BYTES: usize = 20 * 1024 * 1024;

async fn upload_card_attachment(
    State(state): State<AppState>,
    AxumPath((project_id, card_id)): AxumPath<(String, String)>,
    body: Result<Json<AttachmentBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Value>, Response> {
    let Json(body) = body.map_err(bad_json)?;
    let project = state
        .runtime
        .store()
        .load_project(&project_id)
        .map_err(map_store)?;
    if !project.cards.iter().any(|card| card.id == card_id) {
        return Err(not_found(&card_id));
    }
    let raw_name = Path::new(&body.name)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if raw_name.is_empty()
        || raw_name.contains("..")
        || raw_name.contains('/')
        || raw_name.contains('\\')
    {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "invalid attachment filename",
        ));
    }
    let bytes = decode_base64_simple(&body.content_base64)
        .map_err(|msg| error(StatusCode::BAD_REQUEST, msg))?;
    if bytes.len() > MAX_ATTACHMENT_BYTES {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "attachment exceeds 20 MB limit",
        ));
    }
    let root = project.working_dir.clone().unwrap_or_else(|| {
        state
            .runtime
            .store()
            .root()
            .join("projects")
            .join(&project.id)
            .join("work")
    });
    let dir = root.join("attachments");
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|err| error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()))?;
    let target = dir.join(&raw_name);
    tokio::fs::write(&target, &bytes)
        .await
        .map_err(|err| error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()))?;
    Ok(Json(json!({
        "name": raw_name,
        "path": target.to_string_lossy(),
        "mime": resource_mime(&target),
        "size_bytes": bytes.len(),
    })))
}

async fn project_resource(
    State(state): State<AppState>,
    AxumPath((project_id, rel_path)): AxumPath<(String, String)>,
) -> Result<Response, Response> {
    let rel = Path::new(&rel_path);
    if rel.is_absolute()
        || rel.components().any(|part| {
            matches!(
                part,
                std::path::Component::ParentDir | std::path::Component::Prefix(_)
            )
        })
    {
        return Err(error(StatusCode::BAD_REQUEST, "invalid resource path"));
    }
    let project = state
        .runtime
        .store()
        .load_project(&project_id)
        .map_err(map_store)?;
    let root = project.working_dir.clone().unwrap_or_else(|| {
        state
            .runtime
            .store()
            .root()
            .join("projects")
            .join(&project.id)
            .join("work")
    });
    let full = root.join(rel);
    let bytes = tokio::fs::read(&full)
        .await
        .map_err(|err| io_response(err, &full))?;
    Ok((
        StatusCode::OK,
        [(header::CONTENT_TYPE, resource_mime(&full))],
        bytes,
    )
        .into_response())
}

#[derive(Deserialize)]
struct CloneTemplateBody {
    name: String,
}

async fn clone_template(
    State(state): State<AppState>,
    AxumPath(project_id): AxumPath<String>,
    body: Result<Json<CloneTemplateBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Value>, Response> {
    let Json(body) = body.map_err(bad_json)?;
    let cloned = state
        .runtime
        .store()
        .clone_project_template(&project_id, &body.name)
        .map_err(map_store)?;
    Ok(Json(serde_json::to_value(cloned).unwrap_or_default()))
}

async fn set_card_position(
    State(state): State<AppState>,
    AxumPath((project_id, card_id)): AxumPath<(String, String)>,
    body: Result<Json<aic_store::CardPosition>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Value>, Response> {
    let Json(position) = body.map_err(bad_json)?;
    let card = state
        .runtime
        .store()
        .set_card_position(&project_id, &card_id, position)
        .map_err(map_store)?;
    Ok(Json(serde_json::to_value(card).unwrap_or_default()))
}

async fn list_project_chats(
    State(state): State<AppState>,
    AxumPath(project_id): AxumPath<String>,
) -> Result<Json<Value>, Response> {
    let chats = state
        .runtime
        .store()
        .list_project_chats(&project_id)
        .map_err(map_store)?;
    Ok(Json(serde_json::to_value(chats).unwrap_or_default()))
}

#[derive(Deserialize)]
struct CreateProjectChatBody {
    #[serde(default)]
    title: Option<String>,
}

async fn create_project_chat(
    State(state): State<AppState>,
    AxumPath(project_id): AxumPath<String>,
    body: Result<Json<CreateProjectChatBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Value>, Response> {
    let title = match body {
        Ok(Json(b)) => b.title,
        Err(_) => None,
    };
    let chat = state
        .runtime
        .store()
        .create_project_chat(&project_id, title.as_deref())
        .map_err(map_store)?;
    Ok(Json(serde_json::to_value(chat).unwrap_or_default()))
}

#[derive(Deserialize, Default)]
struct ProjectChatQuery {
    limit: Option<usize>,
    after_ms: Option<u64>,
    include_thinking: Option<bool>,
}

async fn get_project_chat(
    State(state): State<AppState>,
    AxumPath((project_id, chat_id)): AxumPath<(String, String)>,
    Query(query): Query<ProjectChatQuery>,
) -> Result<Json<Value>, Response> {
    let mut chat = state
        .runtime
        .store()
        .load_project_chat(&project_id, &chat_id)
        .map_err(map_store)?;
    if let Some(after_ms) = query.after_ms {
        chat.messages.retain(|m| m.at_ms > after_ms);
    }
    if let Some(limit) = query.limit {
        if chat.messages.len() > limit {
            chat.messages = chat.messages.split_off(chat.messages.len() - limit);
        }
    }
    if !query.include_thinking.unwrap_or(true) {
        for msg in &mut chat.messages {
            msg.thinking = None;
        }
    }
    Ok(Json(serde_json::to_value(chat).unwrap_or_default()))
}

#[derive(Deserialize)]
struct RenameProjectChatBody {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    model: Option<Option<String>>,
    #[serde(default)]
    thinking: Option<Option<String>>,
}

async fn rename_project_chat(
    State(state): State<AppState>,
    AxumPath((project_id, chat_id)): AxumPath<(String, String)>,
    body: Result<Json<RenameProjectChatBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Value>, Response> {
    let Json(body) = body.map_err(bad_json)?;
    let mut chat = state
        .runtime
        .store()
        .load_project_chat(&project_id, &chat_id)
        .map_err(map_store)?;
    if let Some(title) = body.title {
        chat = state
            .runtime
            .store()
            .rename_project_chat(&project_id, &chat_id, &title)
            .map_err(map_store)?;
    }
    if let Some(model) = body.model {
        chat = state
            .runtime
            .store()
            .set_project_chat_model(&project_id, &chat_id, model)
            .map_err(map_store)?;
    }
    if let Some(thinking) = body.thinking {
        chat = state
            .runtime
            .store()
            .set_project_chat_thinking(&project_id, &chat_id, thinking)
            .map_err(map_store)?;
    }
    Ok(Json(serde_json::to_value(chat).unwrap_or_default()))
}

async fn build_project_context_snapshot(
    state: &AppState,
    project_id: &str,
) -> Result<Value, Response> {
    const SNAPSHOT_LIMIT: usize = 48 * 1024;
    let project = state
        .runtime
        .store()
        .load_project(project_id)
        .map_err(map_store)?;
    let system_prompt = state
        .runtime
        .user_chat_prompt(project_id)
        .await
        .map_err(map_runtime)?;
    let mut cards = Vec::new();
    for card in &project.cards {
        let st = state.runtime.status(project_id, &card.id).ok();
        let prompt = state
            .runtime
            .card_file(project_id, &card.id, aic_store::CardFile::Prompt)
            .await
            .unwrap_or_default();
        let plan = state
            .runtime
            .card_file(project_id, &card.id, aic_store::CardFile::Plan)
            .await
            .unwrap_or_default();
        cards.push(json!({
            "id": card.id,
            "name": card.name,
            "parent": card.parent,
            "model": card.model,
            "state": st.as_ref().map(|s| format!("{:?}", s.state).to_ascii_lowercase()).unwrap_or_else(|| "stopped".to_string()),
            "last_error": st.as_ref().and_then(|s| s.last_error.clone()),
            "last_error_shortened": false,
            "prompt": prompt.trim(),
            "prompt_shortened": false,
            "plan": plan.trim(),
            "plan_shortened": false,
        }));
    }
    let memory_path = state
        .runtime
        .store()
        .project_dir(project_id)
        .join("memory.md");
    let memory = tokio::fs::read_to_string(&memory_path)
        .await
        .unwrap_or_default();
    let mut snapshot = json!({
        "project": project.id,
        "name": project.name,
        "cards": cards,
        "memory": memory.trim(),
        "memory_shortened": false,
    });
    shorten_snapshot_card_field(&mut snapshot, "prompt", "prompt_shortened", SNAPSHOT_LIMIT);
    shorten_snapshot_card_field(&mut snapshot, "plan", "plan_shortened", SNAPSHOT_LIMIT);
    shorten_snapshot_field(&mut snapshot, "memory", "memory_shortened", SNAPSHOT_LIMIT);
    shorten_snapshot_card_field(
        &mut snapshot,
        "last_error",
        "last_error_shortened",
        SNAPSHOT_LIMIT,
    );

    if json_size(&snapshot) > SNAPSHOT_LIMIT {
        let card_count = snapshot["cards"].as_array().map(Vec::len).unwrap_or(0);
        let mut omitted = 0usize;
        for index in (0..card_count).rev() {
            if json_size(&snapshot) <= SNAPSHOT_LIMIT {
                break;
            }
            let Some(cards) = snapshot["cards"].as_array_mut() else {
                break;
            };
            let Some(card) = cards.get_mut(index).and_then(Value::as_object_mut) else {
                continue;
            };
            *card = [
                ("id".to_string(), card["id"].clone()),
                ("name".to_string(), card["name"].clone()),
                ("state".to_string(), card["state"].clone()),
            ]
            .into_iter()
            .collect();
            omitted += 1;
            snapshot["cards_without_detail"] = json!(omitted);
        }
    }
    if json_size(&snapshot) > SNAPSHOT_LIMIT {
        return Err(error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "project snapshot cannot fit in 48 KiB",
        ));
    }

    Ok(json!({
        "system_prompt": system_prompt,
        "snapshot": snapshot
    }))
}

fn json_size(value: &Value) -> usize {
    serde_json::to_vec(value).map_or(usize::MAX, |bytes| bytes.len())
}

fn shorten_snapshot_card_field(snapshot: &mut Value, field: &str, marker: &str, limit: usize) {
    loop {
        if json_size(snapshot) <= limit {
            return;
        }
        let Some((index, text)) = snapshot["cards"].as_array().and_then(|cards| {
            cards
                .iter()
                .enumerate()
                .filter_map(|(index, card)| {
                    card.get(field)
                        .and_then(Value::as_str)
                        .map(|text| (index, text))
                })
                .filter(|(_, text)| *text != "[shortened]")
                .max_by_key(|(_, text)| text.len())
        }) else {
            return;
        };
        let shortened = shortened_text(text);
        if shortened == text {
            return;
        }
        let Some(card) = snapshot["cards"][index].as_object_mut() else {
            return;
        };
        card.insert(field.to_string(), json!(shortened));
        card.insert(marker.to_string(), json!(true));
    }
}

fn shorten_snapshot_field(snapshot: &mut Value, field: &str, marker: &str, limit: usize) {
    loop {
        if json_size(snapshot) <= limit {
            return;
        }
        let Some(text) = snapshot.get(field).and_then(Value::as_str) else {
            return;
        };
        if text == "[shortened]" {
            return;
        }
        let shortened = shortened_text(text);
        if shortened == text {
            return;
        }
        snapshot[field] = json!(shortened);
        snapshot[marker] = json!(true);
    }
}

fn shortened_text(text: &str) -> String {
    const MARKER: &str = "[shortened]";
    if text == MARKER {
        return text.to_string();
    }
    let target = (text.len() / 2).min(text.len());
    if target <= MARKER.len() {
        MARKER.to_string()
    } else {
        let mut end = target.saturating_sub(MARKER.len());
        while end > 0 && !text.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}{}", &text[..end], MARKER)
    }
}

async fn get_project_chat_context(
    State(state): State<AppState>,
    AxumPath((project_id, chat_id)): AxumPath<(String, String)>,
) -> Result<Json<Value>, Response> {
    let _ = state
        .runtime
        .store()
        .load_project_chat(&project_id, &chat_id)
        .map_err(map_store)?;
    Ok(Json(
        build_project_context_snapshot(&state, &project_id).await?,
    ))
}

async fn delete_project_chat(
    State(state): State<AppState>,
    AxumPath((project_id, chat_id)): AxumPath<(String, String)>,
) -> Result<StatusCode, Response> {
    state
        .runtime
        .store()
        .delete_project_chat(&project_id, &chat_id)
        .map_err(map_store)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct ProjectChatMessageBody {
    text: String,
    #[serde(default)]
    retry: bool,
}

async fn abort_project_chat(
    State(state): State<AppState>,
    AxumPath((project_id, chat_id)): AxumPath<(String, String)>,
) -> Result<Json<Value>, Response> {
    let _ = state
        .runtime
        .store()
        .load_project_chat(&project_id, &chat_id)
        .map_err(map_store)?;
    let aborted = state.runtime.abort_project_chat(&project_id, &chat_id);
    Ok(Json(json!({ "aborted": aborted })))
}

struct FinalizedProjectChatReply {
    chat: aic_store::ProjectChat,
    outcome: &'static str,
}

fn finalize_project_chat_reply(
    state: &AppState,
    project_id: &str,
    chat_id: &str,
    result: crate::runtime::AskOnceResult,
) -> Result<FinalizedProjectChatReply, StoreError> {
    let mut reply = result.reply;
    let mut created_names = Vec::new();
    let outcome = if result.aborted {
        "stopped"
    } else {
        let parsed = aic_coord::parse_blocks(&reply);
        if let Some(block_error) = parsed.iter().find_map(|block| block.as_ref().err()) {
            reply = format!(
                "Could not carry out the card request: {}",
                block_error.message
            );
            "failed"
        } else {
            let mut requested = Vec::new();
            for block in parsed {
                if let Ok(aic_coord::Block::NewCard {
                    name,
                    model,
                    tools,
                    device: _,
                    prompt,
                }) = block
                {
                    requested.push((name, model, tools, prompt));
                }
            }
            let existing = state
                .runtime
                .store()
                .load_project(project_id)?
                .cards
                .into_iter()
                .map(|card| card.id)
                .collect::<std::collections::HashSet<_>>();
            let mut requested_ids = std::collections::HashSet::new();
            let duplicate = requested.iter().any(|(name, _, _, _)| {
                let id = aic_store::slug(name);
                id.is_empty() || existing.contains(&id) || !requested_ids.insert(id)
            });
            if duplicate {
                reply = "Could not create the requested card because its name is invalid or already in use.".to_string();
                "failed"
            } else {
                let mut created = Vec::new();
                let mut failed = None;
                for (name, model, tools, prompt) in requested {
                    match state.runtime.store().add_card(
                        project_id,
                        aic_store::NewCard {
                            name: name.clone(),
                            kind: CardKind::Ai,
                            model,
                            tools,
                            thinking: None,
                            parent: Some("main".to_string()),
                            created_by: "assistant".to_string(),
                        },
                    ) {
                        Ok(card) => {
                            if let Err(error) = state.runtime.store().write_card_file(
                                project_id,
                                &card.id,
                                aic_store::CardFile::Prompt,
                                &prompt,
                            ) {
                                let _ = state.runtime.store().remove_card(project_id, &card.id);
                                failed = Some(error.to_string());
                                break;
                            }
                            created.push((card.id.clone(), card.name.clone()));
                        }
                        Err(error) => {
                            failed = Some(error.to_string());
                            break;
                        }
                    }
                }
                if let Some(error) = failed {
                    for (id, _) in &created {
                        let _ = state.runtime.store().remove_card(project_id, id);
                    }
                    reply = format!("Could not create the requested card: {error}");
                    "failed"
                } else {
                    for (id, name) in created {
                        created_names.push(format!("{} (`{}`)", name, id));
                    }
                    reply = strip_project_chat_card_blocks(&reply);
                    "completed"
                }
            }
        }
    };
    if !created_names.is_empty() {
        reply.push_str(&format!("\n\nCreated cards: {}", created_names.join(", ")));
    }
    if reply.trim().is_empty() {
        reply = if outcome == "stopped" {
            "(stopped)".to_string()
        } else if outcome == "failed" {
            "Could not complete the card request.".to_string()
        } else {
            "Done.".to_string()
        };
    }
    let thinking_opt = if result.thinking.trim().is_empty() {
        None
    } else {
        Some(result.thinking.as_str())
    };
    let chat = state
        .runtime
        .store()
        .append_project_chat_message_with_thinking_and_outcome(
            project_id,
            chat_id,
            "assistant",
            &reply,
            thinking_opt,
            Some(outcome),
        )?;
    Ok(FinalizedProjectChatReply { chat, outcome })
}

fn strip_project_chat_card_blocks(text: &str) -> String {
    let mut output = Vec::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        if line.trim() == "```aic-new-card" {
            for block_line in lines.by_ref() {
                if block_line.trim() == "```" {
                    break;
                }
            }
        } else {
            output.push(line);
        }
    }
    output.join("\n").trim().to_string()
}

fn bounded_project_chat_conversation(messages: &[aic_store::ProjectChatMessage]) -> String {
    const LIMIT: usize = 24 * 1024;
    let recent_start = messages.len().saturating_sub(12);
    let recent = &messages[recent_start..];
    if recent.is_empty() {
        return String::new();
    }
    let current = recent.len() - 1;
    let mut selected = Vec::new();
    let mut used = 0;
    for index in (0..=current).rev() {
        let message = &recent[index];
        let role = if message.role == "user" {
            "User"
        } else {
            "Assistant"
        };
        let prefix = format!("{role}: ");
        if selected.is_empty() {
            let suffix = if prefix.len() + message.text.len() > LIMIT {
                bounded_text(&message.text, LIMIT.saturating_sub(prefix.len()))
            } else {
                message.text.clone()
            };
            let line = format!("{prefix}{suffix}");
            used = line.len();
            selected.push(line);
            continue;
        }
        let line = format!("{prefix}{}", message.text);
        let separator = 2;
        if line.len() + separator + used <= LIMIT {
            used += line.len() + separator;
            selected.push(line);
        } else {
            break;
        }
    }
    selected.reverse();
    selected.join("\n\n")
}

fn bounded_text(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_string();
    }
    const MARKER: &str = "[shortened]";
    if limit <= MARKER.len() {
        return MARKER[..limit].to_string();
    }
    let mut end = limit.saturating_sub(MARKER.len());
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{}", &text[..end], MARKER)
}

async fn prepare_project_chat_turn(
    state: &AppState,
    project_id: &str,
    chat_id: &str,
    text: &str,
    retry: bool,
) -> Result<(Option<String>, Option<String>, String, String), Response> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(error(StatusCode::BAD_REQUEST, "message cannot be empty"));
    }
    let chat = if retry {
        let chat = state
            .runtime
            .store()
            .load_project_chat(project_id, chat_id)
            .map_err(map_store)?;
        let Some((last_human_index, last_human)) = chat
            .messages
            .iter()
            .enumerate()
            .rev()
            .find(|(_, message)| message.role == "user")
        else {
            return Err(error(StatusCode::CONFLICT, "nothing to retry"));
        };
        if last_human.text.trim() != trimmed {
            return Err(error(StatusCode::CONFLICT, "text does not match"));
        }
        let tail = &chat.messages[last_human_index + 1..];
        let retryable = tail.is_empty()
            || tail.last().is_some_and(|message| {
                message.role == "assistant"
                    && matches!(
                        message.outcome.as_deref(),
                        Some("failed" | "timed_out" | "stopped")
                    )
            });
        if !retryable {
            return Err(error(StatusCode::CONFLICT, "nothing to retry"));
        }
        chat
    } else {
        state
            .runtime
            .store()
            .append_project_chat_message(project_id, chat_id, "user", trimmed)
            .map_err(map_store)?
    };

    let project = state
        .runtime
        .store()
        .load_project(project_id)
        .map_err(map_store)?;
    let chosen_model = chat.model.clone().or_else(|| {
        project
            .cards
            .iter()
            .find(|c| c.parent.is_none())
            .and_then(|c| c.model.clone())
    });
    let chosen_thinking = chat.thinking.clone();

    let ctx = build_project_context_snapshot(state, project_id).await?;
    let base_prompt = ctx["system_prompt"].as_str().unwrap_or("");
    let system_prompt = format!(
        "{base_prompt}\n\nLive project snapshot:\n{}",
        serde_json::to_string_pretty(&ctx["snapshot"]).unwrap_or_default()
    );

    let conversation = bounded_project_chat_conversation(&chat.messages);
    Ok((chosen_model, chosen_thinking, system_prompt, conversation))
}

fn save_project_chat_runtime_failure(
    state: &AppState,
    project_id: &str,
    chat_id: &str,
    error: &RuntimeError,
) -> Result<(aic_store::ProjectChat, &'static str), StoreError> {
    let outcome = if matches!(error, RuntimeError::Timeout(_)) {
        "timed_out"
    } else {
        "failed"
    };
    let chat = state
        .runtime
        .store()
        .append_project_chat_message_with_thinking_and_outcome(
            project_id,
            chat_id,
            "assistant",
            runtime_error_text(error),
            None,
            Some(outcome),
        )?;
    Ok((chat, outcome))
}

fn runtime_error_text(error: &RuntimeError) -> &str {
    match error {
        RuntimeError::NotFound(text)
        | RuntimeError::Invalid(text)
        | RuntimeError::Limit(text)
        | RuntimeError::Agent(text)
        | RuntimeError::Timeout(text)
        | RuntimeError::Store(text) => text,
        RuntimeError::ProcessStillRunning { .. } => "matching tracked processes are still running",
    }
}

fn sse_record(name: &str, payload: &Value) -> String {
    format!("event: {name}\ndata: {payload}\n\n")
}

fn terminal_error_response(
    error: &RuntimeError,
    outcome: &str,
    chat: aic_store::ProjectChat,
) -> Response {
    (
        StatusCode::CONFLICT,
        Json(json!({
            "error": runtime_error_text(error),
            "outcome": outcome,
            "chat": chat,
        })),
    )
        .into_response()
}

async fn send_project_chat_message(
    State(state): State<AppState>,
    AxumPath((project_id, chat_id)): AxumPath<(String, String)>,
    body: Result<Json<ProjectChatMessageBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Value>, Response> {
    let Json(body) = body.map_err(bad_json)?;
    // The guard counts this turn as in flight until the handler has saved its
    // result, so project delete waits for it instead of deleting underneath it.
    let _turn = state.runtime.begin_chat_turn(&project_id);
    let (chosen_model, chosen_thinking, system_prompt, conversation) =
        prepare_project_chat_turn(&state, &project_id, &chat_id, &body.text, body.retry).await?;

    match state
        .runtime
        .ask_once(
            &project_id,
            &chat_id,
            chosen_model,
            chosen_thinking,
            &system_prompt,
            &conversation,
        )
        .await
    {
        Ok(result) => {
            let finalized = finalize_project_chat_reply(&state, &project_id, &chat_id, result)
                .map_err(map_store)?;
            Ok(Json(
                serde_json::to_value(finalized.chat).unwrap_or_default(),
            ))
        }
        Err(runtime_error) => {
            let (chat, outcome) =
                save_project_chat_runtime_failure(&state, &project_id, &chat_id, &runtime_error)
                    .map_err(map_store)?;
            Err(terminal_error_response(&runtime_error, outcome, chat))
        }
    }
}

async fn send_project_chat_message_stream(
    State(state): State<AppState>,
    AxumPath((project_id, chat_id)): AxumPath<(String, String)>,
    body: Result<Json<ProjectChatMessageBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Response, Response> {
    let Json(body) = body.map_err(bad_json)?;
    // The guard travels into the streaming task, so the turn counts as in flight
    // until its result is saved; project delete waits for it.
    let turn = state.runtime.begin_chat_turn(&project_id);
    let (chosen_model, chosen_thinking, system_prompt, conversation) =
        prepare_project_chat_turn(&state, &project_id, &chat_id, &body.text, body.retry).await?;

    let (sse_tx, sse_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    let (evt_tx, mut evt_rx) =
        tokio::sync::mpsc::unbounded_channel::<crate::runtime::AskOnceEvent>();

    let sse_tx_events = sse_tx.clone();
    let forwarder = tokio::spawn(async move {
        while let Some(evt) = evt_rx.recv().await {
            let (name, payload) = match evt {
                crate::runtime::AskOnceEvent::ThinkingDelta(text) => (
                    "thinking_delta",
                    json!({ "type": "thinking_delta", "text": text }),
                ),
                crate::runtime::AskOnceEvent::TextDelta(text) => {
                    ("text_delta", json!({ "type": "text_delta", "text": text }))
                }
            };
            let _ = sse_tx_events.send(sse_record(name, &payload));
        }
    });

    let task_state = state.clone();
    let task_project = project_id.clone();
    let task_chat = chat_id.clone();
    tokio::spawn(async move {
        let _turn = turn;
        let outcome = task_state
            .runtime
            .ask_once_streaming(
                &task_project,
                &task_chat,
                chosen_model,
                chosen_thinking,
                &system_prompt,
                &conversation,
                Some(evt_tx),
            )
            .await;
        let _ = forwarder.await;

        let (name, final_payload) = match outcome {
            Ok(result) => {
                let aborted = result.aborted;
                match finalize_project_chat_reply(&task_state, &task_project, &task_chat, result) {
                    Ok(finalized) => {
                        if finalized.outcome == "failed" {
                            (
                                "error",
                                json!({
                                    "type": "error",
                                    "error": finalized.chat.messages.last().map(|m| m.text.clone()).unwrap_or_else(|| "could not complete the reply".to_string()),
                                    "outcome": "failed",
                                    "chat": finalized.chat,
                                }),
                            )
                        } else {
                            (
                                "done",
                                json!({
                                    "type": "done",
                                    "outcome": finalized.outcome,
                                    "aborted": aborted,
                                    "chat": finalized.chat,
                                }),
                            )
                        }
                    }
                    Err(error) => (
                        "error",
                        json!({
                            "type": "error",
                            "error": error.to_string(),
                            "outcome": "failed",
                        }),
                    ),
                }
            }
            Err(error) => {
                match save_project_chat_runtime_failure(
                    &task_state,
                    &task_project,
                    &task_chat,
                    &error,
                ) {
                    Ok((chat, outcome)) => (
                        "error",
                        json!({
                            "type": "error",
                            "error": runtime_error_text(&error),
                            "outcome": outcome,
                            "chat": chat,
                        }),
                    ),
                    Err(save_error) => (
                        "error",
                        json!({
                            "type": "error",
                            "error": save_error.to_string(),
                            "outcome": if matches!(error, RuntimeError::Timeout(_)) { "timed_out" } else { "failed" },
                        }),
                    ),
                }
            }
        };
        let _ = sse_tx.send(sse_record(name, &final_payload));
    });

    let stream = futures_util::stream::unfold(sse_rx, |mut rx| async move {
        rx.recv()
            .await
            .map(|chunk| (Ok::<_, std::convert::Infallible>(chunk), rx))
    });

    let response = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/event-stream; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-cache")
        .body(axum::body::Body::from_stream(stream))
        .map_err(|err| error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()))?;
    Ok(response)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TaskGroupCreateBody {
    name: String,
    archive_after_hours: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TaskCommandBody {
    line: Option<String>,
    script: Option<String>,
    working_dir: Option<String>,
    timeout_seconds: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TaskCreateBody {
    group_id: String,
    title: String,
    details: String,
    kind: TaskKind,
    #[serde(default)]
    target: Option<String>,
    #[serde(default)]
    depends_on: Vec<String>,
    #[serde(default)]
    related: Vec<String>,
    order: Option<i64>,
    command: Option<TaskCommandBody>,
    #[serde(default)]
    sequence: bool,
    #[serde(default = "page_source")]
    source: TaskSource,
    source_lead_id: Option<String>,
    session_id: Option<String>,
}

fn page_source() -> TaskSource {
    TaskSource::Page
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TaskEditBody {
    title: Option<String>,
    details: Option<String>,
    target: Option<Value>,
    depends_on: Option<Vec<String>>,
    related: Option<Vec<String>>,
    order: Option<i64>,
    command: Option<Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TaskDoneBody {
    result: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct QuestionAnswerBody {
    answers: Option<Vec<QuestionAnswer>>,
    skip: Option<bool>,
}

#[derive(Deserialize)]
#[serde(default)]
struct TaskListQuery {
    group_id: Option<String>,
    state: Option<String>,
    #[serde(default)]
    archived: bool,
}

#[derive(Deserialize)]
#[serde(default)]
struct GroupListQuery {
    #[serde(default)]
    archived: bool,
}

#[derive(Deserialize)]
#[serde(default)]
struct QuestionListQuery {
    card_id: Option<String>,
    state: Option<String>,
}

impl Default for TaskListQuery {
    fn default() -> Self {
        Self {
            group_id: None,
            state: None,
            archived: false,
        }
    }
}
impl Default for GroupListQuery {
    fn default() -> Self {
        Self { archived: false }
    }
}
impl Default for QuestionListQuery {
    fn default() -> Self {
        Self {
            card_id: None,
            state: None,
        }
    }
}

async fn task_store_for(
    state: &AppState,
    project: &str,
) -> Result<(aic_store::Project, Arc<dyn TaskStore>), Response> {
    let saved = state
        .runtime
        .store()
        .load_project(project)
        .map_err(map_store)?;
    let task_runtime = state.runtime.task_runtime().ok_or_else(|| {
        error(
            StatusCode::SERVICE_UNAVAILABLE,
            "task runtime is unavailable",
        )
    })?;
    let store = task_runtime
        .task_store(project)
        .await
        .map_err(map_runtime)?;
    Ok((saved, store))
}

fn map_task_error(task_error: TaskError) -> Response {
    match task_error {
        TaskError::Invalid(message) => error(StatusCode::BAD_REQUEST, message),
        TaskError::NotFound(message) => error(StatusCode::NOT_FOUND, message),
        TaskError::Conflict(message) => error(StatusCode::CONFLICT, message),
        TaskError::Storage(message) => error(StatusCode::INTERNAL_SERVER_ERROR, message),
    }
}

fn publish_task_event(state: &AppState, project: &str, event: &aic_tasks::TaskEvent) {
    let (card, value): (String, Value) = match event {
        aic_tasks::TaskEvent::GroupChanged { group } => {
            (String::new(), json!({"type":"group_changed","group":group}))
        }
        aic_tasks::TaskEvent::GroupsChanged { groups } => (
            String::new(),
            json!({"type":"groups_changed","groups":groups}),
        ),
        aic_tasks::TaskEvent::TasksChanged { tasks } => {
            let card = tasks
                .first()
                .and_then(|task| task.card_id.as_deref().or(task.target.as_deref()))
                .unwrap_or("")
                .to_string();
            let mut value = json!({"type":"tasks_changed","tasks":tasks});
            if let Some(task) = tasks.first() {
                value["task_id"] = json!(task.id);
            }
            (card, value)
        }
        aic_tasks::TaskEvent::QuestionChanged { question } => (
            question.card_id.clone(),
            json!({
                "type":"question_changed",
                "question":question,
                "task_id":question.task_id
            }),
        ),
    };
    state.runtime.publish_task_event(project, &card, value);
}

fn extract_task(event: aic_tasks::TaskEvent) -> Result<Task, Response> {
    match event {
        aic_tasks::TaskEvent::TasksChanged { mut tasks } => tasks.pop().ok_or_else(|| {
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "task mutation returned no task",
            )
        }),
        _ => Err(error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "unexpected task mutation result",
        )),
    }
}

fn resolve_card_target(
    project: &aic_store::Project,
    target: &str,
) -> Result<Option<String>, Response> {
    if target == "any" {
        return Ok(None);
    }
    if let Some(card) = project.cards.iter().find(|card| card.id == target) {
        return Ok(Some(card.id.clone()));
    }
    let matches: Vec<&Card> = project
        .cards
        .iter()
        .filter(|card| card.name == target)
        .collect();
    match matches.as_slice() {
        [card] => Ok(Some(card.id.clone())),
        [] => Err(error(
            StatusCode::NOT_FOUND,
            format!("unknown card target {target}"),
        )),
        _ => Err(error(
            StatusCode::BAD_REQUEST,
            format!("card name {target} is ambiguous"),
        )),
    }
}

fn validate_command(
    kind: TaskKind,
    command: Option<TaskCommand>,
) -> Result<Option<TaskCommand>, Response> {
    match kind {
        TaskKind::Ai => {
            if command.is_some() {
                return Err(error(
                    StatusCode::BAD_REQUEST,
                    "AI tasks cannot carry command fields",
                ));
            }
            Ok(None)
        }
        TaskKind::Command => {
            let command = command.ok_or_else(|| {
                error(
                    StatusCode::BAD_REQUEST,
                    "command tasks require exactly one of line or script",
                )
            })?;
            let line = command.line.as_deref().map(str::trim).unwrap_or("");
            let script = command.script.as_deref().map(str::trim).unwrap_or("");
            if line.is_empty() == script.is_empty() {
                return Err(error(
                    StatusCode::BAD_REQUEST,
                    "command tasks require exactly one of line or script",
                ));
            }
            Ok(Some(TaskCommand {
                line: if line.is_empty() {
                    None
                } else {
                    Some(line.to_string())
                },
                script: if script.is_empty() {
                    None
                } else {
                    Some(script.to_string())
                },
                working_dir: command.working_dir,
                timeout_seconds: command.timeout_seconds,
            }))
        }
    }
}

async fn task_groups(
    State(state): State<AppState>,
    AxumPath(project): AxumPath<String>,
    Query(query): Query<GroupListQuery>,
) -> Result<Json<Value>, Response> {
    let (_, store) = task_store_for(&state, &project).await?;
    let groups = store
        .query(TaskQuery::Groups {
            archived: query.archived,
        })
        .map_err(map_task_error)?;
    match groups {
        TaskPage::Groups(groups) => Ok(Json(json!({"groups":groups}))),
        _ => Err(error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "unexpected task group query result",
        )),
    }
}

async fn task_groups_create(
    State(state): State<AppState>,
    AxumPath(project): AxumPath<String>,
    body: Result<Json<TaskGroupCreateBody>, axum::extract::rejection::JsonRejection>,
) -> Result<(StatusCode, Json<Value>), Response> {
    let Json(body) = body.map_err(bad_json)?;
    let (_, store) = task_store_for(&state, &project).await?;
    if body.name.trim().is_empty() {
        return Err(error(StatusCode::BAD_REQUEST, "group name cannot be empty"));
    }
    let event = store
        .apply(TaskMutation::CreateGroup(CreateGroup {
            name: body.name,
            archive_after_hours: body.archive_after_hours,
        }))
        .map_err(map_task_error)?;
    publish_task_event(&state, &project, &event);
    match event {
        aic_tasks::TaskEvent::GroupChanged { group } => {
            Ok((StatusCode::CREATED, Json(json!(group))))
        }
        _ => Err(error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "unexpected task group result",
        )),
    }
}

async fn task_group(
    State(state): State<AppState>,
    AxumPath((project, group)): AxumPath<(String, String)>,
) -> Result<Json<Value>, Response> {
    let (_, store) = task_store_for(&state, &project).await?;
    match store
        .query(TaskQuery::Group { id: group })
        .map_err(map_task_error)?
    {
        TaskPage::Group(saved) => Ok(Json(json!(saved))),
        _ => Err(error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "unexpected task group query result",
        )),
    }
}

async fn task_group_archive(
    State(state): State<AppState>,
    AxumPath((project, group)): AxumPath<(String, String)>,
) -> Result<Json<Value>, Response> {
    let (_, store) = task_store_for(&state, &project).await?;
    let event = store
        .apply(TaskMutation::ArchiveGroup { group_id: group })
        .map_err(map_task_error)?;
    publish_task_event(&state, &project, &event);
    match event {
        aic_tasks::TaskEvent::GroupChanged { group } => Ok(Json(json!(group))),
        _ => Err(error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "unexpected task group mutation result",
        )),
    }
}

async fn task_group_restore(
    State(state): State<AppState>,
    AxumPath((project, group)): AxumPath<(String, String)>,
) -> Result<Json<Value>, Response> {
    let (_, store) = task_store_for(&state, &project).await?;
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(u128::from(u64::MAX)) as u64;
    let event = store
        .apply(TaskMutation::RestoreGroup {
            group_id: group,
            now_ms,
        })
        .map_err(map_task_error)?;
    publish_task_event(&state, &project, &event);
    match event {
        aic_tasks::TaskEvent::GroupChanged { group } => Ok(Json(json!(group))),
        _ => Err(error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "unexpected task group mutation result",
        )),
    }
}

async fn tasks(
    State(state): State<AppState>,
    AxumPath(project): AxumPath<String>,
    Query(query): Query<TaskListQuery>,
) -> Result<Json<Value>, Response> {
    let (_, store) = task_store_for(&state, &project).await?;
    let task_state = match query.state.as_deref() {
        None => None,
        Some(value) => Some(match value {
            "blocked" => TaskState::Blocked,
            "ready" => TaskState::Ready,
            "running" => TaskState::Running,
            "waiting_answer" => TaskState::WaitingAnswer,
            "done" => TaskState::Done,
            "failed" => TaskState::Failed,
            "skipped" => TaskState::Skipped,
            _ => return Err(error(StatusCode::BAD_REQUEST, "invalid task state")),
        }),
    };
    match store
        .query(TaskQuery::Tasks {
            group_id: query.group_id,
            state: task_state,
            archived: query.archived,
        })
        .map_err(map_task_error)?
    {
        TaskPage::Tasks(tasks) => Ok(Json(json!({"tasks":tasks}))),
        _ => Err(error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "unexpected task query result",
        )),
    }
}

async fn task_create(
    State(state): State<AppState>,
    AxumPath(project): AxumPath<String>,
    body: Result<Json<TaskCreateBody>, axum::extract::rejection::JsonRejection>,
) -> Result<(StatusCode, Json<Value>), Response> {
    let Json(body) = body.map_err(bad_json)?;
    let (saved_project, store) = task_store_for(&state, &project).await?;
    if body.title.trim().is_empty() {
        return Err(error(StatusCode::BAD_REQUEST, "task title cannot be empty"));
    }
    if body.group_id.trim().is_empty() {
        return Err(error(StatusCode::BAD_REQUEST, "task group cannot be empty"));
    }
    let target = resolve_card_target(&saved_project, body.target.as_deref().unwrap_or("any"))?;
    let command = match body.command {
        Some(command) => Some(
            validate_command(
                body.kind,
                Some(TaskCommand {
                    line: command.line,
                    script: command.script,
                    working_dir: command.working_dir,
                    timeout_seconds: command.timeout_seconds,
                }),
            )?
            .ok_or_else(|| error(StatusCode::BAD_REQUEST, "invalid command"))?,
        ),
        None => validate_command(body.kind, None)?,
    };
    let event = store
        .apply(TaskMutation::CreateTask(CreateTask {
            group_id: body.group_id,
            title: body.title,
            details: body.details,
            kind: body.kind,
            target,
            depends_on: body.depends_on,
            related: body.related,
            order: body.order,
            command,
            sequence: body.sequence,
            source: body.source,
            source_lead_id: body.source_lead_id,
            session_id: body.session_id,
        }))
        .map_err(map_task_error)?;
    publish_task_event(&state, &project, &event);
    let task = extract_task(event)?;
    Ok((StatusCode::CREATED, Json(json!(task))))
}

async fn task_show(
    State(state): State<AppState>,
    AxumPath((project, task)): AxumPath<(String, String)>,
) -> Result<Json<Value>, Response> {
    let (_, store) = task_store_for(&state, &project).await?;
    match store
        .query(TaskQuery::Task { id: task })
        .map_err(map_task_error)?
    {
        TaskPage::Task(task) => Ok(Json(json!(task))),
        _ => Err(error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "unexpected task query result",
        )),
    }
}

async fn task_edit(
    State(state): State<AppState>,
    AxumPath((project, task)): AxumPath<(String, String)>,
    body: Result<Json<TaskEditBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Value>, Response> {
    let Json(body) = body.map_err(bad_json)?;
    let (saved_project, store) = task_store_for(&state, &project).await?;
    let target = match body.target {
        None => None,
        Some(Value::String(value)) => Some(resolve_card_target(&saved_project, &value)?),
        Some(Value::Null) => Some(None),
        Some(_) => return Err(error(StatusCode::BAD_REQUEST, "invalid task target")),
    };
    let command = match body.command {
        None => None,
        Some(Value::Null) => Some(None),
        Some(Value::Object(object)) => {
            let parsed: TaskCommandBody = serde_json::from_value(Value::Object(object))
                .map_err(|_| error(StatusCode::BAD_REQUEST, "invalid task command"))?;
            let kind = match store
                .query(TaskQuery::Task { id: task.clone() })
                .map_err(map_task_error)?
            {
                TaskPage::Task(saved) => saved.kind,
                _ => {
                    return Err(error(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "unexpected task query",
                    ))
                }
            };
            let command = validate_command(
                kind,
                Some(TaskCommand {
                    line: parsed.line,
                    script: parsed.script,
                    working_dir: parsed.working_dir,
                    timeout_seconds: parsed.timeout_seconds,
                }),
            )?;
            Some(command)
        }
        Some(_) => return Err(error(StatusCode::BAD_REQUEST, "invalid task command")),
    };
    let event = store
        .apply(TaskMutation::EditTask(EditTask {
            id: task,
            title: body.title,
            details: body.details,
            target,
            depends_on: body.depends_on,
            related: body.related,
            order: body.order,
            command,
        }))
        .map_err(map_task_error)?;
    publish_task_event(&state, &project, &event);
    let task = extract_task(event)?;
    Ok(Json(json!(task)))
}

async fn task_add_dependency(
    State(state): State<AppState>,
    AxumPath((project, task, depends_on)): AxumPath<(String, String, String)>,
) -> Result<Json<Value>, Response> {
    let (_, store) = task_store_for(&state, &project).await?;
    let event = store
        .apply(TaskMutation::AddDependency {
            task_id: task,
            depends_on,
        })
        .map_err(map_task_error)?;
    publish_task_event(&state, &project, &event);
    let task = extract_task(event)?;
    Ok(Json(json!(task)))
}

async fn task_remove_dependency(
    State(state): State<AppState>,
    AxumPath((project, task, depends_on)): AxumPath<(String, String, String)>,
) -> Result<Json<Value>, Response> {
    let (_, store) = task_store_for(&state, &project).await?;
    let event = store
        .apply(TaskMutation::RemoveDependency {
            task_id: task,
            depends_on,
        })
        .map_err(map_task_error)?;
    publish_task_event(&state, &project, &event);
    let task = extract_task(event)?;
    Ok(Json(json!(task)))
}

async fn task_cancel(
    State(state): State<AppState>,
    AxumPath((project, task)): AxumPath<(String, String)>,
) -> Result<Json<Value>, Response> {
    let task_runtime = state.runtime.task_runtime().ok_or_else(|| {
        error(
            StatusCode::SERVICE_UNAVAILABLE,
            "task runtime is unavailable",
        )
    })?;
    let task = task_runtime
        .stop_task(&project, &task)
        .await
        .map_err(map_runtime)?;
    let (_, store) = task_store_for(&state, &project).await?;
    if let Ok(TaskPage::Task(saved)) = store.query(TaskQuery::Task {
        id: task.id.clone(),
    }) {
        publish_task_event(
            &state,
            &project,
            &aic_tasks::TaskEvent::TasksChanged { tasks: vec![saved] },
        );
    }
    Ok(Json(json!(task)))
}

async fn task_done(
    State(state): State<AppState>,
    AxumPath((project, task)): AxumPath<(String, String)>,
    body: Result<Json<TaskDoneBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Value>, Response> {
    let result = match body {
        Ok(Json(body)) => body.result,
        Err(rejection) => return Err(bad_json(rejection)),
    };
    let (_, store) = task_store_for(&state, &project).await?;
    let event = store
        .apply(TaskMutation::Done {
            task_id: task,
            result,
        })
        .map_err(map_task_error)?;
    publish_task_event(&state, &project, &event);
    let task = extract_task(event)?;
    Ok(Json(json!(task)))
}

async fn task_retry(
    State(state): State<AppState>,
    AxumPath((project, task)): AxumPath<(String, String)>,
) -> Result<Json<Value>, Response> {
    let (_, store) = task_store_for(&state, &project).await?;
    let event = store
        .apply(TaskMutation::Retry { task_id: task })
        .map_err(map_task_error)?;
    publish_task_event(&state, &project, &event);
    let task = extract_task(event)?;
    Ok(Json(json!(task)))
}

async fn task_skip(
    State(state): State<AppState>,
    AxumPath((project, task)): AxumPath<(String, String)>,
) -> Result<Json<Value>, Response> {
    let (_, store) = task_store_for(&state, &project).await?;
    let before = match store
        .query(TaskQuery::Task { id: task.clone() })
        .map_err(map_task_error)?
    {
        TaskPage::Task(saved) => saved,
        _ => {
            return Err(error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "unexpected task query",
            ))
        }
    };
    if before.state == TaskState::Running {
        if let Some(card) = before.card_id.as_deref() {
            let _ = state.runtime.stop_card(&project, card).await;
        }
    }
    let event = store
        .apply(TaskMutation::Skip { task_id: task })
        .map_err(map_task_error)?;
    publish_task_event(&state, &project, &event);
    let task = extract_task(event)?;
    Ok(Json(json!(task)))
}

async fn questions(
    State(state): State<AppState>,
    AxumPath(project): AxumPath<String>,
    Query(query): Query<QuestionListQuery>,
) -> Result<Json<Value>, Response> {
    let (_, store) = task_store_for(&state, &project).await?;
    let question_state = match query.state.as_deref() {
        None => None,
        Some("open") => Some(QuestionState::Open),
        Some("answered") => Some(QuestionState::Answered),
        Some("skipped") => Some(QuestionState::Skipped),
        Some(_) => return Err(error(StatusCode::BAD_REQUEST, "invalid question state")),
    };
    match store
        .query(TaskQuery::Questions {
            card_id: query.card_id,
            state: question_state,
        })
        .map_err(map_task_error)?
    {
        TaskPage::Questions(questions) => Ok(Json(json!({"questions":questions}))),
        _ => Err(error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "unexpected question query result",
        )),
    }
}

async fn question_show(
    State(state): State<AppState>,
    AxumPath((project, question)): AxumPath<(String, String)>,
) -> Result<Json<Value>, Response> {
    let (_, store) = task_store_for(&state, &project).await?;
    match store
        .query(TaskQuery::Question { id: question })
        .map_err(map_task_error)?
    {
        TaskPage::Question(question) => Ok(Json(json!(question))),
        _ => Err(error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "unexpected question query result",
        )),
    }
}

async fn answer_question(
    State(state): State<AppState>,
    AxumPath((project, question)): AxumPath<(String, String)>,
    body: Result<Json<QuestionAnswerBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Value>, Response> {
    let Json(body) = body.map_err(bad_json)?;
    if body.skip.is_some() && body.answers.is_some() {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "skip cannot be mixed with answers",
        ));
    }
    let (_, store) = task_store_for(&state, &project).await?;
    let saved = match store
        .query(TaskQuery::Question {
            id: question.clone(),
        })
        .map_err(map_task_error)?
    {
        TaskPage::Question(question) => question,
        _ => {
            return Err(error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "unexpected question query",
            ))
        }
    };
    if saved.state != QuestionState::Open {
        return Err(error(StatusCode::CONFLICT, "question is not open"));
    }

    let (answers, use_recommendations) = if body.skip == Some(true) {
        (Vec::new(), true)
    } else if let Some(answers) = body.answers {
        if answers.is_empty() {
            return Err(error(StatusCode::BAD_REQUEST, "answers cannot be empty"));
        }
        if answers.len() != saved.items.len() {
            return Err(error(StatusCode::BAD_REQUEST, "partial answer set"));
        }
        for (index, answer) in answers.iter().enumerate() {
            let item = &saved.items[index];
            if answer.number != item.number {
                return Err(error(
                    StatusCode::BAD_REQUEST,
                    "answer items must be in item order",
                ));
            }
            if answer.text.trim().is_empty() {
                return Err(error(StatusCode::BAD_REQUEST, "answer cannot be empty"));
            }
        }
        (answers, false)
    } else {
        return Err(error(StatusCode::BAD_REQUEST, "missing answers"));
    };

    let task_runtime = state.runtime.task_runtime().ok_or_else(|| {
        error(
            StatusCode::SERVICE_UNAVAILABLE,
            "task runtime is unavailable",
        )
    })?;
    let answered = task_runtime
        .answer_question(
            &question,
            AnswerQuestion {
                id: question.clone(),
                answers,
                use_recommendations,
            },
        )
        .await
        .map_err(|runtime_error| match runtime_error {
            RuntimeError::Store(message) if message.contains("Conflict") => {
                error(StatusCode::CONFLICT, message)
            }
            other => map_runtime(other),
        })?;

    publish_task_event(
        &state,
        &project,
        &aic_tasks::TaskEvent::QuestionChanged {
            question: answered.clone(),
        },
    );
    let task = if let Some(task_id) = answered.task_id.as_deref() {
        match store
            .query(TaskQuery::Task {
                id: task_id.to_string(),
            })
            .map_err(map_task_error)?
        {
            TaskPage::Task(task) => Some(task),
            _ => None,
        }
    } else {
        None
    };
    Ok(Json(json!({"question":answered,"task":task})))
}

fn bad_json(rejection: axum::extract::rejection::JsonRejection) -> Response {
    error(StatusCode::BAD_REQUEST, rejection.body_text())
}

fn map_store(store_error: StoreError) -> Response {
    match store_error {
        StoreError::NotFound(_) | StoreError::NotAProject(_) => {
            error(StatusCode::NOT_FOUND, store_error.to_string())
        }
        StoreError::NameTaken(_) | StoreError::LimitReached(_) | StoreError::InUse(_) => {
            error(StatusCode::CONFLICT, store_error.to_string())
        }
        StoreError::Invalid(_) => error(StatusCode::BAD_REQUEST, store_error.to_string()),
        StoreError::Io(_) => error(StatusCode::INTERNAL_SERVER_ERROR, store_error.to_string()),
    }
}

fn map_runtime(runtime_error: RuntimeError) -> Response {
    match runtime_error {
        RuntimeError::NotFound(_) => error(StatusCode::NOT_FOUND, runtime_error.to_string()),
        RuntimeError::Invalid(_) => error(StatusCode::BAD_REQUEST, runtime_error.to_string()),
        RuntimeError::Limit(_) | RuntimeError::Agent(_) | RuntimeError::Timeout(_) => {
            error(StatusCode::CONFLICT, runtime_error.to_string())
        }
        RuntimeError::Store(_) => {
            error(StatusCode::INTERNAL_SERVER_ERROR, runtime_error.to_string())
        }
        RuntimeError::ProcessStillRunning { remaining } => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("could not stop {remaining} tracked processes"),
        ),
    }
}

fn map_vcs(vcs_error: VcsError) -> Response {
    match vcs_error {
        VcsError::NotARepo | VcsError::NothingToCommit | VcsError::NoRemote => {
            error(StatusCode::CONFLICT, vcs_error.to_string())
        }
        VcsError::Failed(_) => error(StatusCode::BAD_REQUEST, vcs_error.to_string()),
        VcsError::NotAvailable => error(StatusCode::INTERNAL_SERVER_ERROR, vcs_error.to_string()),
    }
}

fn io_response(io_error: std::io::Error, path: &Path) -> Response {
    if io_error.kind() == std::io::ErrorKind::NotFound {
        not_found(&path.display().to_string())
    } else {
        error(StatusCode::INTERNAL_SERVER_ERROR, io_error.to_string())
    }
}

fn not_found(item: &str) -> Response {
    error(StatusCode::NOT_FOUND, format!("not found: {item}"))
}

fn error(status: StatusCode, message: impl Into<String>) -> Response {
    (status, Json(json!({"error": message.into()}))).into_response()
}
