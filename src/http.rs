use crate::{
    Endpoint, inventory, project_setup,
    state::{self, Project, Start, State},
};
use serde_json::{Value, json};
use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, Shutdown, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

const INDEX: &str = include_str!("../ui/index.html");
const CSS: &str = include_str!("../ui/style.css");
const JS: &str = include_str!("../ui/app.js");
const SOLAR: &str = include_str!("../ui/solar.svg");
pub const CONTENT_POLICY: &str =
    "default-src 'self'; img-src 'self' data: blob:; frame-ancestors 'none'; form-action 'self'";
type Shared = Arc<Mutex<State>>;

pub fn asset(path: &str) -> Option<(&'static str, &'static [u8])> {
    match path {
        "/" => Some(("text/html; charset=utf-8", INDEX.as_bytes())),
        "/style.css" => Some(("text/css; charset=utf-8", CSS.as_bytes())),
        "/app.js" => Some(("text/javascript; charset=utf-8", JS.as_bytes())),
        "/solar.svg" => Some(("image/svg+xml; charset=utf-8", SOLAR.as_bytes())),
        "/portrove-logo.png" => Some(("image/png", include_bytes!("../ui/portrove-logo.png"))),
        "/brands/codex.png" => Some(("image/png", include_bytes!("../ui/brands/codex.png"))),
        "/brands/claude.png" => Some(("image/png", include_bytes!("../ui/brands/claude.png"))),
        "/brands/antigravity.svg" => Some((
            "image/svg+xml",
            include_bytes!("../ui/brands/antigravity.svg"),
        )),
        "/brands/android.svg" => {
            Some(("image/svg+xml", include_bytes!("../ui/brands/android.svg")))
        }
        "/fonts/geist.woff2" => Some(("font/woff2", include_bytes!("../ui/fonts/geist.woff2"))),
        "/fonts/geist-mono.woff2" => {
            Some(("font/woff2", include_bytes!("../ui/fonts/geist-mono.woff2")))
        }
        _ => None,
    }
}

struct Request {
    method: String,
    path: String,
    host: String,
    origin: Option<String>,
    authorization: Option<String>,
    length: usize,
    head: usize,
    raw: Vec<u8>,
}

fn read_request(stream: &mut TcpStream) -> io::Result<Request> {
    let mut raw = Vec::new();
    let mut buffer = [0_u8; 8192];
    let head = loop {
        let n = stream.read(&mut buffer)?;
        if n == 0 || raw.len() > 32_768 {
            return Err(io::Error::other("Invalid HTTP header."));
        }
        raw.extend_from_slice(&buffer[..n]);
        if let Some(end) = raw.windows(4).position(|bytes| bytes == b"\r\n\r\n") {
            break end + 4;
        }
    };
    let mut headers = [httparse::EMPTY_HEADER; 64];
    let mut parsed = httparse::Request::new(&mut headers);
    if !parsed
        .parse(&raw[..head])
        .map_err(io::Error::other)?
        .is_complete()
    {
        return Err(io::Error::other("Incomplete HTTP request."));
    }
    let header = |name: &str| {
        parsed
            .headers
            .iter()
            .find(|h| h.name.eq_ignore_ascii_case(name))
            .and_then(|h| std::str::from_utf8(h.value).ok())
            .map(str::trim)
    };
    Ok(Request {
        method: parsed.method.unwrap_or_default().to_owned(),
        path: parsed.path.unwrap_or_default().to_owned(),
        host: header("host").unwrap_or_default().to_ascii_lowercase(),
        origin: header("origin").map(str::to_owned),
        authorization: header("authorization").map(str::to_owned),
        length: header("content-length")
            .unwrap_or("0")
            .parse()
            .map_err(io::Error::other)?,
        head,
        raw,
    })
}

fn send(stream: &mut TcpStream, status: &str, ty: &str, data: &[u8]) -> io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {ty}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: {CONTENT_POLICY}\r\n\r\n",
        data.len()
    )?;
    stream.write_all(data)
}

fn send_json(stream: &mut TcpStream, status: &str, value: Value) -> io::Result<()> {
    send(
        stream,
        status,
        "application/json; charset=utf-8",
        &serde_json::to_vec(&value)?,
    )
}

pub fn serve(
    mut socket: TcpStream,
    endpoint: &Endpoint,
    state: Shared,
    stop: Arc<AtomicBool>,
) -> io::Result<()> {
    // The listener is nonblocking. Per-connection readers must wait for fragmented requests.
    socket.set_nonblocking(false)?;
    socket.set_read_timeout(Some(Duration::from_secs(5)))?;
    socket.set_write_timeout(Some(Duration::from_secs(10)))?;
    let mut request = read_request(&mut socket)?;
    let suffix = format!(":{}", endpoint.port);
    let host = request.host.strip_suffix(&suffix).unwrap_or(&request.host);
    if let Some(alias) = host.strip_suffix(".localhost")
        && state::valid_alias(alias)
    {
        let backend = state.lock().unwrap().backend(alias);
        if let Some(backend) = backend {
            return proxy(socket, &request.raw, backend.local_addr());
        }
        return send(
            &mut socket,
            "503 Service Unavailable",
            "text/plain; charset=utf-8",
            "The app is not listening on its port yet.".as_bytes(),
        );
    }
    if host != "127.0.0.1" && host != "localhost" {
        return send(
            &mut socket,
            "421 Misdirected Request",
            "text/plain",
            b"Host not allowed",
        );
    }
    if request.origin.as_ref().is_some_and(|origin| {
        !(endpoint.port == 80 && matches!(origin.as_str(), "http://localhost" | "http://127.0.0.1"))
            && origin != &format!("http://127.0.0.1{}", suffix)
            && origin != &format!("http://localhost{}", suffix)
    }) {
        return send_json(
            &mut socket,
            "403 Forbidden",
            json!({"error":"Origin not allowed."}),
        );
    }
    if request.method == "GET" {
        if request.path == "/api/token" {
            return send_json(&mut socket, "200 OK", json!({"token":endpoint.token}));
        }
        if let Some((mime, bytes)) = asset(&request.path) {
            return send(&mut socket, "200 OK", mime, bytes);
        }
    }
    if request.authorization.as_deref() != Some(&format!("Bearer {}", endpoint.token)) {
        return send_json(
            &mut socket,
            "401 Unauthorized",
            json!({"error":"Invalid local session."}),
        );
    }
    if request.length > 65_536 {
        return send_json(
            &mut socket,
            "413 Content Too Large",
            json!({"error":"Request is too large."}),
        );
    }
    let total = request.head + request.length;
    if request.raw.len() < total {
        let gap = request.raw.len();
        request.raw.resize(total, 0);
        socket.read_exact(&mut request.raw[gap..])?;
    }
    let body = if request.length > 0 {
        match serde_json::from_slice::<Value>(&request.raw[request.head..total]) {
            Ok(value) => value,
            Err(error) => {
                return send_json(
                    &mut socket,
                    "400 Bad Request",
                    json!({"error": error.to_string()}),
                );
            }
        }
    } else {
        Value::Null
    };
    if request.method == "POST" && request.path == "/api/shutdown" {
        send_json(&mut socket, "200 OK", json!({"stopped":true}))?;
        stop.store(true, Ordering::Release);
        return Ok(());
    }
    match dispatch(&request.method, &request.path, body, &state) {
        Ok(value) => send_json(&mut socket, "200 OK", value),
        Err(message) => send_json(&mut socket, "400 Bad Request", json!({"error": message})),
    }
}

fn dispatch(method: &str, path: &str, body: Value, state: &Shared) -> Result<Value, String> {
    let tail = |prefix| -> Result<&str, String> {
        path.strip_prefix(prefix).ok_or("Unknown route.".into())
    };
    let id = || body["id"].as_str().ok_or("Run ID is missing.".to_owned());
    let owner = body["owner"].as_str();
    match (method, path) {
        ("GET", "/api/ping") => Ok(json!({"app":"Portrove"})),
        ("GET", "/api/expiring") => Ok(state.lock().unwrap().expiring(false)),
        ("GET", "/api/expiring/details") => Ok(state.lock().unwrap().expiring(true)),
        ("POST", "/api/tray-alerts") => {
            let since = body["since"].as_u64().ok_or("Missing alert timestamp.")?;
            Ok(state.lock().unwrap().tray_alerts(since))
        }
        ("GET", "/api/status") => Ok(state.lock().unwrap().status()),
        ("GET", "/api/overview") => Ok(state.lock().unwrap().overview()),
        ("GET", "/api/review" | "/api/discover") => {
            let snapshot = state.lock().unwrap().status();
            Ok(if path == "/api/discover" {
                crate::insights::discover(&snapshot)
            } else {
                crate::insights::review(&snapshot)
            })
        }
        ("POST", "/api/package/latest") => {
            crate::insights::latest(body["package"].as_str().unwrap_or_default())
        }
        ("POST", "/api/diagnose") => {
            let (snapshot, data) = {
                let mut app = state.lock().unwrap();
                (app.status(), app.data.clone())
            };
            crate::insights::diagnose(
                &snapshot,
                &data,
                body["alias"].as_str().unwrap_or_default(),
                body["verify"] == true,
            )
        }
        ("GET", _) if path.starts_with("/api/requirements/") => {
            let project = state.lock().unwrap().project(tail("/api/requirements/")?)?;
            Ok(crate::insights::requirements(&project.path))
        }
        ("POST", "/api/services/link") => state.lock().unwrap().link_service(
            body["alias"].as_str().unwrap_or_default(),
            body["service"].as_str().unwrap_or_default(),
            body["add"] == true,
        ),
        ("POST", "/api/services/start") => {
            let input: Start = serde_json::from_value(body).map_err(|e| e.to_string())?;
            state.lock().unwrap().bundle(input)
        }
        ("POST", "/api/services/stop") => state
            .lock()
            .unwrap()
            .stop_batch(body["batch"].as_str().ok_or("Missing batch")?, owner),
        ("POST", "/api/runs/schedule") => state
            .lock()
            .unwrap()
            .schedule(id()?, body["minutes"].as_u64().unwrap_or(30)),
        ("GET", "/api/activity") => Ok(state.lock().unwrap().activity()),
        ("POST", "/api/projects/import" | "/api/projects/plan") => {
            let planning = path == "/api/projects/plan";
            let path = crate::state::local_folder(std::path::Path::new(
                body["path"].as_str().unwrap_or_default(),
            ))?;
            if planning {
                return Ok(project_setup::import_plan(&path));
            }
            if let Some(choices) = body.get("choices") {
                let plan = project_setup::import_plan(&path);
                return state.lock().unwrap().import_plan(path, &plan, choices);
            }
            let preview = project_setup::inspect(&path.to_string_lossy())?;
            state.lock().unwrap().import_folder(path, &preview)
        }
        ("POST", "/api/project-preview") => {
            project_setup::inspect(body["path"].as_str().unwrap_or_default())
        }
        ("POST", "/api/project-icon") => Ok(json!(crate::project_icon::detect(
            body["path"].as_str().unwrap_or_default()
        ))),
        ("GET", "/api/android") => Ok(json!(inventory::android())),
        ("GET", "/api/android/profiles") => {
            crate::android_workspace::profiles(&state.lock().unwrap().data)
        }
        ("POST", "/api/android/profile") => crate::android_workspace::save_profile(
            &state.lock().unwrap().data,
            body["name"].as_str().unwrap_or_default(),
            body["role"].as_str().unwrap_or_default(),
        ),
        ("POST", "/api/android/start") => state
            .lock()
            .unwrap()
            .start_avd(body["name"].as_str().unwrap_or_default()),
        ("GET", "/api/android/workspace") => {
            let state = state.lock().unwrap().overview();
            Ok(crate::android_workspace::inventory(
                &state["projects"],
                &state["runs"],
            ))
        }
        ("POST", "/api/android/device") => {
            crate::android_workspace::inspect(body["serial"].as_str().unwrap_or_default())
        }
        ("POST", "/api/android/recommend") => {
            let roles = crate::android_workspace::profiles(&state.lock().unwrap().data)?;
            let avoid: Vec<_> = body["avoid_serials"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            crate::android_workspace::recommend(
                body["min_free_mib"].as_u64().unwrap_or(512),
                &avoid,
                &roles,
            )
        }
        ("GET", "/api/processes") => crate::windows::process_inventory(),
        ("GET", _) if path.starts_with("/api/details/") => {
            let project = state.lock().unwrap().project(tail("/api/details/")?)?;
            Ok(json!(inventory::details(&project.path)))
        }
        ("GET", _) if path.starts_with("/api/disk/") => {
            let project = state.lock().unwrap().project(tail("/api/disk/")?)?;
            Ok(json!(inventory::disk(&project.path)))
        }
        ("GET", _) if path.starts_with("/api/logs/") => {
            let data = state.lock().unwrap().data.clone();
            Ok(json!({"text":state::tail(&data, tail("/api/logs/")?)?}))
        }
        ("POST", "/api/projects") => {
            let project: Project = serde_json::from_value(body).map_err(|e| e.to_string())?;
            Ok(json!(state.lock().unwrap().save_project(project, None)?))
        }
        ("PUT", _) if path.starts_with("/api/projects/") => {
            let project: Project = serde_json::from_value(body).map_err(|e| e.to_string())?;
            Ok(json!(
                state
                    .lock()
                    .unwrap()
                    .save_project(project, Some(tail("/api/projects/")?))?
            ))
        }
        ("DELETE", _) if path.starts_with("/api/projects/") => {
            state.lock().unwrap().forget(tail("/api/projects/")?)?;
            Ok(json!({"removed":true}))
        }
        ("POST", "/api/runs") => {
            let input: Start = serde_json::from_value(body).map_err(|e| e.to_string())?;
            state.lock().unwrap().start(input)
        }
        ("POST", "/api/runs/stop") => state.lock().unwrap().stop(id()?, owner),
        ("POST", "/api/runs/keep") => state.lock().unwrap().keep(id()?, owner),
        ("POST", "/api/runs/renew") => {
            let minutes = body["minutes"].as_u64().unwrap_or(state::DEFAULT_MINUTES);
            state.lock().unwrap().renew(id()?, owner, minutes)
        }
        ("POST", "/api/runs/cleanup") => {
            state
                .lock()
                .unwrap()
                .cleanup(owner.ok_or("Run owner is missing.")?);
            Ok(json!({"cleaned": true}))
        }
        _ => Err("Unknown route.".into()),
    }
}

fn proxy(mut downstream: TcpStream, initial: &[u8], addr: std::net::SocketAddr) -> io::Result<()> {
    let mut upstream = match TcpStream::connect_timeout(&addr, Duration::from_secs(2)) {
        Ok(s) => s,
        Err(_) => {
            return send(
                &mut downstream,
                "502 Bad Gateway",
                "text/plain",
                b"The local server is not responding.",
            );
        }
    };
    upstream.set_read_timeout(Some(Duration::from_secs(180)))?;
    upstream.set_write_timeout(Some(Duration::from_secs(15)))?;
    downstream.set_read_timeout(Some(Duration::from_secs(180)))?;
    upstream.write_all(initial)?;
    thread_copy(downstream.try_clone()?, upstream.try_clone()?);
    let _ = io::copy(&mut upstream, &mut downstream);
    let _ = downstream.shutdown(Shutdown::Both);
    let _ = upstream.shutdown(Shutdown::Both);
    Ok(())
}

fn thread_copy(mut from: TcpStream, mut to: TcpStream) {
    std::thread::spawn(move || {
        let _ = io::copy(&mut from, &mut to);
        let _ = to.shutdown(Shutdown::Write);
    });
}

pub fn client(
    endpoint: &Endpoint,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> Result<Value, String> {
    let addr = (Ipv4Addr::LOCALHOST, endpoint.port).into();
    let mut stream =
        TcpStream::connect_timeout(&addr, Duration::from_secs(2)).map_err(|e| e.to_string())?;
    stream
        .set_read_timeout(Some(Duration::from_secs(90)))
        .map_err(|e| e.to_string())?;
    stream
        .set_write_timeout(Some(Duration::from_secs(5)))
        .map_err(|e| e.to_string())?;
    let body = body.map(|body| body.to_string()).unwrap_or_default();
    write!(stream, "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        endpoint.port, endpoint.token, body.len()).map_err(|e| e.to_string())?;
    let mut response = Vec::new();
    stream
        .read_to_end(&mut response)
        .map_err(|e| e.to_string())?;
    let header = response
        .windows(4)
        .position(|v| v == b"\r\n\r\n")
        .ok_or("Invalid HTTP response.")?;
    let value: Value =
        serde_json::from_slice(&response[header + 4..]).map_err(|e| e.to_string())?;
    if let Some(error) = value["error"].as_str() {
        return Err(error.into());
    }
    if !response.starts_with(b"HTTP/1.1 200 ") {
        return Err("Portrove returned an unexpected status.".into());
    }
    Ok(value)
}
