#![cfg_attr(windows, windows_subsystem = "windows")]

mod render;

use notify::{RecursiveMode, Watcher};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use serde::Deserialize;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    window::WindowBuilder,
};
use wry::{
    DragDropEvent, WebViewBuilder,
    http::{Request, Response, StatusCode, header::CONTENT_TYPE},
};

const PROTOCOL: &str = "mdv";
#[cfg(windows)]
const START_URL: &str = "http://mdv.localhost/";
#[cfg(not(windows))]
const START_URL: &str = "mdv://localhost/";

const MD_EXTS: &[&str] = &[
    "md", "markdown", "mdown", "mkd", "mkdn", "mdwn", "mdx", "txt",
];

// ---- embedded web assets ----
const INDEX_HTML: &str = include_str!("web/index.html");
const APP_JS: &str = include_str!("web/app.js");
const APP_CSS: &str = include_str!("web/app.css");
const MERMAID_JS: &str = include_str!("../assets/mermaid.min.js");
const PANZOOM_JS: &str = include_str!("../assets/svg-pan-zoom.min.js");
const HLJS_JS: &str = include_str!("../assets/highlight.min.js");
const HL_LIGHT_CSS: &str = include_str!("../assets/hl-github.min.css");
const HL_DARK_CSS: &str = include_str!("../assets/hl-github-dark.min.css");
const GH_LIGHT_CSS: &str = include_str!("../assets/gh-light.css");
const GH_DARK_CSS: &str = include_str!("../assets/gh-dark.css");

fn app_asset(name: &str) -> Option<(&'static str, &'static str)> {
    let js = "text/javascript; charset=utf-8";
    let css = "text/css; charset=utf-8";
    Some(match name {
        "app.js" => (APP_JS, js),
        "app.css" => (APP_CSS, css),
        "mermaid.min.js" => (MERMAID_JS, js),
        "svg-pan-zoom.min.js" => (PANZOOM_JS, js),
        "highlight.min.js" => (HLJS_JS, js),
        "hl-light.css" => (HL_LIGHT_CSS, css),
        "hl-dark.css" => (HL_DARK_CSS, css),
        "gh-light.css" => (GH_LIGHT_CSS, css),
        "gh-dark.css" => (GH_DARK_CSS, css),
        _ => return None,
    })
}

// ---- path helpers (used by render.rs too) ----

/// Everything except unreserved URL characters is escaped, including `/`, `\\` and `:`,
/// so a whole filesystem path travels as one opaque URL segment and decodes back exactly.
const PATH_SET: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');

/// URL under which the local file `path` is served.
pub fn abs_url(path: &Path) -> String {
    format!(
        "/__abs/{}",
        utf8_percent_encode(&path.to_string_lossy(), PATH_SET)
    )
}

fn path_from_abs_url(rest: &str) -> PathBuf {
    PathBuf::from(percent_decode_str(rest).decode_utf8_lossy().into_owned())
}

/// Canonicalize without Windows' `\\?\` verbatim prefix (which breaks URLs and looks odd in the UI).
fn canonical(p: PathBuf) -> PathBuf {
    dunce::canonicalize(&p).unwrap_or(p)
}

pub fn split_fragment(url: &str) -> (&str, Option<&str>) {
    let (no_frag, frag) = match url.find('#') {
        Some(i) => (&url[..i], Some(&url[i + 1..])),
        None => (url, None),
    };
    let no_query = match no_frag.find('?') {
        Some(i) => &no_frag[..i],
        None => no_frag,
    };
    (no_query, frag)
}

/// Resolve a (possibly percent-encoded, possibly file://) local reference against `base_dir`.
pub fn resolve_local(raw: &str, base_dir: Option<&Path>) -> Option<PathBuf> {
    if raw.is_empty() {
        return None;
    }
    let mut s = percent_decode_str(raw).decode_utf8_lossy().into_owned();
    if s.len() >= 7 && s[..7].eq_ignore_ascii_case("file://") {
        s = s[7..].to_string();
        // file:///C:/x on Windows
        if cfg!(windows) && s.starts_with('/') && s.as_bytes().get(2) == Some(&b':') {
            s.remove(0);
        }
    }
    if let Some(stripped) = s.strip_prefix("~/")
        && let Some(home) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
    {
        return Some(PathBuf::from(home).join(stripped));
    }
    let p = PathBuf::from(&s);
    if p.is_absolute() {
        Some(p)
    } else {
        Some(base_dir.map(|b| b.join(&p)).unwrap_or(p))
    }
}

fn is_markdown(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .map(|e| MD_EXTS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

fn has_scheme(url: &str) -> bool {
    // scheme ":" where scheme is [a-zA-Z][a-zA-Z0-9+.-]* ; ignore Windows drive letters ("C:")
    match url.find(':') {
        Some(i) if i > 1 => {
            let sch = &url[..i];
            sch.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                && sch
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
        }
        _ => false,
    }
}

// ---- application state ----

#[derive(Default)]
struct AppState {
    current: Option<PathBuf>,
    anchor: Option<String>,
    back: Vec<PathBuf>,
    forward: Vec<PathBuf>,
}

type Shared = Arc<Mutex<AppState>>;

#[derive(Debug)]
enum UserEvent {
    Ipc(String),
    Open(PathBuf),
    FileChanged,
}

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
enum IpcMsg {
    OpenDialog,
    Link { href: String },
    Back,
    Forward,
    Reload,
}

fn doc_json(state: &Shared) -> String {
    let mut st = state.lock().unwrap();
    let anchor = st.anchor.take();
    let (can_back, can_fwd) = (!st.back.is_empty(), !st.forward.is_empty());
    let Some(path) = st.current.clone() else {
        return serde_json::json!({ "empty": true }).to_string();
    };
    drop(st);
    let base = path.parent();
    let (html, error) = match std::fs::read(&path) {
        Ok(bytes) => {
            let text = String::from_utf8_lossy(&bytes);
            let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
            (render::render(text, base), None)
        }
        Err(e) => (
            String::new(),
            Some(format!("Cannot read {}: {e}", path.display())),
        ),
    };
    serde_json::json!({
        "empty": false,
        "path": path.to_string_lossy(),
        "name": path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        "html": html,
        "error": error,
        "anchor": anchor,
        "canBack": can_back,
        "canForward": can_fwd,
    })
    .to_string()
}

fn respond(
    status: StatusCode,
    mime: &str,
    body: Cow<'static, [u8]>,
) -> Response<Cow<'static, [u8]>> {
    Response::builder()
        .status(status)
        .header(CONTENT_TYPE, mime)
        .header("Cache-Control", "no-store")
        .header("Access-Control-Allow-Origin", "*")
        .body(body)
        .unwrap()
}

fn serve_file(path: &Path) -> Response<Cow<'static, [u8]>> {
    match std::fs::read(path) {
        Ok(data) => {
            let mime = mime_guess::from_path(path).first_or_octet_stream();
            respond(StatusCode::OK, mime.essence_str(), Cow::Owned(data))
        }
        Err(_) => respond(
            StatusCode::NOT_FOUND,
            "text/plain",
            Cow::Borrowed(b"not found"),
        ),
    }
}

fn handle_protocol(state: &Shared, req: Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let path = req.uri().path().to_string();
    if path == "/" || path == "/index.html" {
        return respond(
            StatusCode::OK,
            "text/html; charset=utf-8",
            Cow::Borrowed(INDEX_HTML.as_bytes()),
        );
    }
    if path == "/__doc" {
        return respond(
            StatusCode::OK,
            "application/json; charset=utf-8",
            Cow::Owned(doc_json(state).into_bytes()),
        );
    }
    if let Some(name) = path.strip_prefix("/__app/") {
        return match app_asset(name) {
            Some((body, mime)) => respond(StatusCode::OK, mime, Cow::Borrowed(body.as_bytes())),
            None => respond(
                StatusCode::NOT_FOUND,
                "text/plain",
                Cow::Borrowed(b"not found"),
            ),
        };
    }
    if let Some(rest) = path.strip_prefix("/__abs/") {
        return serve_file(&path_from_abs_url(rest));
    }
    // Anything else: relative to the current document's directory (raw HTML <img src="..."> etc.)
    let base = state
        .lock()
        .unwrap()
        .current
        .as_ref()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    match base {
        Some(dir) => {
            let rel = percent_decode_str(path.trim_start_matches('/'))
                .decode_utf8_lossy()
                .into_owned();
            serve_file(&dir.join(rel))
        }
        None => respond(
            StatusCode::NOT_FOUND,
            "text/plain",
            Cow::Borrowed(b"not found"),
        ),
    }
}

// ---- main ----

fn main() -> anyhow::Result<()> {
    let initial = std::env::args_os().nth(1).map(PathBuf::from).map(canonical);

    let state: Shared = Arc::new(Mutex::new(AppState {
        current: initial.clone(),
        ..Default::default()
    }));

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let window = WindowBuilder::new()
        .with_title(title_for(initial.as_deref()))
        .with_window_icon(app_icon())
        .with_inner_size(LogicalSize::new(1100.0, 850.0))
        .build(&event_loop)?;

    let proto_state = state.clone();
    let ipc_proxy = proxy.clone();
    let drop_proxy = proxy.clone();
    let builder = WebViewBuilder::new()
        .with_custom_protocol(PROTOCOL.into(), move |_id, req| {
            handle_protocol(&proto_state, req)
        })
        .with_ipc_handler(move |req: Request<String>| {
            let _ = ipc_proxy.send_event(UserEvent::Ipc(req.into_body()));
        })
        .with_drag_drop_handler(move |ev| {
            if let DragDropEvent::Drop { paths, .. } = ev {
                if let Some(p) = paths.into_iter().next() {
                    let _ = drop_proxy.send_event(UserEvent::Open(p));
                }
                return true;
            }
            matches!(ev, DragDropEvent::Enter { .. } | DragDropEvent::Over { .. })
        })
        .with_navigation_handler(|url| {
            if url.starts_with(START_URL) || url.starts_with("about:") {
                true
            } else {
                let _ = open::that_detached(&url);
                false
            }
        })
        .with_new_window_req_handler(|url, _features| {
            let _ = open::that_detached(&url);
            wry::NewWindowResponse::Deny
        })
        .with_devtools(cfg!(debug_assertions))
        .with_url(START_URL);

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        builder.build_gtk(window.default_vbox().expect("gtk vbox"))?
    };
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    let webview = builder.build(&window)?;

    let mut watcher = make_watcher(proxy.clone());
    watch(&mut watcher, initial.as_deref(), None);

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => *control_flow = ControlFlow::Exit,
            Event::UserEvent(ev) => {
                let mut navigate: Option<(PathBuf, Option<String>, bool)> = None; // (path, anchor, push_history)
                match ev {
                    UserEvent::FileChanged => {
                        let _ = webview.evaluate_script("window.mdv && window.mdv.load(true)");
                    }
                    UserEvent::Open(p) => navigate = Some((p, None, true)),
                    UserEvent::Ipc(msg) => match serde_json::from_str::<IpcMsg>(&msg) {
                        Ok(IpcMsg::OpenDialog) => {
                            let dir = state
                                .lock()
                                .unwrap()
                                .current
                                .as_ref()
                                .and_then(|p| p.parent().map(Path::to_path_buf));
                            if let Some(p) = pick_file(&window, dir.as_deref()) {
                                navigate = Some((p, None, true));
                            }
                        }
                        Ok(IpcMsg::Reload) => {
                            let _ = webview.evaluate_script("window.mdv.load(true)");
                        }
                        Ok(IpcMsg::Back) => {
                            let mut st = state.lock().unwrap();
                            if let Some(p) = st.back.pop() {
                                if let Some(cur) = st.current.take() {
                                    st.forward.push(cur);
                                }
                                navigate = Some((p, None, false));
                            }
                        }
                        Ok(IpcMsg::Forward) => {
                            let mut st = state.lock().unwrap();
                            if let Some(p) = st.forward.pop() {
                                if let Some(cur) = st.current.take() {
                                    st.back.push(cur);
                                }
                                navigate = Some((p, None, false));
                            }
                        }
                        Ok(IpcMsg::Link { href }) => {
                            navigate = handle_link(&state, &href);
                        }
                        Err(e) => eprintln!("bad ipc message {msg}: {e}"),
                    },
                }
                if let Some((p, anchor, push)) = navigate {
                    let p = canonical(p);
                    let old = {
                        let mut st = state.lock().unwrap();
                        let old = st.current.clone();
                        if push {
                            if let Some(cur) = st.current.take()
                                && cur != p
                            {
                                st.back.push(cur);
                            }
                            st.forward.clear();
                        }
                        st.current = Some(p.clone());
                        st.anchor = anchor;
                        old
                    };
                    watch(&mut watcher, Some(&p), old.as_deref());
                    window.set_title(&title_for(Some(&p)));
                    let _ = webview.evaluate_script("window.mdv.load(false)");
                }
            }
            _ => {}
        }
    });
}

/// Decide what to do with a clicked link. Returns a document to navigate to, if any.
fn handle_link(state: &Shared, href: &str) -> Option<(PathBuf, Option<String>, bool)> {
    let href = href.trim();
    let is_file_url = href.len() >= 7 && href[..7].eq_ignore_ascii_case("file://");
    if has_scheme(href) && !is_file_url {
        let _ = open::that_detached(href);
        return None;
    }
    let base = state
        .lock()
        .unwrap()
        .current
        .as_ref()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let (raw, frag) = split_fragment(href);
    let path = resolve_local(raw, base.as_deref())?;
    if is_markdown(&path) && path.is_file() {
        Some((path, frag.map(str::to_string), true))
    } else {
        if let Err(e) = open::that_detached(&path) {
            eprintln!("cannot open {}: {e}", path.display());
        }
        None
    }
}

/// Modal "open file" dialog. Must be called on the main (event loop) thread.
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn pick_file(window: &tao::window::Window, dir: Option<&Path>) -> Option<PathBuf> {
    use gtk::prelude::*;
    use tao::platform::unix::WindowExtUnix;

    let dlg = gtk::FileChooserNative::new(
        Some("Open Markdown file"),
        Some(window.gtk_window()),
        gtk::FileChooserAction::Open,
        Some("_Open"),
        Some("_Cancel"),
    );
    dlg.set_modal(true);
    let md = gtk::FileFilter::new();
    md.set_name(Some("Markdown"));
    for ext in MD_EXTS {
        md.add_pattern(&format!("*.{ext}"));
        md.add_pattern(&format!("*.{}", ext.to_ascii_uppercase()));
    }
    dlg.add_filter(md);
    let all = gtk::FileFilter::new();
    all.set_name(Some("All files"));
    all.add_pattern("*");
    dlg.add_filter(all);
    if let Some(d) = dir {
        dlg.set_current_folder(d);
    }
    // run() spins a nested GTK main loop on this thread, so the window keeps repainting.
    let picked = if dlg.run() == gtk::ResponseType::Accept {
        dlg.filename()
    } else {
        None
    };
    dlg.destroy();
    picked
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
fn pick_file(window: &tao::window::Window, dir: Option<&Path>) -> Option<PathBuf> {
    let mut dlg = rfd::FileDialog::new()
        .add_filter("Markdown", MD_EXTS)
        .add_filter("All files", &["*"])
        .set_parent(window);
    if let Some(d) = dir {
        dlg = dlg.set_directory(d);
    }
    dlg.pick_file()
}

/// Application icon embedded in the binary (also used as the .exe icon on Windows, see build.rs).
const ICON_PNG: &[u8] = include_bytes!("../assets/icons/mdview-256.png");

fn app_icon() -> Option<tao::window::Icon> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(ICON_PNG));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    tao::window::Icon::from_rgba(buf, info.width, info.height).ok()
}

fn title_for(p: Option<&Path>) -> String {
    match p.and_then(|p| p.file_name()) {
        Some(n) => format!("{} — Markdown Viewer", n.to_string_lossy()),
        None => "Markdown Viewer".to_string(),
    }
}

// ---- file watching ----

fn make_watcher(proxy: EventLoopProxy<UserEvent>) -> Option<notify::RecommendedWatcher> {
    notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(ev) = res {
            if matches!(ev.kind, notify::EventKind::Access(_)) {
                return;
            }
            let target = WATCH_TARGET.lock().unwrap().clone();
            if let Some(t) = target
                && ev
                    .paths
                    .iter()
                    .any(|p| p == &t || p.file_name() == t.file_name())
            {
                let _ = proxy.send_event(UserEvent::FileChanged);
            }
        }
    })
    .map_err(|e| eprintln!("file watching disabled: {e}"))
    .ok()
}

static WATCH_TARGET: Mutex<Option<PathBuf>> = Mutex::new(None);

fn watch(w: &mut Option<notify::RecommendedWatcher>, new: Option<&Path>, old: Option<&Path>) {
    let Some(w) = w else { return };
    // Watch the parent directory: editors often save by replacing the file.
    let new_dir = new.and_then(Path::parent);
    let old_dir = old.and_then(Path::parent);
    if new_dir != old_dir {
        if let Some(d) = old_dir {
            let _ = w.unwatch(d);
        }
        if let Some(d) = new_dir {
            let _ = w.watch(d, RecursiveMode::NonRecursive);
        }
    }
    *WATCH_TARGET.lock().unwrap() = new.map(Path::to_path_buf);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip(p: &str) {
        let url = abs_url(Path::new(p));
        let rest = url.strip_prefix("/__abs/").unwrap();
        assert!(
            !rest.contains('/') && !rest.contains('?') && !rest.contains('#'),
            "{url}"
        );
        assert_eq!(path_from_abs_url(rest), PathBuf::from(p), "{url}");
    }

    #[test]
    fn abs_url_roundtrips_unix_paths() {
        roundtrip("/home/user/docs/img/a b#1?.png");
        roundtrip("/tmp/中文/图片.png");
    }

    #[test]
    fn abs_url_roundtrips_windows_paths() {
        roundtrip(r"C:\Users\me\Downloads\img\gradient.png");
        roundtrip(r"\\server\share\docs\x.png");
        roundtrip(r"\\?\C:\very\long\path.png");
    }

    #[test]
    fn split_fragment_strips_query_and_fragment() {
        assert_eq!(split_fragment("a/b.md?x=1#sec"), ("a/b.md", Some("sec")));
        assert_eq!(split_fragment("b.md"), ("b.md", None));
    }

    #[test]
    fn resolve_local_relative_and_file_url() {
        let base = std::env::temp_dir();
        assert_eq!(
            resolve_local("img/a%20b.png", Some(&base)),
            Some(base.join("img/a b.png"))
        );
        #[cfg(unix)]
        assert_eq!(
            resolve_local("file:///etc/hosts", None),
            Some(PathBuf::from("/etc/hosts"))
        );
        #[cfg(windows)]
        assert_eq!(
            resolve_local("file:///C:/x/y.png", None),
            Some(PathBuf::from("C:/x/y.png"))
        );
    }

    #[cfg(windows)]
    #[test]
    fn canonical_has_no_verbatim_prefix() {
        let p = canonical(std::env::current_dir().unwrap());
        assert!(!p.to_string_lossy().starts_with(r"\\?\"), "{}", p.display());
    }

    #[test]
    fn protocol_serves_abs_image_url() {
        let dir = std::env::temp_dir().join("mdview test dir");
        std::fs::create_dir_all(&dir).unwrap();
        let file = canonical(dir.clone()).join("pic #1.png");
        std::fs::write(&file, b"\x89PNG-test").unwrap();
        let state: Shared = Arc::new(Mutex::new(AppState::default()));
        let uri = format!("{START_URL}{}", abs_url(&file).trim_start_matches('/'));
        let resp = handle_protocol(&state, Request::get(uri.as_str()).body(Vec::new()).unwrap());
        assert_eq!(resp.status(), StatusCode::OK, "{uri}");
        assert_eq!(resp.headers()[CONTENT_TYPE], "image/png");
        assert_eq!(&resp.body()[..], b"\x89PNG-test");
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn scheme_detection() {
        assert!(has_scheme("https://x.org"));
        assert!(has_scheme("mailto:a@b.c"));
        assert!(!has_scheme("C:/x.md"));
        assert!(!has_scheme("docs/x.md"));
    }
}
