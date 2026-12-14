#![cfg_attr(
    all(
        any(feature = "desktop", feature = "native", feature = "slint-ui"),
        not(debug_assertions)
    ),
    windows_subsystem = "windows"
)]

mod activity;
mod android_workspace;
#[cfg(any(feature = "slint-ui", feature = "native"))]
mod dashboard_model;

#[cfg(feature = "desktop")]
mod desktop;
#[cfg(any(feature = "desktop", feature = "native", feature = "slint-ui"))]
#[path = "desktop/folder.rs"]
mod folder;
mod http;
mod insights;
mod inventory;
mod mcp;
#[cfg(all(feature = "native", not(feature = "slint-ui")))]
mod native;
mod profile;
mod project_icon;
mod project_setup;
#[cfg(feature = "slint-ui")]
mod slint_desktop;
mod stack;
mod state;
mod windows;

use serde::{Deserialize, Serialize};
use std::{
    env, fs, io,
    net::{Ipv4Addr, TcpListener},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Deserialize, Serialize)]
struct Endpoint {
    port: u16,
    token: String,
}

impl Endpoint {
    fn read(data: &Path) -> io::Result<Self> {
        Ok(serde_json::from_slice(&fs::read(
            data.join("server.json"),
        )?)?)
    }

    fn live(data: &Path) -> Option<Self> {
        let endpoint = Self::read(data).ok()?;
        http::client(&endpoint, "GET", "/api/ping", None).ok()?;
        Some(endpoint)
    }

    fn start(options: &Options) -> io::Result<Self> {
        if let Some(endpoint) = Self::live(&options.data) {
            return Ok(endpoint);
        }
        let mut child = windows::hidden_command(env::current_exe()?)
            .arg("serve")
            .arg("--data-dir")
            .arg(&options.data)
            .arg("--port")
            .arg(options.port.to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(5) {
            if let Some(endpoint) = Self::live(&options.data) {
                return Ok(endpoint);
            }
            if let Some(code) = child.try_wait()? {
                return Err(io::Error::other(format!(
                    "The Portrove supervisor exited with {code}."
                )));
            }
            thread::sleep(Duration::from_millis(100));
        }
        Err(io::Error::other("The Portrove supervisor did not respond."))
    }
}

struct Options {
    mode: String,
    data: PathBuf,
    port: u16,
}

impl Options {
    fn parse() -> io::Result<Self> {
        let mut data = None;
        let mut port = 47831;
        let mut mode = "dashboard".into();
        let mut args = env::args_os().skip(1);
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some("dashboard" | "webview" | "edge" | "serve" | "mcp") => {
                    mode = arg.to_string_lossy().into_owned()
                }
                Some("--data-dir") => {
                    data = Some(
                        args.next()
                            .map(PathBuf::from)
                            .ok_or_else(|| io::Error::other("Missing --data-dir."))?,
                    )
                }
                Some("--port") => {
                    port = args
                        .next()
                        .and_then(|v| v.to_str()?.parse().ok())
                        .ok_or_else(|| io::Error::other("Invalid port."))?
                }
                Some("--help" | "-h") => {
                    println!(
                        "Portrove [dashboard|webview|edge|serve|mcp] [--data-dir <folder>] [--port <port>]"
                    );
                    std::process::exit(0);
                }
                _ => {
                    return Err(io::Error::other(format!(
                        "Unknown argument: {}",
                        arg.to_string_lossy()
                    )));
                }
            }
        }
        let data = match data {
            Some(path) => path,
            None => profile::open(
                &env::var_os("LOCALAPPDATA")
                    .map(PathBuf::from)
                    .unwrap_or_else(env::temp_dir),
            )?,
        };
        Ok(Self { mode, data, port })
    }
}

fn open_dashboard(port: u16) {
    let url = format!("http://127.0.0.1:{port}/");
    let edge = ["ProgramFiles(x86)", "ProgramFiles"]
        .into_iter()
        .filter_map(env::var_os)
        .map(|base| PathBuf::from(base).join("Microsoft/Edge/Application/msedge.exe"))
        .find(|path| path.is_file());
    if let Some(edge) = edge
        && std::process::Command::new(edge)
            .arg(format!("--app={url}"))
            .spawn()
            .is_ok()
    {
        return;
    }
    let _ = std::process::Command::new("explorer.exe").arg(url).spawn();
}

fn supervise(options: Options) -> io::Result<()> {
    fs::create_dir_all(&options.data)?;
    let _guard = match fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .open(options.data.join("supervisor.lock"))
    {
        Ok(guard) => guard,
        Err(error) if error.raw_os_error() == Some(32) => {
            for _ in 0..30 {
                if let Some(endpoint) = Endpoint::live(&options.data) {
                    if options.mode != "serve" {
                        open_dashboard(endpoint.port);
                    }
                    return Ok(());
                }
                thread::sleep(Duration::from_millis(100));
            }
            return Err(io::Error::other(
                "Another Portrove instance is using this data folder.",
            ));
        }
        Err(error) => return Err(error),
    };
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, options.port))?;
    let port = listener.local_addr()?.port();
    listener.set_nonblocking(true)?;
    let registry = state::State::load(options.data.clone(), port)?;
    let endpoint = Endpoint {
        port,
        token: windows::random_id()?,
    };
    let temp = options.data.join("server.new.json");
    fs::write(&temp, serde_json::to_vec(&endpoint)?)?;
    fs::rename(&temp, options.data.join("server.json"))?;
    let state = Arc::new(Mutex::new(registry));
    let stop = Arc::new(AtomicBool::new(false));
    println!("Portrove http://127.0.0.1:{port}/");
    if options.mode != "serve" {
        open_dashboard(port);
    }
    let mut sweep = std::time::Instant::now();
    while !stop.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((socket, _)) => {
                let (state, stop, endpoint) = (state.clone(), stop.clone(), endpoint.clone());
                thread::spawn(move || {
                    let _ = http::serve(socket, &endpoint, state, stop);
                });
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(25));
            }
            Err(error) => return Err(error),
        }
        if sweep.elapsed() >= Duration::from_secs(1) {
            state.lock().unwrap().sweep();
            sweep = std::time::Instant::now();
        }
    }
    state.lock().unwrap().finish_runs();
    let _ = fs::remove_file(options.data.join("server.json"));
    Ok(())
}

fn main() {
    #[cfg(feature = "slint-ui")]
    if env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--picker")) {
        if let Err(error) = slint_desktop::run_picker() {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    let result = Options::parse().and_then(|options| match options.mode.as_str() {
        "mcp" => mcp::run(options),
        #[cfg(feature = "slint-ui")]
        "dashboard" => slint_desktop::open(options),
        #[cfg(all(feature = "native", not(feature = "slint-ui")))]
        "dashboard" => native::open(options),
        #[cfg(all(
            feature = "desktop",
            not(any(feature = "native", feature = "slint-ui"))
        ))]
        "dashboard" => desktop::open(options),
        #[cfg(feature = "desktop")]
        "webview" => desktop::open(options),
        #[cfg(not(feature = "desktop"))]
        "webview" => Err(io::Error::other(
            "This build uses the native Windows window. Use dashboard to open it.",
        )),
        _ => supervise(options),
    });
    if let Err(error) = result {
        eprintln!("Portrove: {error}");
        std::process::exit(1);
    }
}
