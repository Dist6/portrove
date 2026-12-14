mod preferences;

use crate::{Endpoint, Options, folder, http as supervisor, project_setup, state};
use serde_json::{Value, json};
use std::{io, path::Path, process::Command, sync::Arc};
use tauri::{
    AppHandle, Manager, RunEvent, Theme, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    http::{Method, Request, Response, StatusCode, header},
    webview::NewWindowResponse,
};

const WINDOW: &str = "portrove";
const SCHEME: &str = "portrove-ui";
const ORIGIN: &str = "http://portrove-ui.localhost";

pub fn open(options: Options) -> io::Result<()> {
    let desktop = Arc::new(preferences::Desktop::new(options.data.clone()));
    let requests = desktop.clone();
    std::thread::spawn(move || {
        let _ = Endpoint::start(&options);
    });
    tauri::Builder::default()
        .register_asynchronous_uri_scheme_protocol(SCHEME, move |ctx, request, responder| {
            if request.method() == Method::GET
                && let Some((mime, bytes)) = supervisor::asset(request.uri().path())
            {
                responder.respond(response(StatusCode::OK, mime, bytes.to_vec()));
                return;
            }
            let owner = (request.uri().path() == "/api/desktop/pick-folder")
                .then(|| ctx.app_handle().get_webview_window(ctx.webview_label()))
                .flatten()
                .and_then(|window| window.hwnd().ok())
                .map(|window| window.0 as isize);
            let desktop = requests.clone();
            std::thread::spawn(move || responder.respond(api_request(request, &desktop, owner)));
        })
        .setup(move |app| {
            preferences::connect_tray(app.handle(), desktop.clone())?;
            create_window(app.handle(), desktop)?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .map_err(io::Error::other)?
        .run(|_, event| {
            if let RunEvent::ExitRequested {
                code: None, api, ..
            } = event
            {
                api.prevent_exit();
            }
        });
    Ok(())
}

fn create_window(
    app: &AppHandle,
    desktop: Arc<preferences::Desktop>,
) -> tauri::Result<WebviewWindow> {
    let url = Url::parse("portrove-ui://localhost/").expect("the built-in dashboard URL is valid");
    let profile = desktop.data.join("webview");
    let window_size = desktop.window_size();
    let handle = app.clone();
    let local = desktop.clone();
    let window = WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::CustomProtocol(url))
        .title("Portrove")
        .theme(Some(Theme::Dark))
        .inner_size(window_size.width, window_size.height)
        .min_inner_size(360.0, 420.0)
        .maximized(window_size.maximized)
        .data_directory(profile)
        .initialization_script(format!(
            "if (location.origin === '{ORIGIN}') window.portroveDesktop = true;"
        ))
        .on_navigation(move |target| {
            let dashboard = target.origin().ascii_serialization() == ORIGIN;
            if dashboard && target.path() == "/__portrove_exit" {
                handle.exit(0);
                return false;
            }
            dashboard
        })
        .on_new_window(move |target, _| {
            if target.scheme() == "http"
                && target
                    .host_str()
                    .and_then(|host| host.strip_suffix(".localhost"))
                    .is_some_and(state::valid_alias)
                && Endpoint::read(&local.data)
                    .is_ok_and(|endpoint| target.port() == Some(endpoint.port))
            {
                let _ = Command::new("explorer.exe").arg(target.as_str()).spawn();
            }
            NewWindowResponse::Deny
        })
        .build()?;
    preferences::connect_window(&window, desktop);
    Ok(window)
}

fn api_request(
    request: Request<Vec<u8>>,
    desktop: &preferences::Desktop,
    owner: Option<isize>,
) -> Response<Vec<u8>> {
    let data = &desktop.data;
    let route = request.uri().path();
    if !route.starts_with("/api/") {
        return api_error(StatusCode::NOT_FOUND, "Unknown route.");
    }
    if request
        .headers()
        .get(header::ORIGIN)
        .is_some_and(|origin| origin != ORIGIN)
    {
        return api_error(StatusCode::FORBIDDEN, "Origin not allowed.");
    }
    let Ok(endpoint) = Endpoint::read(data) else {
        return api_error(StatusCode::SERVICE_UNAVAILABLE, "Portrove is offline.");
    };
    let method = request.method();
    if method == Method::GET && route == "/api/token" {
        return json_response(StatusCode::OK, json!({ "token": endpoint.token }));
    }
    let authorization = format!("Bearer {}", endpoint.token);
    if !request
        .headers()
        .get(header::AUTHORIZATION)
        .is_some_and(|value| value == authorization.as_str())
    {
        return api_error(StatusCode::UNAUTHORIZED, "Invalid local session.");
    }
    let body: Option<Value> = if request.body().is_empty() {
        None
    } else {
        match serde_json::from_slice(request.body()) {
            Ok(value) => Some(value),
            Err(error) => return api_error(StatusCode::BAD_REQUEST, &error.to_string()),
        }
    };
    let selected_path = || {
        body.as_ref()
            .and_then(|value| value["path"].as_str())
            .unwrap_or_default()
    };
    match (method.as_str(), route) {
        ("GET", "/api/desktop/preferences") => return api_response(Ok(json!(desktop.get()))),
        ("PUT", "/api/desktop/preferences") => {
            let result = serde_json::from_value(body.unwrap_or(Value::Null))
                .map_err(|error| error.to_string())
                .and_then(|prefs| desktop.set(prefs))
                .map(|prefs| json!(prefs));
            return api_response(result);
        }
        ("GET", "/api/processes") => return api_response(crate::windows::process_inventory()),
        ("GET", "/api/android/workspace") => {
            return api_response(
                supervisor::client(&endpoint, "GET", "/api/status", None).map(|state| {
                    crate::android_workspace::inventory(&state["projects"], &state["runs"])
                }),
            );
        }
        ("POST", "/api/android/device") => {
            return api_response(crate::android_workspace::inspect(
                body.as_ref()
                    .and_then(|value| value["serial"].as_str())
                    .unwrap_or_default(),
            ));
        }
        ("POST", "/api/project-preview") => {
            return api_response(project_setup::inspect(selected_path()));
        }
        ("POST", "/api/project-icon") => {
            return api_response(Ok(json!(crate::project_icon::detect(selected_path()))));
        }
        ("POST", "/api/desktop/pick-folder") => {
            let result = owner
                .ok_or_else(|| "Open Portrove to choose a folder.".to_owned())
                .and_then(|owner| {
                    folder::pick(owner, selected_path()).map_err(|error| error.to_string())
                });
            return api_response(result.map(|path| json!({ "path": path })));
        }
        ("POST", "/api/desktop/open-folder") => {
            let path = Path::new(selected_path());
            if !path.is_absolute() || !path.is_dir() {
                return api_error(
                    StatusCode::BAD_REQUEST,
                    "This folder is no longer available.",
                );
            }
            return api_response(
                Command::new("explorer.exe")
                    .arg(path)
                    .spawn()
                    .map(|_| json!({ "opened": true }))
                    .map_err(|error| error.to_string()),
            );
        }
        ("POST", "/api/android/recommend") => {
            return api_response(supervisor::client(
                &endpoint,
                "POST",
                "/api/android/recommend",
                body.clone(),
            ));
        }
        ("POST", "/api/desktop/open-avd-config") => {
            let config = Path::new(selected_path()).join("config.ini");
            if !config.is_absolute() || !config.is_file() {
                return api_error(StatusCode::BAD_REQUEST, "AVD configuration is unavailable.");
            }
            return api_response(
                Command::new("notepad.exe")
                    .arg(config)
                    .spawn()
                    .map(|_| json!({"opened":true}))
                    .map_err(|error| error.to_string()),
            );
        }
        _ => {}
    }
    let result = match supervisor::client(&endpoint, method.as_str(), route, body) {
        Err(error)
            if method == Method::GET
                && route == "/api/overview"
                && matches!(error.as_str(), "Unknown route." | "Ruta desconocida.") =>
        {
            supervisor::client(&endpoint, "GET", "/api/status", None)
        }
        Err(error)
            if method == Method::GET
                && route == "/api/activity"
                && matches!(error.as_str(), "Unknown route." | "Ruta desconocida.") =>
        {
            Ok(crate::activity::Activity::read(data).report(false))
        }
        other => other,
    };
    api_response(result.map(|mut value| {
        if method == Method::GET && matches!(route, "/api/status" | "/api/overview") {
            value["executable"] = json!(std::env::current_exe().ok());
            value["data_dir"] = json!(data);
        }
        value
    }))
}

fn api_response(result: Result<Value, String>) -> Response<Vec<u8>> {
    match result {
        Ok(value) => json_response(StatusCode::OK, value),
        Err(error) => api_error(StatusCode::BAD_REQUEST, &error),
    }
}

fn api_error(status: StatusCode, error: &str) -> Response<Vec<u8>> {
    json_response(status, json!({ "error": error }))
}

fn json_response(status: StatusCode, value: Value) -> Response<Vec<u8>> {
    response(
        status,
        "application/json; charset=utf-8",
        value.to_string().into_bytes(),
    )
}

fn response(status: StatusCode, mime: &str, body: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CACHE_CONTROL, "no-store")
        .header(header::CONTENT_SECURITY_POLICY, supervisor::CONTENT_POLICY)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(body)
        .expect("valid local response headers")
}
