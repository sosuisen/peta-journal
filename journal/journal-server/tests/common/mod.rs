//! Talks to a running server over HTTP the way the frontend does. The whole test binary shares
//! one server with its database, search index, markdown folder and config file under a temporary
//! directory, so the tests never touch `~/.peta-journal`.

#![allow(dead_code)]

use std::future::IntoFuture;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};

use axum::serve::ListenerExt;
use journal_server::config::Settings;
use journal_server::state::{AppState, BuildOptions, SharedState};
use serde_json::{json, Value};

pub struct TestServer {
    pub base_url: String,
    pub root: PathBuf,
    pub markdown_dir: PathBuf,
    /// Held weakly: the server thread holds the state, and lets it go when the server stops.
    /// Then its files are closed, and Windows can remove them. A `static` that held the state
    /// kept the files of a shared server open to the end of the process (#1407).
    state: Weak<AppState>,
    running: Arc<Running>,
    _keep: tempfile::TempDir,
}

/// Stops the server before `_keep` removes its folder.
///
/// Why: a server that still ran committed its search index a second after a write. A commit
/// that put a file into the folder while it was removed made the removal fail, and the whole
/// folder stayed (#1407). It happened on a slow machine, where a test took that second.
impl Drop for TestServer {
    fn drop(&mut self) {
        self.running.stop();
    }
}

impl TestServer {
    /// The state of the server, for what a test does on the server side, such as writing
    /// the file of a page.
    pub fn state(&self) -> SharedState {
        self.state.upgrade().expect("the server runs")
    }

    /// Stops the server and removes its folder when the test process comes to its end, for a
    /// server that lives in a `static`, which Rust never drops. See [`remove_at_exit`].
    pub fn remove_at_exit(&self) {
        at_exit::stop(&self.running);
        remove_at_exit(&self.root);
    }
}

/// A server that runs on a thread of its own, and the way to end it.
pub struct Running {
    /// The sender asks the server to stop, and the receiver hears when it has. `None` after
    /// the server was stopped.
    ends: Mutex<
        Option<(
            tokio::sync::oneshot::Sender<()>,
            std::sync::mpsc::Receiver<()>,
        )>,
    >,
}

impl Running {
    /// Ends the server, and waits until nothing of it runs: its tasks are gone, and the work
    /// that was on its way, such as a commit of the search index, is done. The second call
    /// does nothing.
    fn stop(&self) {
        let ends = self
            .ends
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some((stop, stopped)) = ends {
            let _ = stop.send(());
            // An error is a thread of the server that has ended already, as after a panic
            let _ = stopped.recv();
        }
    }
}

static SERVER: OnceLock<TestServer> = OnceLock::new();
static COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn server() -> &'static TestServer {
    SERVER.get_or_init(|| {
        let server = start(|_| {});
        server.remove_at_exit();
        server
    })
}

/// Removes the folder when the test process comes to its end, for a folder that lives in a
/// `static`, as that of a server the tests share. The servers that are stopped at the end are
/// stopped first.
///
/// Why: Rust never drops a `static`, so the `TempDir` in it removes nothing. Every run of the
/// tests left the folders of its shared servers, and they filled the temporary folder of the
/// machine (#1407). A process that is killed still leaves them: nothing runs at its end.
///
/// The test harness returns from `main` after the tests, also after a failed one, and the C
/// library calls `atexit` then, on Windows too. `std::process::exit` would not call it on
/// Windows: there it ends the process at once.
pub fn remove_at_exit(folder: &Path) {
    at_exit::remove(folder);
}

mod at_exit {
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex, Once, PoisonError};

    use super::Running;

    static SERVERS: Mutex<Vec<Arc<Running>>> = Mutex::new(Vec::new());
    static FOLDERS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    static AT_EXIT: Once = Once::new();

    extern "C" {
        /// `atexit` of the C library: calls the function when the process exits.
        fn atexit(function: extern "C" fn()) -> std::ffi::c_int;
    }

    pub fn stop(server: &Arc<Running>) {
        SERVERS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Arc::clone(server));
        at_the_exit();
    }

    pub fn remove(folder: &Path) {
        FOLDERS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(folder.to_path_buf());
        at_the_exit();
    }

    fn at_the_exit() {
        // SAFETY: `atexit` is in the C library with this signature, and may be called from any
        // thread. The function it is given is a `static` one that does not unwind
        AT_EXIT.call_once(|| unsafe {
            atexit(stop_and_remove);
        });
    }

    // Must not panic: a panic cannot leave a function that C calls
    extern "C" fn stop_and_remove() {
        // The servers first: one that runs writes into its folder while the folder is removed
        let servers = std::mem::take(&mut *SERVERS.lock().unwrap_or_else(PoisonError::into_inner));
        for server in servers {
            server.stop();
        }
        let folders = std::mem::take(&mut *FOLDERS.lock().unwrap_or_else(PoisonError::into_inner));
        for folder in folders {
            remove_with_retries(&folder);
        }
    }

    /// Removes the folder of a server that was stopped. The search index has threads of its
    /// own, which may still merge segments.
    /// A file that lands in the folder while it is removed makes the removal fail, so it is
    /// tried again. A folder that stays after that is told, as it should not happen.
    fn remove_with_retries(folder: &Path) {
        for _ in 0..5 {
            match std::fs::remove_dir_all(folder) {
                Ok(()) => return,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(50)),
            }
        }
        eprintln!("the temporary folder {} stays", folder.display());
    }
}

/// Starts a server of its own. `prepare` gets the config folder before the server starts, to
/// put what the server reads only at startup there, such as extension functions.
pub fn start(prepare: impl FnOnce(&std::path::Path)) -> TestServer {
    start_with(prepare, |_| {})
}

/// Starts a server of its own, as `start` does, with settings that `adjust` has changed.
pub fn start_with(
    prepare: impl FnOnce(&std::path::Path),
    adjust: impl FnOnce(&mut Settings),
) -> TestServer {
    {
        let dir = tempfile::Builder::new()
            .prefix("peta-journal-it-")
            .tempdir()
            .expect("temp dir");
        let root = dir.path().to_path_buf();
        let markdown_dir = root.join("markdown");
        let config_dir = root.join("config");
        std::fs::create_dir_all(&config_dir).unwrap();
        // No markdown folder is written into the config file: a throw-away server, which
        // `Settings::under` makes, has `markdown/` under its folder, and never one outside
        std::fs::write(
            config_dir.join("config.json"),
            json!({ "weekNumbering": "iso" }).to_string(),
        )
        .unwrap();
        prepare(&config_dir);
        let mut settings = Settings::under(&root, 0);
        adjust(&mut settings);

        let (tx, rx) = std::sync::mpsc::channel::<(SocketAddr, Weak<AppState>)>();
        let (stop, stop_asked) = tokio::sync::oneshot::channel::<()>();
        let (tell_stopped, stopped) = std::sync::mpsc::channel::<()>();
        std::thread::Builder::new()
            .name("test-server".into())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_multi_thread()
                    .enable_all()
                    .build()
                    .unwrap();
                rt.block_on(async move {
                    let state = AppState::build(settings, BuildOptions { interactive: false })
                        .expect("state");
                    // Only the search index commits run in the background. The tests write
                    // the files and scan the folder themselves. The export scheduler, the
                    // folder scans and the folder watcher would do the same work at times
                    // the test does not know. They wrote a page halfway through a test's
                    // change, and a scan of the test found nothing as theirs was running.
                    state.start_index_commits();
                    let app = journal_server::build_router(state.clone());
                    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                    tx.send((listener.local_addr().unwrap(), Arc::downgrade(&state)))
                        .unwrap();
                    let listener = listener.tap_io(|tcp| {
                        let _ = tcp.set_nodelay(true);
                    });
                    // No graceful shutdown: it waits for the connections that the clients of
                    // the tests keep open
                    tokio::select! {
                        served = axum::serve(listener, app).into_future() => served.unwrap(),
                        _ = stop_asked => {}
                    }
                });
                // Ends the tasks, and waits for the blocking work that is on its way
                drop(rt);
                let _ = tell_stopped.send(());
            })
            .unwrap();
        let (addr, state) = rx.recv().expect("server address");
        TestServer {
            base_url: format!("http://{addr}"),
            root,
            markdown_dir,
            state,
            running: Arc::new(Running {
                ends: Mutex::new(Some((stop, stopped))),
            }),
            _keep: dir,
        }
    }
}

thread_local! {
    static CLIENT: reqwest::Client = reqwest::Client::builder()
        .default_headers(reqwest::header::HeaderMap::from_iter([(
            reqwest::header::HeaderName::from_static("x-client-id"),
            reqwest::header::HeaderValue::from_static(TEST_CLIENT_ID),
        )]))
        .build()
        .expect("the client of the tests");
}

/// The ID that [`client`] names itself with. The server refuses a change without one (ADR-015).
pub const TEST_CLIENT_ID: &str = "7e577e57-0000-4000-8000-000000000000";

/// The client of the running test. Its requests share their connections. A new client for
/// each request opened a new connection each time, and every closed one holds its local port
/// for a while. Some test runs in a row used up the ports of the machine.
///
/// The client is not shared further: each test runs on a thread and a runtime of its own,
/// and a connection cannot outlive the runtime it was made on.
pub fn client() -> reqwest::Client {
    CLIENT.with(reqwest::Client::clone)
}

pub fn url(path: &str) -> String {
    format!("{}{}", server().base_url, path)
}

pub async fn get(path: &str) -> (u16, Value) {
    let resp = client().get(url(path)).send().await.expect("GET");
    let status = resp.status().as_u16();
    let text = resp.text().await.unwrap_or_default();
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

pub async fn send(method: reqwest::Method, path: &str, body: Option<Value>) -> (u16, Value) {
    let mut req = client().request(method, url(path));
    if let Some(b) = body {
        req = req.json(&b);
    }
    let resp = req.send().await.expect("request");
    let status = resp.status().as_u16();
    let text = resp.text().await.unwrap_or_default();
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

pub async fn post(path: &str, body: Value) -> (u16, Value) {
    send(reqwest::Method::POST, path, Some(body)).await
}

pub async fn post_empty(path: &str) -> (u16, Value) {
    send(reqwest::Method::POST, path, None).await
}

pub async fn put(path: &str, body: Value) -> (u16, Value) {
    send(reqwest::Method::PUT, path, Some(body)).await
}

pub async fn delete(path: &str) -> u16 {
    send(reqwest::Method::DELETE, path, None).await.0
}

/// An item as the server returns it; only the fields the tests look at.
#[derive(Debug, Clone)]
pub struct ItemRow {
    pub id: String,
    pub level: i64,
    pub body: String,
    pub types: Vec<String>,
    pub properties: serde_json::Map<String, Value>,
    pub collapsed: bool,
    pub transclude_item_id: Option<String>,
}

impl ItemRow {
    pub fn of(json: &Value) -> ItemRow {
        ItemRow {
            id: json["id"].as_str().unwrap_or("").to_string(),
            level: json["level"].as_i64().unwrap_or(0),
            body: json["body"].as_str().unwrap_or("").to_string(),
            types: json["types"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default(),
            properties: json["properties"].as_object().cloned().unwrap_or_default(),
            collapsed: json["collapsed"].as_bool().unwrap_or(false),
            transclude_item_id: json["transcludeItemId"].as_str().map(String::from),
        }
    }

    /// "level:body", the shape most assertions compare.
    pub fn outline(&self) -> String {
        format!("{}:{}", self.level, self.body)
    }
}

#[derive(Debug, Clone)]
pub struct PageRef {
    pub id: String,
    pub title: String,
}

/// A name that starts with `prefix` and no other test uses.
pub fn unique_name(prefix: &str) -> String {
    format!(
        "{prefix}-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    )
}

/// Writes the file of the page now, and returns when it is written. Not through the export
/// queue: `process_export_queue` skips while another run goes on, as the call of another test
/// on the shared server, which may be writing this page. The test servers run no export of
/// their own.
pub fn write_file_of(state: &SharedState, page_id: &str) {
    let id = hmtid::Hmtid::parse(page_id).unwrap();
    state.export.export_page(&id).unwrap();
}

/// Looks at the file gone from the folder, as a scan does with each file it knows, and returns
/// when it is marked missing, if it is gone newly. Not through `scan`: a scan is skipped while
/// another goes on, as the scan of another test on the shared server. The test servers run no
/// scan of their own.
pub fn find_gone(state: &SharedState, root: &Path, rel_path: &str) {
    state.reconcile.file_gone(root, rel_path);
}

/// Creates an empty doc page with a unique title; a new page starts with one empty item.
pub async fn new_doc_page(prefix: &str) -> PageRef {
    let title = unique_name(prefix);
    let (status, resp) = post("/api/pages/doc", json!({ "title": title, "dirPath": "" })).await;
    assert_eq!(status, 200, "{resp}");
    PageRef {
        id: resp["page"]["id"].as_str().unwrap().to_string(),
        title,
    }
}

pub async fn items(page_id: &str) -> Vec<ItemRow> {
    let (status, resp) = get(&format!("/api/pages/{page_id}")).await;
    assert_eq!(status, 200, "{resp}");
    resp["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(ItemRow::of)
        .collect()
}

pub async fn outline_of(page_id: &str) -> Vec<String> {
    items(page_id).await.iter().map(ItemRow::outline).collect()
}

pub async fn create_item(page_id: &str, position: &str, level: i64, body: &str) -> ItemRow {
    let (status, resp) = post(
        "/api/items",
        json!({ "pageId": page_id, "position": position, "level": level, "body": body, "id": "" }),
    )
    .await;
    assert_eq!(status, 200, "{resp}");
    ItemRow::of(&resp["item"])
}

/// Fills a page with items given as "body" or "  body" (two spaces per level below 1),
/// replacing the empty item a new page starts with, and returns them in page order.
pub async fn fill(page_id: &str, lines: &[&str]) -> Vec<ItemRow> {
    let first = items(page_id).await.into_iter().next().unwrap();
    let mut after = first.id.clone();
    for line in lines {
        let body = line.trim_start();
        let level = 1 + (line.len() - body.len()) as i64 / 2;
        after = create_item(page_id, &format!("after:{after}"), level, body)
            .await
            .id;
    }
    assert_eq!(delete(&format!("/api/items/{}", first.id)).await, 204);
    items(page_id).await
}

pub fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

/// `items[*].field` of a response.
pub fn field_of_each(v: &Value, list: &str, field: &str) -> Vec<Value> {
    v[list]
        .as_array()
        .map(|a| a.iter().map(|x| x[field].clone()).collect())
        .unwrap_or_default()
}

/// Reads the event stream until an event has `needle` in it, and returns that event.
#[allow(
    clippy::disallowed_methods,
    reason = "the limit of a test that waits for the event stream, in real time"
)]
pub async fn event_with(events: &mut reqwest::Response, needle: &str) -> Value {
    let mut seen = String::new();
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        if let Some(line) = seen
            .lines()
            .find(|line| line.starts_with("data:") && line.contains(needle))
        {
            return serde_json::from_str(line.trim_start_matches("data:").trim()).unwrap();
        }
        let chunk = tokio::time::timeout_at(deadline, events.chunk())
            .await
            .unwrap_or_else(|_| panic!("no event with {needle}"))
            .unwrap()
            .unwrap();
        seen.push_str(&String::from_utf8_lossy(&chunk));
    }
}
