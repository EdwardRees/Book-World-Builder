//! The only code that talks to Ollama. It is built around three rules:
//! 1. **Loopback only.** `Endpoint` refuses anything that is not 127.0.0.0/8 or ::1, so manuscript text cannot be sent
//!    to another machine through this module, whatever the environment says.
//! 2. **No proxies.** A system or environment proxy would route loopback traffic through a third party.
//! 3. **Errors inside streams count.** Ollama answers 200 and then sends `{"error": ...}` as a stream line, so every
//!    line is checked, and a stream that ends without its final line is an error, not a success.

use super::ndjson::Lines;
use super::{AiError, ErrorCode};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::time::Duration;

pub const DEFAULT_PORT: u16 = 11434;
/// Oldest Ollama that accepts the `think` request field the chat path relies on.
pub const MIN_OLLAMA_VERSION: (u32, u32, u32) = (0, 9, 0);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    ip: IpAddr,
    port: u16,
}

impl Endpoint {
    pub fn local(port: u16) -> Endpoint {
        Endpoint { ip: IpAddr::V4(Ipv4Addr::LOCALHOST), port }
    }

    /// Reads Ollama's own `OLLAMA_HOST` convention (`host`, `host:port`, `http://host:port`; a server is often bound to
    /// `0.0.0.0`, which as a client address means "this machine"). Unset or empty gives the default local address.
    pub fn from_env_value(value: Option<&str>) -> Result<Endpoint, AiError> {
        match value.map(str::trim).filter(|v| !v.is_empty()) {
            None => Ok(Endpoint::local(DEFAULT_PORT)),
            Some(v) => Endpoint::parse(v),
        }
    }

    pub fn parse(raw: &str) -> Result<Endpoint, AiError> {
        let remote = || AiError::new(ErrorCode::RemoteEndpoint, "The local AI address points at another computer, which this app does not use. Your writing stays on this machine.");
        let mut s = raw.trim();
        if let Some(rest) = s.strip_prefix("http://") {
            s = rest;
        } else if s.starts_with("https://") || s.contains("://") {
            return Err(remote());
        }
        let s = s.split('/').next().unwrap_or("");
        let (host, port) = if let Some(rest) = s.strip_prefix('[') {
            let (h, after) = rest.split_once(']').ok_or_else(remote)?;
            (h, after.strip_prefix(':'))
        } else if s.matches(':').count() == 1 {
            let (h, p) = s.split_once(':').unwrap();
            (h, Some(p))
        } else {
            (s, None)
        };
        let port = match port {
            None | Some("") => DEFAULT_PORT,
            Some(p) => p.parse::<u16>().map_err(|_| remote())?,
        };
        let ip = if host.is_empty() || host.eq_ignore_ascii_case("localhost") {
            IpAddr::V4(Ipv4Addr::LOCALHOST)
        } else {
            host.parse::<IpAddr>().map_err(|_| remote())? // a hostname other than localhost could resolve anywhere
        };
        let ip = if ip.is_unspecified() {
            if ip.is_ipv4() { IpAddr::V4(Ipv4Addr::LOCALHOST) } else { IpAddr::V6(Ipv6Addr::LOCALHOST) }
        } else {
            ip
        };
        if !ip.is_loopback() {
            return Err(remote());
        }
        Ok(Endpoint { ip, port })
    }

    pub fn base_url(&self) -> String {
        match self.ip {
            IpAddr::V4(a) => format!("http://{a}:{}", self.port),
            IpAddr::V6(a) => format!("http://[{a}]:{}", self.port),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Probe {
    /// Nothing is listening.
    Down,
    /// Something answers but it is not Ollama (the port is taken by another program).
    NotOllama,
    Up { version: String },
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct InstalledModel {
    pub name: String,
    #[serde(default)]
    pub digest: String,
    #[serde(default)]
    pub size: u64,
}

/// One progress line of a pull, reduced to what the UI needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullLine {
    pub status: String,
    pub digest: Option<String>,
    pub total: Option<u64>,
    pub completed: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Default)]
pub struct ChatParams {
    pub temperature: Option<f32>,
    pub num_predict: u32,
    pub num_ctx: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatEvent {
    Text(String),
    Done { prompt_tokens: u64, output_tokens: u64, reason: String },
}

/// What Ollama says about one installed model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelFacts {
    /// The model can generate text (an embedding-only model cannot).
    pub can_chat: bool,
    pub context_length: Option<u32>,
}

pub struct OllamaClient {
    http: reqwest::Client,
    base: String,
    /// Models that answered the think-related 400 and then chatted fine without `think`; not stored anywhere, so a
    /// restart (or an Ollama update that teaches the model to think) simply asks again.
    no_think: std::sync::Mutex<std::collections::HashSet<String>>,
}

pub fn parse_version(v: &str) -> Option<(u32, u32, u32)> {
    let core = v.trim().trim_start_matches('v').split(['-', '+']).next()?;
    let mut it = core.split('.').map(|p| p.parse::<u32>().ok());
    Some((it.next()??, it.next().flatten().unwrap_or(0), it.next().flatten().unwrap_or(0)))
}

pub fn version_supported(v: &str) -> bool {
    parse_version(v).is_some_and(|f| f >= MIN_OLLAMA_VERSION)
}

impl OllamaClient {
    pub fn new(endpoint: &Endpoint) -> OllamaClient {
        let http = reqwest::Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_secs(2))
            // Longest silence tolerated on a stream: a large model can take a while to load before its first token.
            .read_timeout(Duration::from_secs(180))
            .build()
            .expect("an HTTP client with no TLS and no proxy always builds");
        OllamaClient { http, base: endpoint.base_url(), no_think: Default::default() }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    pub async fn probe(&self) -> Probe {
        let Ok(resp) = self.http.get(self.url("/api/version")).timeout(Duration::from_millis(1500)).send().await else {
            return Probe::Down;
        };
        if !resp.status().is_success() {
            return Probe::NotOllama;
        }
        match json_body(resp).await.ok().and_then(|v| v.get("version")?.as_str().map(String::from)) {
            Some(version) => Probe::Up { version },
            None => Probe::NotOllama,
        }
    }

    pub async fn list_models(&self) -> Result<Vec<InstalledModel>, AiError> {
        let resp = self.http.get(self.url("/api/tags")).timeout(Duration::from_secs(5)).send().await.map_err(transport)?;
        let resp = check_status(resp).await?;
        let v = json_body(resp).await.map_err(|e| AiError::new(ErrorCode::Internal, format!("Unreadable model list: {e}")))?;
        serde_json::from_value(v.get("models").cloned().unwrap_or(json!([])))
            .map_err(|e| AiError::new(ErrorCode::Internal, format!("Unreadable model list: {e}")))
    }

    pub async fn show(&self, model: &str) -> Result<ModelFacts, AiError> {
        let resp = self
            .http
            .post(self.url("/api/show"))
            .header("content-type", "application/json")
            .timeout(Duration::from_secs(5))
            .body(json!({ "model": model }).to_string())
            .send()
            .await
            .map_err(transport)?;
        let resp = check_status(resp).await?;
        let v = json_body(resp).await.map_err(|e| AiError::new(ErrorCode::Internal, format!("Unreadable model details: {e}")))?;
        let can_chat = v.get("capabilities").and_then(Value::as_array).is_some_and(|a| a.iter().any(|c| c.as_str() == Some("completion")));
        let context_length = v
            .get("model_info")
            .and_then(Value::as_object)
            .and_then(|m| m.iter().find(|(k, val)| k.ends_with(".context_length") && val.is_number()))
            .and_then(|(_, val)| val.as_u64().or_else(|| val.as_f64().map(|f| f.max(0.0) as u64)))
            .map(|n| n.min(u32::MAX as u64) as u32);
        Ok(ModelFacts { can_chat, context_length })
    }

    /// Downloads a model, calling `on_line` for each progress line. Returns once Ollama reports `success`.
    /// Re-running it resumes: Ollama keeps partly downloaded layers and verifies them.
    pub async fn pull(&self, tag: &str, on_line: &mut (dyn FnMut(PullLine) + Send)) -> Result<(), AiError> {
        let resp = self
            .http
            .post(self.url("/api/pull"))
            .header("content-type", "application/json")
            .body(json!({ "model": tag, "stream": true }).to_string())
            .send()
            .await
            .map_err(transport)?;
        let mut resp = check_status(resp).await?;
        let mut lines = Lines::default();
        let mut succeeded = false;
        loop {
            let chunk = resp.chunk().await.map_err(transport)?;
            let Some(chunk) = chunk else { break };
            for line in lines.push(&chunk) {
                let v: Value = serde_json::from_str(&line).map_err(|_| stopped_early())?;
                if let Some(e) = v.get("error").and_then(Value::as_str) {
                    return Err(classify_pull_error(e));
                }
                let status = v.get("status").and_then(Value::as_str).unwrap_or("").to_string();
                if status == "success" {
                    succeeded = true;
                }
                on_line(PullLine {
                    status,
                    digest: v.get("digest").and_then(Value::as_str).map(String::from),
                    total: v.get("total").and_then(Value::as_u64),
                    completed: v.get("completed").and_then(Value::as_u64),
                });
            }
        }
        if lines.finish().is_some() || !succeeded {
            return Err(stopped_early());
        }
        Ok(())
    }

    pub async fn embed(&self, model: &str, inputs: &[String], num_ctx: u32) -> Result<Vec<Vec<f32>>, AiError> {
        // `truncate: false` makes an over-long input an error instead of silently embedding only its start.
        let body = json!({ "model": model, "input": inputs, "truncate": false, "options": { "num_ctx": num_ctx } });
        let resp = self
            .http
            .post(self.url("/api/embed"))
            .header("content-type", "application/json")
            .timeout(Duration::from_secs(120))
            .body(body.to_string())
            .send()
            .await
            .map_err(transport)?;
        let resp = check_status(resp).await?;
        let v = json_body(resp).await.map_err(|e| AiError::new(ErrorCode::Internal, format!("Unreadable embedding reply: {e}")))?;
        let out: Vec<Vec<f32>> = serde_json::from_value(v.get("embeddings").cloned().unwrap_or(Value::Null))
            .map_err(|e| AiError::new(ErrorCode::Internal, format!("Unreadable embedding reply: {e}")))?;
        if out.len() != inputs.len() {
            return Err(AiError::new(ErrorCode::Internal, "The local AI returned the wrong number of embeddings."));
        }
        Ok(out)
    }

    pub async fn chat(
        &self,
        model: &str,
        messages: &[ChatMessage],
        params: &ChatParams,
        on_event: &mut (dyn FnMut(ChatEvent) + Send),
    ) -> Result<(), AiError> {
        let mut options = json!({ "num_ctx": params.num_ctx, "num_predict": params.num_predict });
        if let Some(t) = params.temperature {
            options["temperature"] = json!(t);
        }
        // `think: false` keeps hybrid-reasoning models from streaming their reasoning into the answer.
        let mut body = json!({ "model": model, "messages": messages, "stream": true, "think": false, "options": options });
        let known = self.no_think.lock().unwrap_or_else(|e| e.into_inner()).contains(model);
        if known {
            body.as_object_mut().expect("the chat body is an object").remove("think");
        }
        let mut resp = self.post_chat(&body).await?;
        if !known && resp.status().as_u16() == 400 {
            // Some models reject `think` outright; ask again once without it.
            let text = resp.text().await.unwrap_or_default();
            if !text.to_lowercase().contains("think") {
                return Err(status_error(400, &text));
            }
            body.as_object_mut().expect("the chat body is an object").remove("think");
            resp = self.post_chat(&body).await?;
            if resp.status().is_success() {
                self.no_think.lock().unwrap_or_else(|e| e.into_inner()).insert(model.to_string());
            }
        }
        let mut resp = check_status(resp).await?;
        let mut lines = Lines::default();
        let mut done = false;
        loop {
            let chunk = resp.chunk().await.map_err(transport)?;
            let Some(chunk) = chunk else { break };
            for line in lines.push(&chunk) {
                let v: Value = serde_json::from_str(&line).map_err(|_| stopped_early())?;
                if let Some(e) = v.get("error").and_then(Value::as_str) {
                    return Err(AiError::new(ErrorCode::Unavailable, format!("The local AI stopped: {e}")));
                }
                if let Some(text) = v.pointer("/message/content").and_then(Value::as_str)
                    && !text.is_empty()
                {
                    on_event(ChatEvent::Text(text.to_string()));
                }
                if v.get("done").and_then(Value::as_bool) == Some(true) {
                    done = true;
                    on_event(ChatEvent::Done {
                        prompt_tokens: v.get("prompt_eval_count").and_then(Value::as_u64).unwrap_or(0),
                        output_tokens: v.get("eval_count").and_then(Value::as_u64).unwrap_or(0),
                        reason: v.get("done_reason").and_then(Value::as_str).unwrap_or("stop").to_string(),
                    });
                }
            }
        }
        if lines.finish().is_some() || !done {
            return Err(stopped_early());
        }
        Ok(())
    }
}

impl OllamaClient {
    async fn post_chat(&self, body: &Value) -> Result<reqwest::Response, AiError> {
        self.http
            .post(self.url("/api/chat"))
            .header("content-type", "application/json")
            .body(body.to_string())
            .send()
            .await
            .map_err(transport)
    }
}

async fn json_body(resp: reqwest::Response) -> Result<Value, String> {
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

fn stopped_early() -> AiError {
    AiError::new(ErrorCode::OllamaStopped, "The local AI stopped before it finished.")
}

fn transport(e: reqwest::Error) -> AiError {
    if e.is_connect() || e.is_timeout() || e.is_request() || e.is_body() || e.is_decode() {
        AiError::new(ErrorCode::OllamaStopped, "Can't reach the local AI. It may have been closed.")
    } else {
        AiError::new(ErrorCode::Internal, "Unexpected problem talking to the local AI.")
    }
}

async fn check_status(resp: reqwest::Response) -> Result<reqwest::Response, AiError> {
    let status = resp.status();
    if status.is_success() {
        return Ok(resp);
    }
    let body = resp.text().await.unwrap_or_default();
    Err(status_error(status.as_u16(), &body))
}

fn status_error(status: u16, body: &str) -> AiError {
    let msg = serde_json::from_str::<Value>(body).ok().and_then(|v| v.get("error")?.as_str().map(String::from)).unwrap_or_else(|| body.to_string());
    if status == 404 {
        AiError::new(ErrorCode::ModelUnavailable, "The local AI model isn't installed.").with_detail(msg)
    } else {
        AiError::new(ErrorCode::Unavailable, "The local AI could not answer.").with_detail(msg)
    }
}

/// Turns Ollama's raw pull error text into something the UI can explain in plain words. The raw text is kept as
/// `detail` for the "details" disclosure.
pub fn classify_pull_error(raw: &str) -> AiError {
    let l = raw.to_lowercase();
    let (code, msg) = if ["no such host", "dial tcp", "i/o timeout", "network is unreachable", "no route to host", "connection reset", "timeout", "tls", "eof"]
        .iter()
        .any(|k| l.contains(k))
    {
        (ErrorCode::Offline, "Couldn't download. Check that you're online, then try again; the download picks up where it stopped.")
    } else if ["no space left", "disk full", "not enough space", "insufficient"].iter().any(|k| l.contains(k)) {
        (ErrorCode::DiskFull, "There isn't enough free disk space for the download.")
    } else if l.contains("file does not exist") || l.contains("not found") {
        (ErrorCode::ModelUnavailable, "This model isn't available to download right now.")
    } else {
        (ErrorCode::PullFailed, "The download didn't finish.")
    };
    AiError::new(code, msg).with_detail(raw.to_string())
}
