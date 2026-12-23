//! Hardening of the main window, so a hostile extension frame cannot use the webview itself against the app.
//! Found by the sandbox spike (macOS, Windows, Linux): CSP does not stop WebRTC from carrying data out, and a frame
//! could ask the app to navigate or open windows. The measures are layered; each one is a backstop for the others.
//!
//! 1. WebRTC is removed from **every** frame before any page script runs (`initialization_script_for_all_frames`).
//! 2. The window may navigate only to the app's own origins (and the dev server in debug builds).
//! 3. No new windows open from the page.
//!
//! Extension frames are also sandboxed and CSP-restricted (see `scheme.rs`); this file covers what those cannot.

use tauri::{Url, WebviewWindow, WebviewWindowBuilder};

/// Run before any script in every frame. It replaces the WebRTC constructors with non-writable `undefined`, so there is
/// nothing to open a peer connection with. (WebRTC ignores CSP and can reach any host, so denying it is the fix.)
pub const REMOVE_WEBRTC_JS: &str = "for (const k of ['RTCPeerConnection','webkitRTCPeerConnection','RTCDataChannel','RTCSessionDescription','RTCIceCandidate','RTCRtpSender','RTCRtpReceiver']) { try { Object.defineProperty(window, k, { value: undefined, configurable: false, writable: false }); } catch (e) {} }";

/// The app dev server, used only in debug builds.
const DEV_HOST: &str = "localhost";
const DEV_PORT: u16 = 1420;

/// Whether the window may navigate to `url`. Anything else (a web address, a file, a script URL) is refused.
pub fn navigation_allowed(url: &Url, dev: bool) -> bool {
    match url.scheme() {
        // The app's own pages on macOS and Linux, extension frames, and the inert documents the app uses.
        "tauri" | "ext" | "about" | "data" | "blob" => true,
        // Windows serves the same things over http on reserved hostnames.
        "http" | "https" => {
            matches!(url.host_str(), Some("tauri.localhost") | Some("ext.localhost") | Some("ipc.localhost")) && url.port().is_none()
                || (dev && url.scheme() == "http" && url.host_str() == Some(DEV_HOST) && url.port() == Some(DEV_PORT))
        }
        _ => false,
    }
}

/// Builds the main window from `tauri.conf.json` (which sets `create: false`) with the hardening applied.
pub fn build_main_window(app: &tauri::App) -> tauri::Result<WebviewWindow> {
    let config = app.config().app.windows.first().cloned().ok_or_else(|| tauri::Error::WindowNotFound)?;
    let dev = cfg!(debug_assertions);
    WebviewWindowBuilder::from_config(app.handle(), &config)?
        .initialization_script_for_all_frames(REMOVE_WEBRTC_JS)
        .on_navigation(move |u| navigation_allowed(u, dev))
        .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(u: &str, dev: bool) -> bool {
        navigation_allowed(&Url::parse(u).unwrap(), dev)
    }

    #[test]
    fn the_apps_own_pages_and_extension_frames_may_load() {
        for u in ["tauri://localhost/", "tauri://localhost/books", "ext://localhost/com.example.x/1.0.0/index.html", "about:blank", "data:text/html,hi", "blob:tauri://localhost/abc", "http://tauri.localhost/", "http://tauri.localhost/books?x=1", "https://tauri.localhost/", "http://ext.localhost/com.example.x/1.0.0/index.html", "http://ipc.localhost/cmd"] {
            assert!(ok(u, false), "{u}");
        }
    }

    #[test]
    fn everything_else_is_refused() {
        for u in [
            "https://example.com/", "http://example.com/?d=secret", "http://localhost:1420/", "http://127.0.0.1/", "http://127.0.0.1:1420/", "https://evil.test/tauri.localhost",
            "http://tauri.localhost.evil.test/", "http://evil.test/ext.localhost", "http://tauri.localhost:8080/", "http://user@evil.test/", "ftp://example.com/", "file:///etc/passwd",
            "javascript:alert(1)", "ws://example.com/", "wss://tauri.localhost/", "ipc://localhost/x", "chrome://settings", "view-source:https://example.com",
        ] {
            assert!(!ok(u, false), "{u}");
        }
    }

    #[test]
    fn the_dev_server_is_allowed_only_in_debug_builds_and_only_at_its_own_port() {
        assert!(ok("http://localhost:1420/", true));
        assert!(ok("http://localhost:1420/books", true));
        assert!(!ok("http://localhost:1420/", false));
        assert!(!ok("http://localhost:3000/", true));
        assert!(!ok("http://localhost/", true));
        assert!(!ok("https://localhost:1420/", true));
        assert!(!ok("http://127.0.0.1:1420/", true));
    }

    #[test]
    fn the_webrtc_script_covers_every_constructor_the_spike_found() {
        for name in ["RTCPeerConnection", "webkitRTCPeerConnection", "RTCDataChannel", "RTCSessionDescription", "RTCIceCandidate", "RTCRtpSender", "RTCRtpReceiver"] {
            assert!(REMOVE_WEBRTC_JS.contains(name), "{name}");
        }
        assert!(REMOVE_WEBRTC_JS.contains("configurable: false") && REMOVE_WEBRTC_JS.contains("writable: false"));
    }

    #[test]
    fn the_main_window_is_built_in_code_and_not_also_by_the_config() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../../tauri.conf.json")).unwrap();
        let w = &conf["app"]["windows"][0];
        assert_eq!(w["create"], serde_json::json!(false), "a window made from the config would skip the hardening");
        assert!(w.get("label").is_none() || w["label"] == "main", "the capability and the app refer to the window as `main`");
    }
}
