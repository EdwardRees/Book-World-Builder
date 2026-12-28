//! Tests run the real client and service against a mock Ollama on a loopback socket that streams chunked NDJSON the way
//! Ollama does, including mid-stream error lines, pauses and dropped connections. Nothing is downloaded.

use super::client::*;
use super::models::{self, GIB};
use super::service::*;
use super::{AiError, ErrorCode};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn block_on<F: std::future::Future>(f: F) -> F::Output {
    tauri::async_runtime::block_on(f)
}

// ---------------------------------------------------------------- the mock

enum Part {
    Chunk(String),
    Pause(u64),
    /// Close the socket without finishing the chunked body.
    Drop,
}

enum Reply {
    Json(u16, Value),
    Text(u16, &'static str),
    Stream(Vec<Part>),
}

fn lines(vals: &[Value]) -> Reply {
    Reply::Stream(vals.iter().map(|v| Part::Chunk(format!("{v}\n"))).collect())
}

struct Mock {
    port: u16,
    seen: Arc<Mutex<Vec<(String, Value)>>>,
}

impl Mock {
    fn start(handler: impl Fn(&str, &Value) -> Reply + Send + Sync + 'static) -> Mock {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen: Arc<Mutex<Vec<(String, Value)>>> = Arc::default();
        let (seen2, handler) = (seen.clone(), Arc::new(handler));
        std::thread::spawn(move || {
            for conn in listener.incoming().flatten() {
                let (seen, handler) = (seen2.clone(), handler.clone());
                std::thread::spawn(move || serve(conn, seen, handler));
            }
        });
        Mock { port, seen }
    }
    fn endpoint(&self) -> Endpoint {
        Endpoint::local(self.port)
    }
    fn requests_to(&self, path: &str) -> Vec<Value> {
        self.seen.lock().unwrap().iter().filter(|(p, _)| p == path).map(|(_, b)| b.clone()).collect()
    }
    fn count(&self) -> usize {
        self.seen.lock().unwrap().len()
    }
}

type Seen = Arc<Mutex<Vec<(String, Value)>>>;
type Handler = Arc<dyn Fn(&str, &Value) -> Reply + Send + Sync>;

fn serve(mut c: std::net::TcpStream, seen: Seen, handler: Handler) {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    let head_end = loop {
        let n = c.read(&mut tmp).unwrap_or(0);
        if n == 0 {
            return;
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let path = head.split_whitespace().nth(1).unwrap_or("/").to_string();
    let len = head
        .lines()
        .find_map(|l| l.to_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap_or(0)))
        .unwrap_or(0);
    while buf.len() < head_end + len {
        let n = c.read(&mut tmp).unwrap_or(0);
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
    }
    let body: Value = serde_json::from_slice(&buf[head_end..]).unwrap_or(Value::Null);
    seen.lock().unwrap().push((path.clone(), body.clone()));
    let status_line = |s: u16| format!("HTTP/1.1 {s} X\r\nConnection: close\r\n");
    match handler(&path, &body) {
        Reply::Json(s, v) => {
            let b = v.to_string();
            let _ = c.write_all(format!("{}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{b}", status_line(s), b.len()).as_bytes());
        }
        Reply::Text(s, t) => {
            let _ = c.write_all(format!("{}Content-Length: {}\r\n\r\n{t}", status_line(s), t.len()).as_bytes());
        }
        Reply::Stream(parts) => {
            let _ = c.write_all(format!("{}Content-Type: application/x-ndjson\r\nTransfer-Encoding: chunked\r\n\r\n", status_line(200)).as_bytes());
            for p in parts {
                match p {
                    Part::Chunk(s) => {
                        if c.write_all(format!("{:x}\r\n{s}\r\n", s.len()).as_bytes()).is_err() {
                            return;
                        }
                        let _ = c.flush();
                    }
                    Part::Pause(ms) => std::thread::sleep(Duration::from_millis(ms)),
                    Part::Drop => return, // socket closes here, body unfinished
                }
            }
            let _ = c.write_all(b"0\r\n\r\n");
        }
    }
}

// ------------------------------------------------------------ the machine

struct Fake {
    ram: u64,
    disk: Option<u64>,
    installed: bool,
    started: Arc<AtomicBool>,
}

impl Fake {
    fn new(ram_gib: u64) -> Fake {
        Fake { ram: ram_gib * GIB, disk: Some(500 * GIB), installed: true, started: Arc::default() }
    }
}

impl Machine for Fake {
    fn total_ram_bytes(&self) -> u64 {
        self.ram
    }
    fn free_disk_bytes(&self) -> Option<u64> {
        self.disk
    }
    fn ollama_installed(&self) -> bool {
        self.installed
    }
    fn start_ollama(&self) -> bool {
        self.started.store(true, Ordering::SeqCst);
        true
    }
}

struct Tmp(PathBuf);
impl Tmp {
    fn new() -> Tmp {
        let p = std::env::temp_dir().join(format!("inkally-localai-{}", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(&p).unwrap();
        Tmp(p)
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn svc(mock: &Mock, machine: Fake) -> (LocalAi, Tmp) {
    let t = Tmp::new();
    (LocalAi::new(t.0.clone(), Ok(mock.endpoint()), Box::new(machine)), t)
}

const EMBED: &str = "nomic-embed-text:v1.5";
const CHAT_4B: &str = "qwen3:4b-instruct-2507-q4_K_M";

fn tags(models: &[(&str, &str)]) -> Reply {
    Reply::Json(200, json!({ "models": models.iter().map(|(n, d)| json!({ "name": n, "digest": d, "size": 1 })).collect::<Vec<_>>() }))
}

/// A server that is up, current, and has the given models.
fn server_with(models: &'static [(&'static str, &'static str)]) -> Mock {
    Mock::start(move |path, _| match path {
        "/api/version" => Reply::Json(200, json!({ "version": "0.40.21" })),
        "/api/tags" => tags(models),
        _ => Reply::Json(404, json!({ "error": "no" })),
    })
}

fn closed_port() -> Endpoint {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    drop(l);
    Endpoint::local(port)
}

// --------------------------------------------------------------- endpoint

#[test]
fn endpoint_defaults_to_the_local_ollama_port() {
    assert_eq!(Endpoint::from_env_value(None).unwrap().base_url(), "http://127.0.0.1:11434");
    assert_eq!(Endpoint::from_env_value(Some("  ")).unwrap().base_url(), "http://127.0.0.1:11434");
}

#[test]
fn endpoint_accepts_the_forms_ollama_itself_accepts_when_they_mean_this_computer() {
    let ok = |s: &str| Endpoint::parse(s).unwrap().base_url();
    assert_eq!(ok("localhost"), "http://127.0.0.1:11434");
    assert_eq!(ok("127.0.0.1:11500"), "http://127.0.0.1:11500");
    assert_eq!(ok("http://localhost:9/"), "http://127.0.0.1:9");
    assert_eq!(ok("0.0.0.0:11434"), "http://127.0.0.1:11434", "a server bound to all interfaces is reached locally");
    assert_eq!(ok("0.0.0.0"), "http://127.0.0.1:11434");
    assert_eq!(ok("[::1]:11434"), "http://[::1]:11434");
    assert_eq!(ok("[::]:7"), "http://[::1]:7");
    assert_eq!(ok("::1"), "http://[::1]:11434");
    assert_eq!(ok("127.5.5.5"), "http://127.5.5.5:11434", "all of 127.0.0.0/8 is loopback");
}

#[test]
fn endpoint_refuses_anything_that_is_not_this_computer() {
    for bad in [
        "192.168.1.20:11434", "10.0.0.5", "8.8.8.8", "example.com", "example.com:11434", "ollama.local", "https://127.0.0.1:11434",
        "http://evil.example/", "ftp://127.0.0.1", "[2001:db8::1]:11434", "127.0.0.1:notaport", "127.0.0.1:99999", "localhost.evil.com",
        "[::1", "169.254.169.254",
    ] {
        let e = Endpoint::parse(bad).unwrap_err();
        assert_eq!(e.code, ErrorCode::RemoteEndpoint, "{bad}");
    }
}

#[test]
fn versions_compare_the_way_people_write_them() {
    assert_eq!(parse_version("0.40.21"), Some((0, 40, 21)));
    assert_eq!(parse_version("v0.9.0-rc1"), Some((0, 9, 0)));
    assert_eq!(parse_version("1"), Some((1, 0, 0)));
    assert_eq!(parse_version("nonsense"), None);
    assert!(version_supported("0.9.0"));
    assert!(version_supported("0.40.21"));
    assert!(version_supported("1.0.0"));
    assert!(!version_supported("0.8.9"));
    assert!(!version_supported("garbage"));
}

#[test]
fn pull_errors_become_plain_words_and_keep_the_raw_text() {
    let c = |s: &str| classify_pull_error(s);
    assert_eq!(c("pull model manifest: Get \"https://registry.ollama.ai/v2/library/x\": dial tcp: lookup registry.ollama.ai: no such host").code, ErrorCode::Offline);
    assert_eq!(c("write /x: no space left on device").code, ErrorCode::DiskFull);
    assert_eq!(c("pull model manifest: file does not exist").code, ErrorCode::ModelUnavailable);
    assert_eq!(c("something odd").code, ErrorCode::PullFailed);
    let e = c("write /x: no space left on device");
    assert_eq!(e.detail.as_deref(), Some("write /x: no space left on device"));
    assert!(!e.message.contains("/x"), "the plain message must not carry raw paths");
}

// ----------------------------------------------------------------- probe

#[test]
fn probe_tells_down_from_not_ollama_from_up() {
    block_on(async {
        assert_eq!(OllamaClient::new(&closed_port()).probe().await, Probe::Down);
        let other = Mock::start(|_, _| Reply::Text(200, "<html>another program</html>"));
        assert_eq!(OllamaClient::new(&other.endpoint()).probe().await, Probe::NotOllama);
        let teapot = Mock::start(|_, _| Reply::Text(404, "nope"));
        assert_eq!(OllamaClient::new(&teapot.endpoint()).probe().await, Probe::NotOllama);
        let up = server_with(&[]);
        assert_eq!(OllamaClient::new(&up.endpoint()).probe().await, Probe::Up { version: "0.40.21".into() });
    });
}

// ---------------------------------------------------------------- status

#[test]
fn a_machine_with_too_little_memory_is_a_dead_end_without_touching_the_network() {
    let m = Mock::start(|_, _| Reply::Text(500, "should not be called"));
    let (ai, _t) = svc(&m, Fake::new(4));
    match block_on(ai.status()) {
        AiStatus::Unavailable { why: Unavailable::TooLittleMemory { ram_gb, needed_gb } } => {
            assert_eq!(ram_gb, 4.0);
            assert_eq!(needed_gb, 7.0);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(m.count(), 0);
}

#[test]
fn a_remote_endpoint_is_reported_not_used() {
    let t = Tmp::new();
    let ai = LocalAi::new(t.0.clone(), Endpoint::parse("192.168.1.9"), Box::new(Fake::new(16)));
    assert_eq!(block_on(ai.status()), AiStatus::Unavailable { why: Unavailable::RemoteEndpoint });
    let r = block_on(ai.embed(HOST_CALLER, vec!["x".into()], EmbedKind::Query));
    assert_eq!(r.unwrap_err().code, ErrorCode::RemoteEndpoint);
}

#[test]
fn not_installed_and_not_running_are_different_steps() {
    let t = Tmp::new();
    let mut f = Fake::new(16);
    f.installed = false;
    let ai = LocalAi::new(t.0.clone(), Ok(closed_port()), Box::new(f));
    assert_eq!(block_on(ai.status()), AiStatus::NeedsSetup { step: SetupStep::InstallOllama { download_url: DOWNLOAD_URL.into() } });
    let ai = LocalAi::new(t.0.clone(), Ok(closed_port()), Box::new(Fake::new(16)));
    assert_eq!(block_on(ai.status()), AiStatus::NeedsSetup { step: SetupStep::StartOllama { can_auto_start: true } });
}

#[test]
fn start_ollama_asks_the_machine_to_start_it() {
    let t = Tmp::new();
    let f = Fake::new(16);
    let flag = f.started.clone();
    let ai = LocalAi::new(t.0.clone(), Ok(closed_port()), Box::new(f));
    assert!(ai.start_ollama());
    assert!(flag.load(Ordering::SeqCst));
}

#[test]
fn an_old_ollama_is_asked_to_update_and_another_program_on_the_port_is_reported() {
    let old = Mock::start(|_, _| Reply::Json(200, json!({ "version": "0.5.1" })));
    let (ai, _t) = svc(&old, Fake::new(16));
    assert_eq!(
        block_on(ai.status()),
        AiStatus::NeedsSetup { step: SetupStep::UpdateOllama { found: "0.5.1".into(), download_url: DOWNLOAD_URL.into() } }
    );
    let other = Mock::start(|_, _| Reply::Text(200, "hello"));
    let (ai, _t) = svc(&other, Fake::new(16));
    assert_eq!(block_on(ai.status()), AiStatus::Unavailable { why: Unavailable::PortInUse });
}

#[test]
fn status_lists_only_the_models_still_missing() {
    let m = server_with(&[]);
    let (ai, _t) = svc(&m, Fake::new(8));
    match block_on(ai.status()) {
        AiStatus::NeedsSetup { step: SetupStep::DownloadModels { models, total_bytes, free_disk_bytes } } => {
            assert_eq!(models.iter().map(|m| m.role).collect::<Vec<_>>(), vec![Role::Embedding, Role::Chat]);
            assert_eq!(total_bytes, 274_302_030 + 2_497_293_316);
            assert_eq!(free_disk_bytes, Some(500 * GIB));
        }
        other => panic!("{other:?}"),
    }
    let m = server_with(&[(EMBED, "sha256:aaa")]);
    let (ai, _t) = svc(&m, Fake::new(8));
    match block_on(ai.status()) {
        AiStatus::NeedsSetup { step: SetupStep::DownloadModels { models, .. } } => assert_eq!(models.len(), 1),
        other => panic!("{other:?}"),
    }
}

#[test]
fn ready_carries_an_opaque_id_that_changes_when_the_model_files_change() {
    let id = |digest: &'static str| {
        let digests: &'static [(&str, &str)] = Box::leak(Box::new([(EMBED, digest), (CHAT_4B, "sha256:chat")]));
        let m = server_with(digests);
        let (ai, _t) = svc(&m, Fake::new(8));
        match block_on(ai.status()) {
            AiStatus::Ready { embedding_id } => embedding_id,
            other => panic!("{other:?}"),
        }
    };
    let a = id("sha256:one");
    assert_eq!(a, id("sha256:one"), "stable for the same files");
    assert_ne!(a, id("sha256:two"), "a re-pulled or updated model invalidates old indexes");
    assert_eq!(a.len(), 16);
    assert!(!a.contains("nomic") && !a.contains("one"), "the id must not reveal the model");
}

#[test]
fn status_serialises_in_the_shape_the_setup_screen_reads() {
    let s = serde_json::to_value(AiStatus::NeedsSetup { step: SetupStep::InstallOllama { download_url: "u".into() } }).unwrap();
    assert_eq!(s, json!({ "state": "needs_setup", "step": "install_ollama", "download_url": "u" }));
    let s = serde_json::to_value(AiStatus::Unavailable { why: Unavailable::TooLittleMemory { ram_gb: 4.0, needed_gb: 7.0 } }).unwrap();
    assert_eq!(s, json!({ "state": "unavailable", "reason": "too_little_memory", "ram_gb": 4.0, "needed_gb": 7.0 }));
    let s = serde_json::to_value(AiStatus::Ready { embedding_id: "x".into() }).unwrap();
    assert_eq!(s, json!({ "state": "ready", "embedding_id": "x" }));
}

// ------------------------------------------------------------------ pull

fn pull_all(ai: &LocalAi) -> (Result<(), AiError>, Vec<PullEvent>) {
    let mut ev = Vec::new();
    let r = block_on(ai.pull_missing(&mut |e| ev.push(e)));
    (r, ev)
}

/// A server that serves pulls (given by `pull`) and, once both pulls have succeeded, lists both models.
fn pulling_server(pull: impl Fn(&str) -> Reply + Send + Sync + 'static) -> Mock {
    let pulled = Arc::new(Mutex::new(0u32));
    Mock::start(move |path, body| match path {
        "/api/version" => Reply::Json(200, json!({ "version": "0.40.21" })),
        "/api/tags" => {
            if *pulled.lock().unwrap() >= 2 {
                tags(&[(EMBED, "sha256:e"), (CHAT_4B, "sha256:c")])
            } else {
                tags(&[])
            }
        }
        "/api/pull" => {
            let r = pull(body["model"].as_str().unwrap());
            *pulled.lock().unwrap() += 1;
            r
        }
        _ => Reply::Json(404, json!({})),
    })
}

fn ok_pull(_model: &str) -> Reply {
    lines(&[
        json!({ "status": "pulling manifest" }),
        json!({ "status": "pulling aaa", "digest": "aaa", "total": 100, "completed": 0 }),
        json!({ "status": "pulling aaa", "digest": "aaa", "total": 100, "completed": 60 }),
        json!({ "status": "pulling aaa", "digest": "aaa", "total": 100, "completed": 100 }),
        json!({ "status": "verifying sha256 digest" }),
        json!({ "status": "writing manifest" }),
        json!({ "status": "success" }),
    ])
}

#[test]
fn a_full_setup_downloads_both_models_and_reports_one_overall_bar() {
    let m = pulling_server(ok_pull);
    let (ai, t) = svc(&m, Fake::new(8));
    let (r, ev) = pull_all(&ai);
    r.unwrap();
    assert_eq!(*ev.last().unwrap(), PullEvent::Done);
    let done: Vec<_> = ev.iter().filter_map(|e| if let PullEvent::ModelDone { role } = e { Some(*role) } else { None }).collect();
    assert_eq!(done, vec![Role::Embedding, Role::Chat], "the small embedding model first");
    let pulled: Vec<String> = m.requests_to("/api/pull").iter().map(|b| b["model"].as_str().unwrap().to_string()).collect();
    assert_eq!(pulled, vec![EMBED, CHAT_4B]);
    let total = 274_302_030 + 2_497_293_316;
    let mut last = 0;
    for e in &ev {
        if let PullEvent::Progress { overall_completed, overall_total, completed, total: t_, .. } = e {
            assert_eq!(*overall_total, total);
            assert!(*overall_completed >= last, "the overall bar never goes backwards");
            assert!(overall_completed <= overall_total);
            assert!(completed <= t_);
            last = *overall_completed;
        }
    }
    assert!(ev.iter().any(|e| matches!(e, PullEvent::Progress { phase: Phase::Preparing, .. })));
    assert!(ev.iter().any(|e| matches!(e, PullEvent::Progress { phase: Phase::Downloading, .. })));
    assert!(ev.iter().any(|e| matches!(e, PullEvent::Progress { phase: Phase::Verifying, .. })));
    // the choice is remembered, outside the database
    let saved = std::fs::read_to_string(t.0.join("local_ai.json")).unwrap();
    assert!(saved.contains(EMBED) && saved.contains(CHAT_4B));
    assert!(matches!(block_on(ai.status()), AiStatus::Ready { .. }));
}

#[test]
fn only_what_is_missing_is_downloaded() {
    let m = Mock::start(|path, body| match path {
        "/api/version" => Reply::Json(200, json!({ "version": "0.40.21" })),
        "/api/tags" => tags(&[(EMBED, "sha256:e")]),
        "/api/pull" => {
            assert_eq!(body["model"], CHAT_4B);
            ok_pull("")
        }
        _ => Reply::Json(404, json!({})),
    });
    let (ai, _t) = svc(&m, Fake::new(8));
    // the listing never gains the chat model in this mock, so verification fails, but only one pull must be asked
    let (r, _) = pull_all(&ai);
    assert_eq!(r.unwrap_err().code, ErrorCode::PullFailed);
    assert_eq!(m.requests_to("/api/pull").len(), 1);
}

#[test]
fn an_error_line_inside_a_200_stream_fails_the_download_in_plain_words() {
    let m = pulling_server(|_| {
        lines(&[
            json!({ "status": "pulling manifest" }),
            json!({ "error": "pull model manifest: Get \"https://registry.ollama.ai\": dial tcp: lookup registry.ollama.ai: no such host" }),
        ])
    });
    let (ai, _t) = svc(&m, Fake::new(8));
    let (r, ev) = pull_all(&ai);
    let e = r.unwrap_err();
    assert_eq!(e.code, ErrorCode::Offline);
    assert!(e.detail.unwrap().contains("no such host"));
    assert!(!ev.contains(&PullEvent::Done));
}

#[test]
fn a_dropped_connection_or_a_stream_with_no_success_is_a_failure_not_a_pass() {
    let m = pulling_server(|_| {
        Reply::Stream(vec![
            Part::Chunk(format!("{}\n", json!({ "status": "pulling aaa", "digest": "aaa", "total": 100, "completed": 10 }))),
            Part::Drop,
        ])
    });
    let (ai, _t) = svc(&m, Fake::new(8));
    assert_eq!(pull_all(&ai).0.unwrap_err().code, ErrorCode::OllamaStopped);

    let m = pulling_server(|_| lines(&[json!({ "status": "pulling manifest" })])); // clean end, no `success`
    let (ai, _t) = svc(&m, Fake::new(8));
    assert_eq!(pull_all(&ai).0.unwrap_err().code, ErrorCode::OllamaStopped);

    let m = pulling_server(|_| Reply::Stream(vec![Part::Chunk("{\"status\":\"succ".into())])); // cut mid-line
    let (ai, _t) = svc(&m, Fake::new(8));
    assert_eq!(pull_all(&ai).0.unwrap_err().code, ErrorCode::OllamaStopped);
}

#[test]
fn not_enough_disk_is_caught_before_anything_is_downloaded() {
    let m = pulling_server(ok_pull);
    let mut f = Fake::new(8);
    f.disk = Some(2 * GIB);
    let (ai, _t) = svc(&m, f);
    let e = pull_all(&ai).0.unwrap_err();
    assert_eq!(e.code, ErrorCode::DiskFull);
    assert!(e.message.contains("GB"), "{}", e.message);
    assert!(m.requests_to("/api/pull").is_empty());
}

#[test]
fn an_unknown_disk_size_does_not_block_the_download() {
    let m = pulling_server(ok_pull);
    let mut f = Fake::new(8);
    f.disk = None;
    let (ai, _t) = svc(&m, f);
    pull_all(&ai).0.unwrap();
}

#[test]
fn a_download_with_ollama_closed_says_so() {
    let t = Tmp::new();
    let ai = LocalAi::new(t.0.clone(), Ok(closed_port()), Box::new(Fake::new(8)));
    assert_eq!(pull_all(&ai).0.unwrap_err().code, ErrorCode::OllamaStopped);
}

#[test]
fn progress_is_throttled_so_the_screen_is_not_flooded() {
    let m = pulling_server(|_| {
        let mut v: Vec<Value> = vec![json!({ "status": "pulling manifest" })];
        for i in 0..=2000u64 {
            v.push(json!({ "status": "pulling aaa", "digest": "aaa", "total": 2000, "completed": i }));
        }
        v.push(json!({ "status": "success" }));
        lines(&v)
    });
    let (ai, _t) = svc(&m, Fake::new(8));
    let (r, ev) = pull_all(&ai);
    r.unwrap();
    let progress = ev.iter().filter(|e| matches!(e, PullEvent::Progress { .. })).count();
    assert!(progress < 400, "{progress} progress events for 4000 lines");
}

#[test]
fn a_cancelled_download_can_be_started_again() {
    // first attempt: the server stalls mid-stream, the task is aborted; second attempt succeeds
    let attempt = Arc::new(Mutex::new(0));
    let a2 = attempt.clone();
    let m = pulling_server(move |model| {
        let mut n = a2.lock().unwrap();
        if *n == 0 && model == EMBED {
            *n += 1;
            Reply::Stream(vec![
                Part::Chunk(format!("{}\n", json!({ "status": "pulling aaa", "digest": "aaa", "total": 100, "completed": 10 }))),
                Part::Pause(3000),
            ])
        } else {
            ok_pull(model)
        }
    });
    let t = Tmp::new();
    let ai = Arc::new(LocalAi::new(t.0.clone(), Ok(m.endpoint()), Box::new(Fake::new(8))));
    let ai2 = ai.clone();
    let h = tauri::async_runtime::spawn(async move { ai2.pull_missing(&mut |_| {}).await });
    std::thread::sleep(Duration::from_millis(600));
    h.abort();
    let started = std::time::Instant::now();
    // the model count seen by the mock only increases when a pull request is handled, so a clean restart works:
    // the stalled attempt counted once; restart both pulls
    let (r, ev) = pull_all(&ai);
    assert!(started.elapsed() < Duration::from_secs(2), "aborting must not leave the server's stall blocking the restart");
    // the mock lists models only after two pulls were handled, and the aborted one already counted, so this passes
    r.unwrap();
    assert_eq!(*ev.last().unwrap(), PullEvent::Done);
}

// ----------------------------------------------------------------- embed

fn embed_server(models_ok: bool) -> Mock {
    Mock::start(move |path, body| match path {
        "/api/embed" if models_ok => {
            let n = body["input"].as_array().map(|a| a.len()).unwrap_or(0);
            Reply::Json(200, json!({ "embeddings": (0..n).map(|i| vec![i as f32, 1.0]).collect::<Vec<_>>() }))
        }
        "/api/embed" => Reply::Json(404, json!({ "error": "model 'nomic-embed-text:v1.5' not found" })),
        _ => Reply::Json(404, json!({})),
    })
}

#[test]
fn embed_adds_the_task_prefix_for_the_kind_and_refuses_silent_truncation() {
    let m = embed_server(true);
    let (ai, _t) = svc(&m, Fake::new(8));
    let v = block_on(ai.embed(HOST_CALLER, vec!["a".into(), "b".into()], EmbedKind::Document)).unwrap();
    assert_eq!(v.len(), 2);
    block_on(ai.embed(HOST_CALLER, vec!["who is the duke?".into()], EmbedKind::Query)).unwrap();
    let reqs = m.requests_to("/api/embed");
    assert_eq!(reqs[0]["model"], EMBED);
    assert_eq!(reqs[0]["input"], json!(["search_document: a", "search_document: b"]));
    assert_eq!(reqs[1]["input"], json!(["search_query: who is the duke?"]));
    assert_eq!(reqs[0]["truncate"], json!(false), "an over-long input must fail, never be cut");
    assert_eq!(reqs[0]["options"]["num_ctx"], json!(8192));
}

#[test]
fn embed_rejects_bad_sizes_before_any_request() {
    let m = embed_server(true);
    let (ai, _t) = svc(&m, Fake::new(8));
    let e = |t: Vec<String>| block_on(ai.embed(HOST_CALLER, t, EmbedKind::Document)).unwrap_err().code;
    assert_eq!(e(vec![]), ErrorCode::InvalidParams);
    assert_eq!(e(vec!["x".into(); MAX_EMBED_TEXTS + 1]), ErrorCode::InvalidParams);
    assert_eq!(e(vec!["x".repeat(MAX_EMBED_CHARS_PER_TEXT + 1)]), ErrorCode::TooLarge);
    assert_eq!(e(vec!["x".repeat(MAX_EMBED_CHARS_PER_TEXT); 11]), ErrorCode::TooLarge, "total cap");
    block_on(ai.embed(HOST_CALLER, vec!["é".repeat(MAX_EMBED_CHARS_PER_TEXT)], EmbedKind::Document)).unwrap(); // counted in characters
    assert_eq!(m.requests_to("/api/embed").len(), 1);
}

#[test]
fn an_uninstalled_model_reads_as_not_set_up_and_never_names_the_model() {
    let m = embed_server(false);
    let (ai, _t) = svc(&m, Fake::new(8));
    let e = block_on(ai.embed(HOST_CALLER, vec!["x".into()], EmbedKind::Query)).unwrap_err();
    assert_eq!(e.code, ErrorCode::Unavailable);
    let shown = format!("{} {:?}", e.message, e.detail);
    assert!(!shown.to_lowercase().contains("nomic") && !shown.contains("qwen"), "{shown}");
}

#[test]
fn only_the_app_itself_may_call_the_service_unless_a_grant_says_otherwise() {
    use crate::extensions::manifest::Permission;
    use crate::extensions::registry::Grants;
    struct Allow(&'static str, Permission);
    impl Grants for Allow {
        fn allows(&self, caller: &str, p: Permission) -> bool {
            caller == self.0 && p == self.1
        }
    }
    let m = embed_server(true);
    let (ai, _t) = svc(&m, Fake::new(8));
    let e = block_on(ai.embed("com.example.ext", vec!["x".into()], EmbedKind::Query)).unwrap_err();
    assert_eq!(e.code, ErrorCode::PermissionDenied);
    let e = block_on(ai.chat("com.example.ext", vec![msg("user", "hi")], ChatOptions::default(), &mut |_| {})).unwrap_err();
    assert_eq!(e.code, ErrorCode::PermissionDenied);
    assert_eq!(m.count(), 0, "a refused caller must not reach Ollama");

    // With a grant for exactly `ai`, that caller gets through and no one else does.
    let (ai, _t) = svc(&m, Fake::new(8));
    let ai = ai.with_grants(Arc::new(Allow("com.example.ext", Permission::Ai)));
    assert!(block_on(ai.embed("com.example.ext", vec!["x".into()], EmbedKind::Query)).is_ok());
    assert_eq!(block_on(ai.embed("com.other.ext", vec!["x".into()], EmbedKind::Query)).unwrap_err().code, ErrorCode::PermissionDenied);
    // A grant for a different permission is not an `ai` grant.
    let (ai, _t) = svc(&m, Fake::new(8));
    let ai = ai.with_grants(Arc::new(Allow("com.example.ext", Permission::Storage)));
    assert_eq!(block_on(ai.embed("com.example.ext", vec!["x".into()], EmbedKind::Query)).unwrap_err().code, ErrorCode::PermissionDenied);
}

#[test]
fn a_wrong_number_of_embeddings_is_an_error() {
    let m = Mock::start(|_, _| Reply::Json(200, json!({ "embeddings": [[1.0]] })));
    let (ai, _t) = svc(&m, Fake::new(8));
    let e = block_on(ai.embed(HOST_CALLER, vec!["a".into(), "b".into()], EmbedKind::Document)).unwrap_err();
    assert_eq!(e.code, ErrorCode::Internal);
}

#[test]
fn embed_allows_two_at_once_per_caller_and_frees_the_slot_afterwards() {
    let m = embed_server(true);
    let (ai, _t) = svc(&m, Fake::new(8));
    let a = ai.acquire("c", false).unwrap();
    let b = ai.acquire("c", false).unwrap();
    assert_eq!(ai.acquire("c", false).err().unwrap().code, ErrorCode::RateLimited);
    assert!(ai.acquire("someone-else", false).is_ok(), "limits are per caller");
    drop(a);
    drop(b);
    assert!(ai.acquire("c", false).is_ok());
}

// ------------------------------------------------------------------ chat

fn msg(role: &str, content: &str) -> ChatMessage {
    ChatMessage { role: role.into(), content: content.into() }
}

fn chat_server(parts: impl Fn() -> Vec<Part> + Send + Sync + 'static) -> Mock {
    Mock::start(move |path, _| match path {
        "/api/chat" => Reply::Stream(parts()),
        _ => Reply::Json(404, json!({})),
    })
}

fn chunk(v: Value) -> Part {
    Part::Chunk(format!("{v}\n"))
}

fn hello_parts() -> Vec<Part> {
    vec![
        chunk(json!({ "message": { "role": "assistant", "content": "Mara " }, "done": false })),
        chunk(json!({ "message": { "role": "assistant", "content": "met the Duke." }, "done": false })),
        chunk(json!({ "message": { "role": "assistant", "content": "" }, "done": true, "done_reason": "stop", "prompt_eval_count": 120, "eval_count": 7 })),
    ]
}

#[test]
fn chat_streams_text_in_order_and_reports_token_counts() {
    let m = chat_server(hello_parts);
    let (ai, _t) = svc(&m, Fake::new(8));
    let mut got = Vec::new();
    let done = block_on(ai.chat(HOST_CALLER, vec![msg("system", "Answer from the passages."), msg("user", "When?")], ChatOptions::default(), &mut |t| got.push(t))).unwrap();
    assert_eq!(got, vec!["Mara ", "met the Duke."]);
    assert_eq!(done, ChatDone { prompt_tokens: 120, output_tokens: 7, truncated: false });
}

#[test]
fn chat_requests_never_stream_reasoning_and_always_pin_the_window_and_the_reply_length() {
    let m = chat_server(hello_parts);
    let (ai, _t) = svc(&m, Fake::new(16));
    let run = |o: ChatOptions| block_on(ai.chat(HOST_CALLER, vec![msg("user", "hi")], o, &mut |_| {})).unwrap();
    run(ChatOptions::default());
    run(ChatOptions { temperature: Some(0.2), max_tokens: Some(99_999) });
    let reqs = m.requests_to("/api/chat");
    assert_eq!(reqs[0]["model"], "qwen3:8b");
    assert_eq!(reqs[0]["think"], json!(false));
    assert_eq!(reqs[0]["stream"], json!(true));
    assert_eq!(reqs[0]["options"]["num_ctx"], json!(16384));
    assert_eq!(reqs[0]["options"]["num_predict"], json!(1024));
    assert!(reqs[0]["options"].get("temperature").is_none());
    assert_eq!(reqs[1]["options"]["num_predict"], json!(2048), "clamped");
    assert!((reqs[1]["options"]["temperature"].as_f64().unwrap() - 0.2).abs() < 1e-6);
}

#[test]
fn chat_validates_before_any_request() {
    let m = chat_server(hello_parts);
    let (ai, _t) = svc(&m, Fake::new(8));
    let go = |msgs: Vec<ChatMessage>, o: ChatOptions| block_on(ai.chat(HOST_CALLER, msgs, o, &mut |_| {})).unwrap_err().code;
    assert_eq!(go(vec![], ChatOptions::default()), ErrorCode::InvalidParams);
    assert_eq!(go(vec![msg("user", "x"); 65], ChatOptions::default()), ErrorCode::InvalidParams);
    assert_eq!(go(vec![msg("tool", "x")], ChatOptions::default()), ErrorCode::InvalidParams);
    assert_eq!(go(vec![msg("user", "x")], ChatOptions { temperature: Some(5.0), max_tokens: None }), ErrorCode::InvalidParams);
    let cap = models::choose(8 * GIB).unwrap().chat.max_input_chars();
    assert_eq!(go(vec![msg("user", &"x".repeat(cap + 1))], ChatOptions::default()), ErrorCode::TooLarge);
    assert_eq!(m.count(), 0);
    block_on(ai.chat(HOST_CALLER, vec![msg("user", &"x".repeat(cap))], ChatOptions::default(), &mut |_| {})).unwrap();
}

#[test]
fn a_prompt_that_fills_the_window_is_flagged_as_possibly_cut() {
    let m = chat_server(|| vec![chunk(json!({ "done": true, "prompt_eval_count": 8190, "eval_count": 3 }))]);
    let (ai, _t) = svc(&m, Fake::new(8));
    let d = block_on(ai.chat(HOST_CALLER, vec![msg("user", "x")], ChatOptions::default(), &mut |_| {})).unwrap();
    assert!(d.truncated);
}

#[test]
fn an_error_mid_answer_keeps_the_text_so_far_and_fails() {
    let m = chat_server(|| {
        vec![
            chunk(json!({ "message": { "content": "Mara " }, "done": false })),
            chunk(json!({ "error": "llama runner process has terminated" })),
        ]
    });
    let (ai, _t) = svc(&m, Fake::new(8));
    let mut got = Vec::new();
    let e = block_on(ai.chat(HOST_CALLER, vec![msg("user", "x")], ChatOptions::default(), &mut |t| got.push(t))).unwrap_err();
    assert_eq!(got, vec!["Mara "]);
    assert_eq!(e.code, ErrorCode::Unavailable);
}

#[test]
fn a_cut_answer_is_not_reported_as_finished() {
    let m = chat_server(|| vec![chunk(json!({ "message": { "content": "Mara " }, "done": false })), Part::Drop]);
    let (ai, _t) = svc(&m, Fake::new(8));
    let e = block_on(ai.chat(HOST_CALLER, vec![msg("user", "x")], ChatOptions::default(), &mut |_| {})).unwrap_err();
    assert_eq!(e.code, ErrorCode::OllamaStopped);
    let m = chat_server(|| vec![chunk(json!({ "message": { "content": "Mara " }, "done": false }))]); // ends cleanly, never `done`
    let (ai, _t) = svc(&m, Fake::new(8));
    let e = block_on(ai.chat(HOST_CALLER, vec![msg("user", "x")], ChatOptions::default(), &mut |_| {})).unwrap_err();
    assert_eq!(e.code, ErrorCode::OllamaStopped);
}

#[test]
fn only_one_chat_runs_per_caller_and_cancelling_frees_the_slot() {
    let m = chat_server(|| {
        vec![
            chunk(json!({ "message": { "content": "slow " }, "done": false })),
            Part::Pause(4000),
            chunk(json!({ "done": true, "prompt_eval_count": 1, "eval_count": 1 })),
        ]
    });
    let t = Tmp::new();
    let ai = Arc::new(LocalAi::new(t.0.clone(), Ok(m.endpoint()), Box::new(Fake::new(8))));
    let ai2 = ai.clone();
    let first = tauri::async_runtime::spawn(async move { ai2.chat(HOST_CALLER, vec![msg("user", "a")], ChatOptions::default(), &mut |_| {}).await });
    std::thread::sleep(Duration::from_millis(500));
    let second = block_on(ai.chat(HOST_CALLER, vec![msg("user", "b")], ChatOptions::default(), &mut |_| {}));
    assert_eq!(second.unwrap_err().code, ErrorCode::RateLimited);
    first.abort();
    std::thread::sleep(Duration::from_millis(300));
    assert!(ai.acquire(HOST_CALLER, true).is_ok(), "aborting the task must release the slot");
}

#[test]
fn chat_timeout_and_unreachable_server_report_a_stopped_ollama() {
    let t = Tmp::new();
    let ai = LocalAi::new(t.0.clone(), Ok(closed_port()), Box::new(Fake::new(8)));
    let e = block_on(ai.chat(HOST_CALLER, vec![msg("user", "x")], ChatOptions::default(), &mut |_| {})).unwrap_err();
    assert_eq!(e.code, ErrorCode::OllamaStopped);
}

#[test]
fn the_stored_plan_wins_over_the_machine_so_models_do_not_flip_flop() {
    let m = server_with(&[(EMBED, "e"), (CHAT_4B, "c")]);
    let t = Tmp::new();
    super::config::save(&t.0, &super::config::Config { embed: Some(EMBED.into()), chat: Some(CHAT_4B.into()), ..Default::default() }).unwrap();
    let ai = LocalAi::new(t.0.clone(), Ok(m.endpoint()), Box::new(Fake::new(64))); // a big machine now, but 4b is what was set up
    assert_eq!(ai.plan().unwrap().chat.tag, CHAT_4B);
    assert!(matches!(block_on(ai.status()), AiStatus::Ready { .. }));
    // a stored tag that is no longer in the table is ignored
    super::config::save(&t.0, &super::config::Config { embed: Some(EMBED.into()), chat: Some("qwen3:gone".into()), ..Default::default() }).unwrap();
    assert_eq!(ai.plan().unwrap().chat.tag, "qwen3:14b");
    // a corrupt file is the same as none
    std::fs::write(t.0.join("local_ai.json"), "{not json").unwrap();
    assert_eq!(ai.plan().unwrap().chat.tag, "qwen3:14b");
}

#[test]
fn a_stored_custom_chat_model_is_the_plan_whatever_the_ram() {
    let m = server_with(&[]);
    let t = Tmp::new();
    super::config::save(&t.0, &super::config::Config { chat: Some("llama3.1:8b".into()), chat_custom: true, chat_num_ctx: Some(8192), ..Default::default() }).unwrap();
    let ai = LocalAi::new(t.0.clone(), Ok(m.endpoint()), Box::new(Fake::new(4)));
    let p = ai.plan().unwrap();
    assert_eq!(p.chat.tag, "llama3.1:8b");
    assert_eq!(p.chat.size_bytes, None);
    assert_eq!(p.chat.num_ctx, 8192);
    assert_eq!(p.embed.tag, "nomic-embed-text:v1.5");
}

#[test]
fn a_custom_flag_without_a_window_is_ignored() {
    let m = server_with(&[]);
    let t = Tmp::new();
    super::config::save(&t.0, &super::config::Config { chat: Some("llama3.1:8b".into()), chat_custom: true, chat_num_ctx: None, ..Default::default() }).unwrap();
    let ai = LocalAi::new(t.0.clone(), Ok(m.endpoint()), Box::new(Fake::new(16)));
    assert_eq!(ai.plan().unwrap().chat.tag, "qwen3:8b");
}

// ------------------------------------------------------- live (opt-in)
// `cargo test --lib local_ai::tests::live -- --ignored --nocapture` runs these against the Ollama on this machine.
// They never download a model: they probe, list, and ask for things that do not exist.

#[test]
#[ignore = "talks to the real local Ollama"]
fn live_probe_list_and_status() {
    let ep = Endpoint::from_env_value(std::env::var("OLLAMA_HOST").ok().as_deref()).unwrap();
    let c = OllamaClient::new(&ep);
    let p = block_on(c.probe());
    println!("probe: {p:?}");
    let Probe::Up { version } = p else { panic!("start Ollama first") };
    assert!(version_supported(&version), "{version}");
    let models = block_on(c.list_models()).unwrap();
    println!("installed: {models:?}");
    let ai = LocalAi::new(std::env::temp_dir().join("inkally-live-status"), Ok(ep), Box::new(RealMachine));
    println!("plan: {:?}", ai.plan().map(|p| (p.chat.tag, p.embed.tag)));
    println!("status: {}", serde_json::to_string(&block_on(ai.status())).unwrap());
}

#[test]
#[ignore = "talks to the real local Ollama"]
fn live_error_shapes_match_what_the_client_expects() {
    let ep = Endpoint::from_env_value(std::env::var("OLLAMA_HOST").ok().as_deref()).unwrap();
    let c = OllamaClient::new(&ep);
    // an error line inside a 200 pull stream
    let e = block_on(c.pull("inkally-no-such-model-xyz", &mut |l| println!("pull line: {l:?}"))).unwrap_err();
    println!("pull error: {e:?}");
    assert_eq!(e.code, ErrorCode::ModelUnavailable);
    // a missing model on embed and chat is a 404
    let e = block_on(c.embed("inkally-no-such-model-xyz", &["a".to_string()], 2048)).unwrap_err();
    assert_eq!(e.code, ErrorCode::ModelUnavailable, "{e:?}");
    let e = block_on(c.chat("inkally-no-such-model-xyz", &[msg("user", "hi")], &ChatParams { temperature: None, num_predict: 8, num_ctx: 2048 }, &mut |_| {})).unwrap_err();
    assert_eq!(e.code, ErrorCode::ModelUnavailable, "{e:?}");
}

#[test]
#[ignore = "downloads the real models (about 9.6 GB on a 32 GB machine); run on purpose"]
fn live_full_setup_then_embed_and_chat() {
    let ep = Endpoint::from_env_value(std::env::var("OLLAMA_HOST").ok().as_deref()).unwrap();
    let t = Tmp::new();
    let ai = Arc::new(LocalAi::new(t.0.clone(), Ok(ep), Box::new(RealMachine)));
    println!("plan: {:?}", ai.plan().map(|p| (p.chat.tag, p.embed.tag)));
    println!("status before: {}", serde_json::to_string(&block_on(ai.status())).unwrap());

    // 1. pause and resume: start, abort after a few seconds, start again
    let ai2 = ai.clone();
    let h = tauri::async_runtime::spawn(async move {
        ai2.pull_missing(&mut |e| if let PullEvent::Progress { overall_completed, overall_total, phase, .. } = e { println!("  [first attempt] {phase:?} {overall_completed}/{overall_total}") }).await
    });
    std::thread::sleep(Duration::from_secs(8));
    h.abort();
    println!("-- paused (aborted) --");
    std::thread::sleep(Duration::from_secs(1));

    // 2. the real thing, to the end
    let mut last_print = std::time::Instant::now();
    let r = block_on(ai.pull_missing(&mut |e| match e {
        PullEvent::Progress { overall_completed, overall_total, phase, role, .. } => {
            if last_print.elapsed() > Duration::from_secs(10) {
                last_print = std::time::Instant::now();
                println!("  {role:?} {phase:?} {:.1}%  ({:.2} of {:.2} GB)", overall_completed as f64 * 100.0 / overall_total as f64, overall_completed as f64 / 1e9, overall_total as f64 / 1e9);
            }
        }
        other => println!("  {other:?}"),
    }));
    r.expect("the download should finish");
    let status = block_on(ai.status());
    println!("status after: {}", serde_json::to_string(&status).unwrap());
    assert!(matches!(status, AiStatus::Ready { .. }));

    // 3. a real embedding: the passage about the duke should be closer to the duke question than the unrelated one
    let docs = vec![
        "Mara first met the Duke at the winter fair in Vessen, where he bought her a lantern.".to_string(),
        "The sealed gate is known only to the Order of the Ash and to Captain Orlo.".to_string(),
    ];
    let dv = block_on(ai.embed(HOST_CALLER, docs, EmbedKind::Document)).unwrap();
    let qv = block_on(ai.embed(HOST_CALLER, vec!["When did Mara first meet the Duke?".into()], EmbedKind::Query)).unwrap();
    let cos = |a: &[f32], b: &[f32]| { let d: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum(); let n = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>().sqrt(); d / (n(a) * n(b)) };
    let (s0, s1) = (cos(&qv[0], &dv[0]), cos(&qv[0], &dv[1]));
    println!("embedding dims: {}, similarity to duke passage {s0:.3}, to gate passage {s1:.3}", qv[0].len());
    assert!(s0 > s1);

    // 4. a real chat answer, streamed
    let mut text = String::new();
    let done = block_on(ai.chat(
        HOST_CALLER,
        vec![
            msg("system", "Answer only from the passages. If they do not say, reply: I can't find that."),
            msg("user", "Passages:\n[1] Mara first met the Duke at the winter fair in Vessen, where he bought her a lantern.\n[2] The sealed gate is known only to the Order of the Ash and to Captain Orlo.\n\nQuestion: Where did Mara first meet the Duke?"),
        ],
        ChatOptions { temperature: Some(0.1), max_tokens: Some(200) },
        &mut |t| { print!("{t}"); text.push_str(&t) },
    ))
    .unwrap();
    println!("\nchat done: {done:?}");
    assert!(!text.trim().is_empty());
    assert!(!text.contains("<think>"), "reasoning must not reach the answer");
    assert!(text.to_lowercase().contains("vessen"), "{text}");
    assert!(!done.truncated);
}

// ------------------------------------------------------ model facts and think

fn show_server(reply: Value) -> Mock {
    Mock::start(move |path, _| match path {
        "/api/show" => Reply::Json(200, reply.clone()),
        _ => Reply::Json(404, json!({})),
    })
}

#[test]
fn show_reads_the_chat_capability_and_the_context_length() {
    let m = show_server(json!({ "capabilities": ["completion", "tools"], "model_info": { "llama.context_length": 131072 } }));
    let facts = block_on(OllamaClient::new(&m.endpoint()).show("m")).unwrap();
    assert_eq!(facts, ModelFacts { can_chat: true, context_length: Some(131072) });
    assert_eq!(m.requests_to("/api/show"), vec![json!({ "model": "m" })]);

    let e = show_server(json!({ "capabilities": ["embedding"], "model_info": { "bert.context_length": 2048 } }));
    let facts = block_on(OllamaClient::new(&e.endpoint()).show("m")).unwrap();
    assert!(!facts.can_chat);
}

#[test]
fn a_model_that_reports_no_context_length_gives_none() {
    let m = show_server(json!({ "capabilities": ["completion"], "model_info": {} }));
    let facts = block_on(OllamaClient::new(&m.endpoint()).show("m")).unwrap();
    assert_eq!(facts.context_length, None);
}

#[test]
fn showing_a_model_that_is_not_installed_is_model_unavailable() {
    let m = Mock::start(|_, _| Reply::Json(404, json!({ "error": "model 'x' not found" })));
    let e = block_on(OllamaClient::new(&m.endpoint()).show("x")).unwrap_err();
    assert_eq!(e.code, ErrorCode::ModelUnavailable);
}

#[test]
fn a_model_that_rejects_think_still_answers() {
    let m = Mock::start(|path, body| match path {
        "/api/chat" if body.get("think").is_some() => Reply::Json(400, json!({ "error": "\"m\" does not support thinking" })),
        "/api/chat" => Reply::Stream(hello_parts()),
        _ => Reply::Json(404, json!({})),
    });
    let mut got = Vec::new();
    block_on(OllamaClient::new(&m.endpoint()).chat("m", &[msg("user", "hi")], &ChatParams { temperature: None, num_predict: 10, num_ctx: 100 }, &mut |e| got.push(e))).unwrap();
    assert!(got.contains(&ChatEvent::Text("Mara ".into())));
    let reqs = m.requests_to("/api/chat");
    assert_eq!(reqs.len(), 2);
    assert!(reqs[0].get("think").is_some());
    assert!(reqs[1].get("think").is_none());
}

#[test]
fn a_model_that_rejected_think_is_not_asked_with_it_again() {
    let m = Mock::start(|path, body| match path {
        "/api/chat" if body.get("think").is_some() => Reply::Json(400, json!({ "error": "\"m\" does not support thinking" })),
        "/api/chat" => Reply::Stream(hello_parts()),
        _ => Reply::Json(404, json!({})),
    });
    let c = OllamaClient::new(&m.endpoint());
    let p = ChatParams { temperature: None, num_predict: 10, num_ctx: 100 };
    block_on(c.chat("m", &[msg("user", "hi")], &p, &mut |_| {})).unwrap();
    assert_eq!(m.requests_to("/api/chat").len(), 2);
    block_on(c.chat("m", &[msg("user", "hi")], &p, &mut |_| {})).unwrap();
    let reqs = m.requests_to("/api/chat");
    assert_eq!(reqs.len(), 3, "the second chat makes exactly one request");
    assert!(reqs[2].get("think").is_none());
    // another model still gets think: false first
    block_on(c.chat("other", &[msg("user", "hi")], &p, &mut |_| {})).unwrap();
    let reqs = m.requests_to("/api/chat");
    assert_eq!(reqs[3]["think"], json!(false));
    assert_eq!(reqs[3]["model"], "other");
}

#[test]
fn an_unrelated_400_or_a_failed_retry_does_not_mark_a_model_as_rejecting_think() {
    let m = Mock::start(|path, body| match (path, body["model"].as_str()) {
        ("/api/chat", Some("odd")) => Reply::Json(400, json!({ "error": "bad request" })),
        ("/api/chat", Some("broken")) if body.get("think").is_some() => Reply::Json(400, json!({ "error": "no thinking" })),
        ("/api/chat", Some("broken")) => Reply::Json(500, json!({ "error": "boom" })),
        _ => Reply::Json(404, json!({})),
    });
    let c = OllamaClient::new(&m.endpoint());
    let p = ChatParams { temperature: None, num_predict: 10, num_ctx: 100 };
    for model in ["odd", "broken"] {
        assert!(block_on(c.chat(model, &[msg("user", "hi")], &p, &mut |_| {})).is_err());
        assert!(block_on(c.chat(model, &[msg("user", "hi")], &p, &mut |_| {})).is_err());
    }
    let reqs = m.requests_to("/api/chat");
    let first_of = |model: &str| reqs.iter().filter(|r| r["model"] == model).map(|r| r.get("think").cloned()).collect::<Vec<_>>();
    assert_eq!(first_of("odd"), vec![Some(json!(false)), Some(json!(false))]);
    assert_eq!(first_of("broken"), vec![Some(json!(false)), None, Some(json!(false)), None]);
}

// ------------------------------------------------------ choosing the chat model

type Shown = &'static [(&'static str, &'static [&'static str], u64)];
const LIBRARY: Shown = &[
    ("llama3.1:8b", &["completion"], 131072),
    ("qwen3:8b", &["completion"], 40960),
    ("bge-m3", &["embedding"], 8192),
    (EMBED, &["embedding"], 2048),
    ("tiny:1", &["completion"], 2048),
    ("small:1", &["completion"], 4096),
    ("qwen3:4b-instruct-2507-q4_K_M", &["completion"], 262144),
];

/// Up and current; lists `installed` (which a test may change) and answers `/api/show` from `LIBRARY`.
fn choosing_server(installed: Arc<Mutex<Vec<&'static str>>>) -> Mock {
    Mock::start(move |path, body| match path {
        "/api/version" => Reply::Json(200, json!({ "version": "0.40.21" })),
        "/api/tags" => {
            let names: Vec<(&str, &str)> = installed.lock().unwrap().iter().map(|n| (*n, "sha256:x")).collect();
            tags(&names)
        }
        "/api/show" => match LIBRARY.iter().find(|(n, _, _)| Some(*n) == body["model"].as_str()) {
            Some((_, caps, ctx)) => Reply::Json(200, json!({ "capabilities": caps, "model_info": { "x.context_length": ctx } })),
            None => Reply::Json(404, json!({ "error": "not found" })),
        },
        _ => Reply::Json(404, json!({})),
    })
}

fn installed(names: &[&'static str]) -> Arc<Mutex<Vec<&'static str>>> {
    Arc::new(Mutex::new(names.to_vec()))
}

fn cfg_of(t: &Tmp) -> super::config::Config {
    super::config::load(&t.0)
}

#[test]
fn choices_list_installed_chat_models_with_the_recommendation_first() {
    let m = choosing_server(installed(&[EMBED, "llama3.1:8b", "qwen3:8b", "bge-m3"]));
    let (ai, _t) = svc(&m, Fake::new(16));
    let c = block_on(ai.chat_choices()).unwrap();
    let tagsv: Vec<_> = c.models.iter().map(|m| (m.tag.as_str(), m.recommended)).collect();
    assert_eq!(tagsv, vec![("qwen3:8b", true), ("llama3.1:8b", false)]);
    assert_eq!(c.selected, "qwen3:8b");
    assert!(!c.custom);
    assert_eq!(c.fell_back_from, None);
}

#[test]
fn setting_a_model_stores_its_window_capped_at_16384() {
    let m = choosing_server(installed(&[EMBED, "llama3.1:8b"]));
    let (ai, t) = svc(&m, Fake::new(16));
    block_on(ai.set_chat_model(Some("llama3.1:8b".into()))).unwrap();
    let c = cfg_of(&t);
    assert!(c.chat_custom);
    assert_eq!(c.chat.as_deref(), Some("llama3.1:8b"));
    assert_eq!(c.chat_num_ctx, Some(16384));
    assert_eq!(ai.plan().unwrap().chat.tag, "llama3.1:8b");
    let choices = block_on(ai.chat_choices()).unwrap();
    assert!(choices.custom);
    assert_eq!(choices.selected, "llama3.1:8b");
    let mut text = |_: String| {};
    let _ = block_on(ai.chat(HOST_CALLER, vec![msg("user", "hi")], ChatOptions::default(), &mut text));
    let reqs = m.requests_to("/api/chat");
    assert_eq!(reqs[0]["options"]["num_ctx"], 16384);
    assert_eq!(reqs[0]["model"], "llama3.1:8b");
}

#[test]
fn a_model_that_does_not_report_its_window_uses_the_default() {
    let m = Mock::start(|path, _| match path {
        "/api/tags" => tags(&[("a:1", "d"), ("b:1", "d")]),
        "/api/show" => Reply::Json(200, json!({ "capabilities": ["completion"], "model_info": { "a.context_length": 0 } })),
        _ => Reply::Json(404, json!({})),
    });
    let (ai, t) = svc(&m, Fake::new(16));
    block_on(ai.set_chat_model(Some("a:1".into()))).unwrap();
    assert_eq!(cfg_of(&t).chat_num_ctx, Some(8192));
}

#[test]
fn an_embedding_only_or_missing_model_cannot_be_chosen_and_nothing_changes() {
    let m = choosing_server(installed(&[EMBED, "llama3.1:8b", "bge-m3"]));
    let (ai, t) = svc(&m, Fake::new(16));
    block_on(ai.set_chat_model(Some("llama3.1:8b".into()))).unwrap();
    let before = cfg_of(&t);
    assert_eq!(block_on(ai.set_chat_model(Some("bge-m3".into()))).unwrap_err().code, ErrorCode::InvalidParams);
    assert_eq!(cfg_of(&t), before);
    assert_eq!(block_on(ai.set_chat_model(Some("nope:1".into()))).unwrap_err().code, ErrorCode::ModelUnavailable);
    assert_eq!(cfg_of(&t), before);
    assert!(block_on(ai.set_chat_model(Some(EMBED.into()))).is_err());
    assert_eq!(cfg_of(&t), before);
}

#[test]
fn clearing_the_choice_restores_the_recommendation() {
    let m = choosing_server(installed(&[EMBED, "llama3.1:8b", "qwen3:8b"]));
    let (ai, t) = svc(&m, Fake::new(16));
    super::config::save(&t.0, &super::config::Config { embed: Some(EMBED.into()), fell_back_from: Some("old:1".into()), ..Default::default() }).unwrap();
    block_on(ai.set_chat_model(Some("llama3.1:8b".into()))).unwrap();
    block_on(ai.set_chat_model(None)).unwrap();
    let c = cfg_of(&t);
    assert_eq!((c.chat, c.chat_custom, c.chat_num_ctx, c.fell_back_from), (None, false, None, None));
    assert_eq!(c.embed.as_deref(), Some(EMBED));
    assert_eq!(ai.plan().unwrap().chat.tag, "qwen3:8b");
}

#[test]
fn a_removed_custom_model_falls_back_and_says_so() {
    let inst = installed(&[EMBED, "llama3.1:8b", "qwen3:8b"]);
    let m = choosing_server(inst.clone());
    let (ai, t) = svc(&m, Fake::new(16));
    block_on(ai.set_chat_model(Some("llama3.1:8b".into()))).unwrap();
    assert!(matches!(block_on(ai.status()), AiStatus::Ready { .. }));
    *inst.lock().unwrap() = vec![EMBED, "qwen3:8b"];
    assert!(matches!(block_on(ai.status()), AiStatus::Ready { .. }));
    let c = block_on(ai.chat_choices()).unwrap();
    assert_eq!(c.fell_back_from.as_deref(), Some("llama3.1:8b"));
    assert_eq!(c.selected, "qwen3:8b");
    assert!(!c.custom);
    let cfg = cfg_of(&t);
    assert_eq!((cfg.chat_custom, cfg.chat, cfg.chat_num_ctx), (false, None, None));
    // a new pick clears the note
    *inst.lock().unwrap() = vec![EMBED, "qwen3:8b", "llama3.1:8b"];
    block_on(ai.set_chat_model(Some("llama3.1:8b".into()))).unwrap();
    assert_eq!(cfg_of(&t).fell_back_from, None);
    // and so does going back to the recommendation
    *inst.lock().unwrap() = vec![EMBED, "qwen3:8b"];
    block_on(ai.status());
    assert!(cfg_of(&t).fell_back_from.is_some());
    block_on(ai.set_chat_model(None)).unwrap();
    assert_eq!(cfg_of(&t).fell_back_from, None);
}

#[test]
fn a_removed_custom_model_with_the_recommendation_missing_shows_the_download_step() {
    let m = choosing_server(installed(&[EMBED]));
    let (ai, _t) = svc(&m, Fake::new(16));
    super::config::save(&_t.0, &super::config::Config { chat: Some("llama3.1:8b".into()), chat_custom: true, chat_num_ctx: Some(8192), ..Default::default() }).unwrap();
    match block_on(ai.status()) {
        AiStatus::NeedsSetup { step: SetupStep::DownloadModels { models, .. } } => assert_eq!(models.iter().map(|m| m.role).collect::<Vec<_>>(), vec![Role::Chat]),
        other => panic!("{other:?}"),
    }
}

#[test]
fn ready_status_still_carries_only_the_opaque_id() {
    let m = choosing_server(installed(&[EMBED, "llama3.1:8b"]));
    let (ai, _t) = svc(&m, Fake::new(16));
    block_on(ai.set_chat_model(Some("llama3.1:8b".into()))).unwrap();
    let v = serde_json::to_value(block_on(ai.status())).unwrap();
    let mut keys: Vec<_> = v.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(keys, vec!["embedding_id", "state"]);
}

#[test]
fn a_custom_chat_model_is_never_downloaded_and_pull_keeps_the_choice() {
    // the embedding model is missing; the custom chat model is installed
    let m = Mock::start(|path, _| match path {
        "/api/version" => Reply::Json(200, json!({ "version": "0.40.21" })),
        "/api/tags" => tags(&[("llama3.1:8b", "d")]),
        "/api/pull" => ok_pull(""),
        _ => Reply::Json(404, json!({})),
    });
    let (ai, t) = svc(&m, Fake::new(16));
    let custom = super::config::Config { chat: Some("llama3.1:8b".into()), chat_custom: true, chat_num_ctx: Some(8192), ..Default::default() };
    super::config::save(&t.0, &custom).unwrap();
    match block_on(ai.status()) {
        AiStatus::NeedsSetup { step: SetupStep::DownloadModels { models, .. } } => assert_eq!(models.iter().map(|m| m.role).collect::<Vec<_>>(), vec![Role::Embedding]),
        other => panic!("{other:?}"),
    }
    let _ = pull_all(&ai); // verification fails (the mock never lists the embedding model); only the requests matter
    let pulled: Vec<String> = m.requests_to("/api/pull").iter().map(|b| b["model"].as_str().unwrap().to_string()).collect();
    assert_eq!(pulled, vec![EMBED]);
    let after = cfg_of(&t);
    assert_eq!(after.chat, custom.chat);
    assert!(after.chat_custom);
    assert_eq!(after.chat_num_ctx, Some(8192));
    assert_eq!(after.embed.as_deref(), Some(EMBED));
}

#[test]
fn choosing_the_recommended_model_is_no_choice_and_keeps_the_table_window() {
    let m = choosing_server(installed(&[EMBED, "qwen3:4b-instruct-2507-q4_K_M", "llama3.1:8b"]));
    let (ai, t) = svc(&m, Fake::new(8));
    block_on(ai.set_chat_model(Some("llama3.1:8b".into()))).unwrap();
    block_on(ai.set_chat_model(Some("qwen3:4b-instruct-2507-q4_K_M".into()))).unwrap();
    let c = cfg_of(&t);
    assert_eq!((c.chat, c.chat_custom, c.chat_num_ctx), (None, false, None));
    let p = ai.plan().unwrap();
    assert_eq!((p.chat.tag.as_str(), p.chat.num_ctx), ("qwen3:4b-instruct-2507-q4_K_M", 8192));
    assert!(p.chat.size_bytes.is_some());
    assert!(!block_on(ai.chat_choices()).unwrap().custom);
}

#[test]
fn a_model_with_too_small_a_window_is_neither_listed_nor_settable() {
    let m = choosing_server(installed(&[EMBED, "tiny:1", "small:1", "llama3.1:8b"]));
    let (ai, t) = svc(&m, Fake::new(16));
    let listed: Vec<_> = block_on(ai.chat_choices()).unwrap().models.into_iter().map(|m| m.tag).collect();
    assert_eq!(listed, vec!["llama3.1:8b", "small:1"]);
    let err = block_on(ai.set_chat_model(Some("tiny:1".into()))).unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidParams);
    assert!(err.message.contains("only read a little text"), "{}", err.message);
    assert_eq!(cfg_of(&t).chat, None);
    block_on(ai.set_chat_model(Some("small:1".into()))).unwrap();
    assert_eq!(cfg_of(&t).chat_num_ctx, Some(4096));
}

// ------------------------------------------- choosing a model below the memory floor

#[test]
fn a_computer_under_the_floor_can_list_and_choose_an_installed_model() {
    let m = choosing_server(installed(&[EMBED, "llama3.1:8b", "qwen3:8b"]));
    let (ai, t) = svc(&m, Fake::new(4));
    assert!(matches!(block_on(ai.status()), AiStatus::Unavailable { why: Unavailable::TooLittleMemory { .. } }));
    let c = block_on(ai.chat_choices()).unwrap();
    let listed: Vec<_> = c.models.iter().map(|m| (m.tag.as_str(), m.recommended)).collect();
    assert_eq!(listed, vec![("llama3.1:8b", false), ("qwen3:8b", false)]);
    assert_eq!(c.selected, "");
    assert!(!c.custom);
    block_on(ai.set_chat_model(Some("qwen3:8b".into()))).unwrap();
    let cfg = cfg_of(&t);
    assert_eq!((cfg.chat_custom, cfg.chat.as_deref(), cfg.chat_num_ctx), (true, Some("qwen3:8b"), Some(16384)));
    // status moves on: the embedding model is there, so it is ready
    assert!(matches!(block_on(ai.status()), AiStatus::Ready { .. }));
    let c = block_on(ai.chat_choices()).unwrap();
    assert_eq!((c.selected.as_str(), c.custom), ("qwen3:8b", true));
}

#[test]
fn a_custom_choice_under_the_floor_only_needs_the_embedding_model() {
    let m = choosing_server(installed(&["llama3.1:8b"]));
    let (ai, _t) = svc(&m, Fake::new(4));
    block_on(ai.set_chat_model(Some("llama3.1:8b".into()))).unwrap();
    match block_on(ai.status()) {
        AiStatus::NeedsSetup { step: SetupStep::DownloadModels { models, .. } } => {
            assert_eq!(models.iter().map(|m| m.role).collect::<Vec<_>>(), vec![Role::Embedding]);
        }
        other => panic!("{other:?}"),
    }
}
