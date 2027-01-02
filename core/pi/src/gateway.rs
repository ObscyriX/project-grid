use std::collections::HashSet;
use std::io::Read;

use aic_agent::{AgentError, GatewaySpec, ProviderStatus};
use serde_json::{Map, Value};
use url::Url;

use crate::auth::{
    builtin_provider_exists, has_token, publish_pair, read_object, trimmed_token,
    PiProviderAdministration,
};

const MAX_MODELS: usize = 10_000;
const MAX_RESPONSE_BYTES: u64 = 16 * 1024 * 1024;

pub(crate) async fn create(
    provider: &PiProviderAdministration,
    spec: GatewaySpec,
) -> Result<ProviderStatus, AgentError> {
    let (name, address, token) = validate_spec(&spec)?;
    let _guard = provider.mutation().lock_owned().await;
    let agent_dir = provider.agent_dir();
    let models_path = agent_dir.join("models.json");
    let auth_path = agent_dir.join("auth.json");
    let mut models = read_object(&models_path, "provider")?;
    let mut auth = read_object(&auth_path, "credential")?;
    let id = gateway_id(&models)?;
    let model_ids = discover_models(&address, token).await?;
    put_gateway(&mut models, &id, name, &address, &model_ids)?;
    put_credential(&mut auth, &id, token);
    publish_json_pair(&models_path, models, &auth_path, auth)?;
    Ok(status(&id, name, &address, true, model_ids.len()))
}

pub(crate) async fn update(
    provider: &PiProviderAdministration,
    id: &str,
    spec: GatewaySpec,
) -> Result<ProviderStatus, AgentError> {
    let (name, address, token) = validate_spec(&spec)?;
    let _guard = provider.mutation().lock_owned().await;
    let agent_dir = provider.agent_dir();
    let models_path = agent_dir.join("models.json");
    let auth_path = agent_dir.join("auth.json");
    let mut models = read_object(&models_path, "provider")?;
    let mut auth = read_object(&auth_path, "credential")?;
    require_gateway(&models, id)?;
    let model_ids = discover_models(&address, token).await?;
    put_gateway(&mut models, id, name, &address, &model_ids)?;
    put_credential(&mut auth, id, token);
    publish_json_pair(&models_path, models, &auth_path, auth)?;
    Ok(status(id, name, &address, true, model_ids.len()))
}

pub(crate) async fn refresh(
    provider: &PiProviderAdministration,
    id: &str,
) -> Result<ProviderStatus, AgentError> {
    let _guard = provider.mutation().lock_owned().await;
    let agent_dir = provider.agent_dir();
    let models_path = agent_dir.join("models.json");
    let auth_path = agent_dir.join("auth.json");
    let mut models = read_object(&models_path, "provider")?;
    let auth = read_object(&auth_path, "credential")?;
    let (name, address, token) = gateway_details(&models, id, &auth)?;
    let model_ids = discover_models(&address, &token).await?;
    put_gateway(&mut models, id, &name, &address, &model_ids)?;
    let bytes = serde_json::to_vec_pretty(&models)
        .map_err(|_| AgentError::ProviderStorage("could not encode provider data".into()))?;
    publish_pair(&[(models_path, bytes)])?;
    Ok(status(id, &name, &address, true, model_ids.len()))
}

pub(crate) async fn remove(
    provider: &PiProviderAdministration,
    id: &str,
) -> Result<(), AgentError> {
    let _guard = provider.mutation().lock_owned().await;
    let agent_dir = provider.agent_dir();
    let models_path = agent_dir.join("models.json");
    let auth_path = agent_dir.join("auth.json");
    let mut models = read_object(&models_path, "provider")?;
    let mut auth = read_object(&auth_path, "credential")?;
    require_gateway(&models, id)?;
    providers_mut(&mut models)?.remove(id);
    auth.remove(id);
    publish_json_pair(&models_path, models, &auth_path, auth)
}

pub(crate) fn list_gateways(
    models: &Map<String, Value>,
    auth: &Map<String, Value>,
) -> Result<Vec<ProviderStatus>, AgentError> {
    let Some(providers) = models.get("providers") else {
        return Ok(Vec::new());
    };
    let providers = providers.as_object().ok_or_else(|| {
        AgentError::ProviderStorage("provider file contains invalid provider data".into())
    })?;
    providers
        .iter()
        .filter(|(id, value)| !builtin_provider_exists(id) && is_gateway(value))
        .map(|(id, value)| {
            let entry = value.as_object().ok_or_else(|| {
                AgentError::ProviderStorage("provider file contains invalid provider data".into())
            })?;
            let name = entry
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| AgentError::ProviderStorage("gateway name is missing".into()))?;
            let address = entry
                .get("baseUrl")
                .and_then(Value::as_str)
                .ok_or_else(|| AgentError::ProviderStorage("gateway address is missing".into()))?;
            let model_count = entry
                .get("models")
                .and_then(Value::as_array)
                .ok_or_else(|| AgentError::ProviderStorage("gateway model list is invalid".into()))?
                .len();
            Ok(status(id, name, address, has_token(auth, id), model_count))
        })
        .collect()
}

pub(crate) fn validate_gateway_address(value: &str) -> Result<String, AgentError> {
    let value = value.trim();
    let url = Url::parse(value)
        .map_err(|_| AgentError::ProviderInvalid("gateway address is invalid".into()))?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(AgentError::ProviderInvalid(
            "gateway address must be an HTTP(S) base address".into(),
        ));
    }
    Ok(value.trim_end_matches('/').to_string())
}

async fn discover_models(address: &str, token: &str) -> Result<Vec<String>, AgentError> {
    let address = address.to_string();
    let token = token.to_string();
    tokio::task::spawn_blocking(move || discover_models_blocking(&address, &token))
        .await
        .map_err(|_| AgentError::ProviderStorage("gateway discovery was interrupted".into()))?
}

fn discover_models_blocking(address: &str, token: &str) -> Result<Vec<String>, AgentError> {
    let endpoint = format!("{address}/models");
    let agent = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout_connect(std::time::Duration::from_secs(10))
        .timeout_read(std::time::Duration::from_secs(30))
        .timeout_write(std::time::Duration::from_secs(10))
        .build();
    let response = agent
        .get(&endpoint)
        .set("Authorization", &format!("Bearer {token}"))
        .call();
    let response = match response {
        Ok(response) => response,
        Err(ureq::Error::Status(code, response)) if code == 401 || code == 403 => {
            let detail = response
                .into_string()
                .unwrap_or_default()
                .replace(token, "<hidden>");
            let detail = gateway_words(&detail);
            return Err(AgentError::ProviderRefused(detail));
        }
        Err(ureq::Error::Status(_, _)) => {
            return Err(AgentError::ProviderInvalid(
                "gateway could not provide a model list".into(),
            ))
        }
        Err(_) => {
            return Err(AgentError::ProviderInvalid(
                "could not reach the gateway".into(),
            ))
        }
    };
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(MAX_RESPONSE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| AgentError::ProviderInvalid("could not read the gateway model list".into()))?;
    if bytes.len() as u64 > MAX_RESPONSE_BYTES {
        return Err(AgentError::ProviderInvalid(
            "gateway model list is too large".into(),
        ));
    }
    let body: Value = serde_json::from_slice(&bytes)
        .map_err(|_| AgentError::ProviderInvalid("gateway returned invalid JSON".into()))?;
    let data = body
        .as_object()
        .and_then(|value| value.get("data"))
        .and_then(Value::as_array)
        .ok_or_else(|| {
            AgentError::ProviderInvalid("gateway model list has the wrong shape".into())
        })?;
    let mut seen = HashSet::new();
    let mut ids = Vec::new();
    for item in data {
        let Some(id) = item
            .as_object()
            .and_then(|value| value.get("id"))
            .and_then(Value::as_str)
        else {
            return Err(AgentError::ProviderInvalid(
                "gateway model list contains an invalid model".into(),
            ));
        };
        let id = id.trim();
        if id.is_empty() || !seen.insert(id.to_string()) {
            continue;
        }
        if seen.len() > MAX_MODELS {
            return Err(AgentError::ProviderInvalid(
                "gateway has more than 10,000 models; reduce the catalogue".into(),
            ));
        }
        ids.push(id.to_string());
    }
    if ids.is_empty() {
        return Err(AgentError::ProviderInvalid(
            "gateway returned no usable models".into(),
        ));
    }
    Ok(ids)
}

fn gateway_words(body: &str) -> String {
    if let Ok(value) = serde_json::from_str::<Value>(body) {
        let message = value
            .get("error")
            .and_then(|error| error.get("message"))
            .and_then(Value::as_str)
            .or_else(|| value.get("message").and_then(Value::as_str));
        if let Some(message) = message {
            return truncate_message(message);
        }
    }
    let text = body.trim();
    if text.is_empty() {
        "the credential was not accepted".into()
    } else {
        truncate_message(text)
    }
}

fn truncate_message(text: &str) -> String {
    const LIMIT: usize = 512;
    let mut end = text.len().min(LIMIT);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].trim().to_string()
}

fn validate_spec(spec: &GatewaySpec) -> Result<(&str, String, &str), AgentError> {
    let name = spec.name.trim();
    if name.is_empty() {
        return Err(AgentError::ProviderInvalid(
            "gateway name is required".into(),
        ));
    }
    let address = validate_gateway_address(&spec.address)?;
    let token = trimmed_token(&spec.token)?;
    Ok((name, address, token))
}

fn gateway_id(models: &Map<String, Value>) -> Result<String, AgentError> {
    let existing = models
        .get("providers")
        .map(|value| {
            value
                .as_object()
                .ok_or_else(|| AgentError::ProviderStorage("provider catalogue is invalid".into()))
        })
        .transpose()?;
    for _ in 0..16 {
        let mut bytes = [0_u8; 12];
        getrandom::fill(&mut bytes)
            .map_err(|_| AgentError::ProviderStorage("could not create gateway ID".into()))?;
        let id = format!(
            "gateway-{}",
            bytes
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        );
        if !builtin_provider_exists(&id)
            && existing.is_none_or(|providers| !providers.contains_key(&id))
        {
            return Ok(id);
        }
    }
    Err(AgentError::ProviderStorage(
        "could not create a unique gateway ID".into(),
    ))
}

fn gateway_details(
    models: &Map<String, Value>,
    id: &str,
    auth: &Map<String, Value>,
) -> Result<(String, String, String), AgentError> {
    let provider = require_gateway(models, id)?;
    let name = provider
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| AgentError::ProviderStorage("gateway name is missing".into()))?;
    let address = provider
        .get("baseUrl")
        .and_then(Value::as_str)
        .ok_or_else(|| AgentError::ProviderStorage("gateway address is missing".into()))?;
    let token = auth
        .get(id)
        .and_then(Value::as_object)
        .and_then(|entry| entry.get("key"))
        .and_then(Value::as_str)
        .filter(|token| !token.trim().is_empty())
        .ok_or_else(|| AgentError::ProviderUnavailable("gateway sign-in is missing".into()))?;
    validate_gateway_address(address)?;
    Ok((name.into(), address.into(), token.into()))
}

fn require_gateway<'a>(
    models: &'a Map<String, Value>,
    id: &str,
) -> Result<&'a Map<String, Value>, AgentError> {
    let Some(providers) = models.get("providers") else {
        return Err(AgentError::ProviderNotFound("unknown gateway".into()));
    };
    let providers = providers
        .as_object()
        .ok_or_else(|| AgentError::ProviderStorage("provider catalogue is invalid".into()))?;
    let entry = providers
        .get(id)
        .ok_or_else(|| AgentError::ProviderNotFound("unknown gateway".into()))?;
    if !is_gateway(entry) {
        return Err(AgentError::ProviderNotFound("unknown gateway".into()));
    }
    entry
        .as_object()
        .ok_or_else(|| AgentError::ProviderStorage("gateway data is invalid".into()))
}

fn is_gateway(value: &Value) -> bool {
    value
        .as_object()
        .and_then(|entry| entry.get("api"))
        .and_then(Value::as_str)
        == Some("openai-completions")
}

fn providers_mut(models: &mut Map<String, Value>) -> Result<&mut Map<String, Value>, AgentError> {
    match models.get_mut("providers") {
        Some(value) => value
            .as_object_mut()
            .ok_or_else(|| AgentError::ProviderStorage("provider catalogue is invalid".into())),
        None => Err(AgentError::ProviderStorage(
            "provider catalogue is missing".into(),
        )),
    }
}

fn put_gateway(
    models: &mut Map<String, Value>,
    id: &str,
    name: &str,
    address: &str,
    model_ids: &[String],
) -> Result<(), AgentError> {
    let providers = models
        .entry("providers")
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or_else(|| AgentError::ProviderStorage("provider catalogue is invalid".into()))?;
    providers.insert(
        id.into(),
        serde_json::json!({
            "name": name,
            "baseUrl": address,
            "api": "openai-completions",
            "models": model_ids.iter().map(|id| serde_json::json!({"id": id})).collect::<Vec<_>>()
        }),
    );
    Ok(())
}

fn put_credential(auth: &mut Map<String, Value>, id: &str, token: &str) {
    auth.insert(
        id.into(),
        serde_json::json!({"type": "api_key", "key": token}),
    );
}

fn publish_json_pair(
    models_path: &std::path::Path,
    models: Map<String, Value>,
    auth_path: &std::path::Path,
    auth: Map<String, Value>,
) -> Result<(), AgentError> {
    let models = serde_json::to_vec_pretty(&models)
        .map_err(|_| AgentError::ProviderStorage("could not encode provider data".into()))?;
    let auth = serde_json::to_vec_pretty(&auth)
        .map_err(|_| AgentError::ProviderStorage("could not encode credential data".into()))?;
    publish_pair(&[
        (models_path.to_path_buf(), models),
        (auth_path.to_path_buf(), auth),
    ])
}

fn status(id: &str, name: &str, address: &str, signed_in: bool, count: usize) -> ProviderStatus {
    ProviderStatus {
        id: id.into(),
        name: name.into(),
        kind: "gateway".into(),
        signed_in,
        address: Some(address.into()),
        model_count: Some(count),
    }
}
