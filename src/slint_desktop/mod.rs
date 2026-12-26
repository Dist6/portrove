mod actions;
mod android;
mod assets;
mod checks;
mod editor;
mod platform;
pub use platform::run_picker;
mod tables;
mod terminal;
mod tools;
mod view;

use crate::{Endpoint, Options, dashboard_model as model};
use model::{Page, Task, find, text};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use slint::{CloseRequestResponse, ComponentHandle, ModelRc, VecModel};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
    rc::Rc,
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant},
};

slint::include_modules!();

type State = Rc<RefCell<App>>;
type ResultValue = Result<Value, String>;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Refresh(Page, bool);

#[derive(Clone, PartialEq, Eq)]
struct DetailKey {
    page: Page,
    project: String,
    row: String,
}

#[derive(Clone, Copy)]
enum Selection {
    Import,
    Folder,
    Icon,
}

enum Reply {
    Alerts(u64),
    External,
    CodexSetup,
    VersionScan(String),
    Tools(u64, String),
    Refresh(Refresh),
    AndroidRecommendation,
    AndroidDevice(u64),
    Detail(DetailKey),
    ProjectDetails(String),
    Logs(DetailKey, String),
    Imported { start: bool },
    Preview(String),
    Emulators,
    Icon(String),
    ProjectSaved(String, EditorData),
    ProjectRemoved(String),
    Changed,
    Quit,
}

struct Job {
    operation: Task,
    reply: Reply,
}

#[derive(Deserialize, Serialize)]
#[serde(default)]
struct WorkspacePreferences {
    pinned: BTreeSet<String>,
    all_ports: bool,
    running_only: bool,
    sort: i32,
    startup_page: usize,
    last_page: usize,
    restore_page: bool,
    light_theme: bool,
    system_theme: bool,
    alerts: bool,
    alert_sound: bool,
    disk_history: BTreeMap<String, Vec<(u64, u64)>>,
    compact_rows: bool,
    refresh_ms: u64,
    windows_processes: bool,
    confirm_stop: bool,
    android_min_mib: u64,
}

impl Default for WorkspacePreferences {
    fn default() -> Self {
        Self {
            pinned: BTreeSet::new(),
            all_ports: false,
            running_only: false,
            sort: 0,
            startup_page: 0,
            last_page: 0,
            restore_page: false,
            light_theme: false,
            system_theme: false,
            alerts: true,
            alert_sound: true,
            disk_history: BTreeMap::new(),
            compact_rows: false,
            refresh_ms: 2500,
            windows_processes: false,
            confirm_stop: true,
            android_min_mib: 512,
        }
    }
}

impl WorkspacePreferences {
    fn load(path: &Path) -> Self {
        fs::read(path.join("slint-workspace.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Self>(&bytes).ok())
            .unwrap_or_default()
    }

    fn save(&self, path: &Path) -> io::Result<()> {
        let temp = path.join("slint-workspace.new");
        fs::write(&temp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(temp, path.join("slint-workspace.json"))
    }
}

enum Confirmation {
    RemoveCodex,
    Tool(String),
    Quit,
    Remove(String),
    StopRun(String),
    StopAll,
}

struct WindowState {
    size: slint::PhysicalSize,
    position: slint::PhysicalPosition,
    maximized: bool,
}

struct App {
    window: Option<Portrove>,
    window_state: Option<WindowState>,
    hidden: bool,
    tray: Option<platform::Tray>,
    warned: BTreeSet<String>,
    alerts_since: u64,
    tool_id: u64,
    import_review: Option<tools::ImportReview>,
    ignored_ports: BTreeSet<u16>,
    picker: Option<(Selection, platform::Picker)>,
    data: PathBuf,
    preferences: platform::Preferences,
    workspace: WorkspacePreferences,
    icons: editor::IconPreferences,
    automatic_icons: BTreeMap<String, String>,
    project_images: RefCell<BTreeMap<String, slint::Image>>,
    next_icon: bool,
    page: Page,
    project: String,
    selected: String,
    snapshot: Value,
    android: android::State,
    query: String,
    project_query: String,
    all_processes: bool,
    loaded: bool,
    pending_refresh: Option<Refresh>,
    pending_log: bool,
    last_refresh: Instant,
    last_external: Option<Instant>,
    external_pending: bool,
    last_log: Instant,
    log_light: bool,
    detail: Option<(DetailKey, Value)>,
    project_details: Option<(String, Value)>,
    log: Option<(DetailKey, String, String)>,
    styled_log: slint::StyledText,
    editor_alias: Option<String>,
    pending_preview: Option<String>,
    confirm: Option<Confirmation>,
    stopping: bool,
    send: Sender<Job>,
    results: Sender<(Reply, ResultValue)>,
    receive: Receiver<(Reply, ResultValue)>,
}

fn slint_model<T: Clone + 'static>(rows: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(rows))
}

impl App {
    fn new(options: Options) -> Self {
        let data = options.data.clone();
        let workspace = WorkspacePreferences::load(&data);
        let page = Page::ALL
            .get(if workspace.restore_page {
                workspace.last_page
            } else {
                workspace.startup_page
            })
            .copied()
            .unwrap_or(Page::Projects);
        let all_processes = workspace.windows_processes;
        let (send, requests) = mpsc::channel::<Job>();
        let (responses, receive) = mpsc::channel();
        let results = responses.clone();
        std::thread::spawn(move || {
            let mut endpoint = None::<Endpoint>;
            while let Ok(job) = requests.recv() {
                let result = model::execute(&mut endpoint, &options, job.operation);
                if responses.send((job.reply, result)).is_err() {
                    break;
                }
            }
        });
        Self {
            results,
            window: None,
            window_state: None,
            hidden: false,
            tray: None,
            warned: BTreeSet::new(),
            alerts_since: 0,
            tool_id: 0,
            import_review: None,
            ignored_ports: BTreeSet::new(),
            picker: None,
            preferences: platform::Preferences::load(&data),
            workspace,
            icons: editor::IconPreferences::load(&data),
            data,
            automatic_icons: BTreeMap::new(),
            next_icon: false,
            project_images: RefCell::default(),
            page,
            project: String::new(),
            selected: String::new(),
            snapshot: Value::Null,
            android: android::State::default(),
            query: String::new(),
            project_query: String::new(),
            all_processes,
            loaded: false,
            pending_refresh: None,
            pending_log: false,
            last_refresh: Instant::now(),
            last_external: None,
            external_pending: false,
            last_log: Instant::now(),
            log_light: false,
            detail: None,
            project_details: None,
            log: None,
            styled_log: slint::StyledText::default(),
            editor_alias: None,
            pending_preview: None,
            confirm: None,
            stopping: false,
            send,
            receive,
        }
    }

    fn job(&self, reply: Reply, operation: Task) {
        if self.send.send(Job { reply, operation }).is_err() {
            self.notice("Portrove could not contact its workspace worker.");
        }
    }

    fn call(
        &self,
        reply: Reply,
        method: &'static str,
        route: impl Into<String>,
        body: Option<Value>,
    ) {
        self.job(reply, Task::Call(method, route.into(), body));
    }

    fn overview(&self) -> &Value {
        &self.snapshot["overview"]
    }

    fn project(&self, alias: &str) -> &Value {
        find(&self.overview()["projects"], "alias", alias)
    }

    fn project_run(&self, alias: &str) -> &Value {
        find(&self.overview()["runs"], "alias", alias)
    }

    fn selected_run(&self) -> &Value {
        match self.page {
            Page::Projects => self.project_run(&self.project),
            Page::Processes => find(&self.overview()["runs"], "id", &self.selected),
            Page::Activity => find(&self.snapshot["items"]["runs"], "id", &self.selected),
            _ => &Value::Null,
        }
    }

    fn log_id(&self) -> &str {
        let id = text(&self.selected_run()["id"]);
        if self.page == Page::Projects && id.is_empty() {
            text(&find(&self.overview()["last_runs"], "alias", &self.project)["id"])
        } else {
            id
        }
    }

    fn detail_key(&self) -> DetailKey {
        DetailKey {
            page: self.page,
            project: self.project.clone(),
            row: self.selected.clone(),
        }
    }

    fn mode(&self) -> bool {
        match self.page {
            Page::Ports => self.workspace.all_ports,
            Page::Processes => self.all_processes,
            _ => false,
        }
    }

    fn refresh(&mut self) {
        let key = Refresh(self.page, self.mode());
        if self.stopping || self.pending_refresh == Some(key) {
            return;
        }
        self.pending_refresh = Some(key);
        self.last_refresh = Instant::now();
        if let Some(window) = &self.window {
            let clients = crate::mcp::connected(&self.data);
            window.set_mcp_clients(clients.join(", ").into());
        }
        if !self.loaded
            && let Some(window) = &self.window
        {
            window.set_loading(true);
        }
        self.job(Reply::Refresh(key), Task::Refresh(key.0, key.1));
    }

    fn notice(&self, message: &str) {
        if let Some(window) = &self.window {
            window.set_status_message(message.into());
        }
    }

    fn save_workspace(&self) {
        if let Err(error) = self.workspace.save(&self.data) {
            self.notice(&error.to_string());
        }
    }

    fn navigate(&mut self, page: Page) {
        self.page = page;
        if let Some(index) = Page::ALL.iter().position(|current| *current == page)
            && self.workspace.last_page != index
        {
            self.workspace.last_page = index;
            self.save_workspace();
        }
        self.project.clear();
        self.project_details = None;
        self.selected.clear();
        self.query.clear();
        self.detail = None;
        self.clear_log();
        if self.loaded {
            self.snapshot["items"] = Value::Null;
        }
        if let Some(window) = &self.window {
            window.set_workspace_query("".into());
        }
        self.render();
        self.refresh();
    }

    fn clear_log(&mut self) {
        self.log = None;
        self.styled_log = slint::StyledText::default();
        if let Some(window) = &self.window {
            window.set_log_text(slint::StyledText::default());
        }
    }

    fn select(&mut self, key: String) {
        if self.selected == key {
            return;
        }
        self.selected = key;
        self.detail = None;
        self.clear_log();
        if self.page == Page::Projects && self.selected == "logs" {
            self.read_logs();
        }
        self.render();
    }

    fn inspect(&mut self, alias: String) {
        if self.project(&alias).is_null() {
            return;
        }
        self.project = alias;
        self.project_details = None;
        self.selected = "overview".into();
        self.query.clear();
        self.detail = None;
        self.clear_log();
        self.read_project_details();
        self.render();
    }

    fn take_responses(&mut self) {
        while let Ok((reply, result)) = self.receive.try_recv() {
            self.respond(reply, result);
        }
    }

    fn tick(&mut self) {
        if let Some((_, picker)) = &self.picker {
            if !picker.is_finished() {
                return;
            }
            if let Some((selection, handle)) = self.picker.take() {
                let result = handle
                    .join()
                    .unwrap_or_else(|_| Err(io::Error::other("Picker failed")));
                self.finish_picker(selection, result);
            }
        }
        self.take_responses();
        if self.hidden
            && !self.stopping
            && self.workspace.alerts
            && self.last_refresh.elapsed() >= Duration::from_secs(30)
        {
            self.last_refresh = Instant::now();
            self.call(
                Reply::Alerts(self.alerts_since),
                "POST",
                "/api/tray-alerts",
                Some(serde_json::json!({"since": self.alerts_since})),
            );
        }
        if self.hidden || self.stopping {
            return;
        }
        let interval = match self.page {
            Page::Android => Duration::from_secs(15),
            Page::Processes if self.all_processes => Duration::from_secs(10),
            _ => Duration::from_millis(self.workspace.refresh_ms.clamp(1000, 10000)),
        };
        if self.last_refresh.elapsed() >= interval {
            self.refresh();
        }
        if let Some(window) = &self.window {
            if !window.get_show_external() {
                self.last_external = None;
            } else if !self.external_pending
                && self
                    .last_external
                    .is_none_or(|at| at.elapsed() >= Duration::from_secs(15))
            {
                self.external_pending = true;
                self.last_external = Some(Instant::now());
                self.call(Reply::External, "GET", "/api/review", None);
            }
        }
        if (self.log.is_some() || (self.page == Page::Projects && self.selected == "logs"))
            && self.last_log.elapsed() >= Duration::from_millis(900)
        {
            self.read_logs();
        }
        if !self.next_icon && self.pending_refresh.is_none() && self.page == Page::Projects {
            self.read_icon();
        }
    }

    fn start_quit(&mut self) {
        if self.stopping {
            return;
        }
        self.stopping = true;
        self.notice("Stopping managed runs…");
        self.call(
            Reply::Quit,
            "POST",
            "/api/shutdown",
            Some(serde_json::json!({})),
        );
    }

    fn remember_window(&mut self) {
        if let Some(window) = &self.window {
            let window = window.window();
            self.window_state = Some(WindowState {
                size: window.size(),
                position: window.position(),
                maximized: window.is_maximized(),
            });
        }
    }
}

fn set_callbacks(window: &Portrove, state: &State) {
    use slint::winit_030::{EventResult, WinitWindowAccessor, winit::event::WindowEvent};
    let weak = Rc::downgrade(state);
    let ui = window.as_weak();
    window.window().on_winit_window_event(move |_, event| {
        let Some(ui) = ui.upgrade() else {
            return EventResult::Propagate;
        };
        match event {
            WindowEvent::ThemeChanged(theme) => {
                if let Some(state) = weak.upgrade()
                    && state
                        .try_borrow()
                        .is_ok_and(|app| app.workspace.system_theme)
                {
                    ui.set_light_theme(*theme == slint::winit_030::winit::window::Theme::Light);
                }
            }
            WindowEvent::HoveredFile(_) => ui.set_dragging_folder(ui.get_can_drop()),
            WindowEvent::HoveredFileCancelled => ui.set_dragging_folder(false),
            WindowEvent::DroppedFile(path) => {
                ui.set_dragging_folder(false);
                if ui.get_can_drop()
                    && let Some(state) = weak.upgrade()
                {
                    let mut app = state.borrow_mut();
                    if app.picker.is_none()
                        && path.is_dir()
                        && let Some(folder) = path.to_str()
                    {
                        app.tools(&format!("import:{folder}"));
                    } else {
                        app.notice("Drop a project folder, not a file.");
                    }
                }
            }
            _ => {}
        }
        EventResult::Propagate
    });
    let ui = window.as_weak();
    window.on_resize_edge(move |index| {
        use slint::winit_030::winit::window::ResizeDirection::*;
        let directions = [
            NorthWest, North, NorthEast, West, East, SouthWest, South, SouthEast,
        ];
        if let Some(ui) = ui.upgrade()
            && let Some(dir) = directions.get(index as usize)
        {
            ui.window().with_winit_window(|native| {
                if !native.is_maximized() {
                    let _ = native.drag_resize_window(*dir);
                }
            });
        }
    });
    let ui = window.as_weak();
    window.on_frame_action(move |key| {
        let Some(ui) = ui.upgrade() else { return };
        ui.window().with_winit_window(|native| match key.as_str() {
            "close" => platform::request_close(ui.window()),
            "minimize" => native.set_minimized(true),
            "maximize" => native.set_maximized(!native.is_maximized()),
            "move" => {
                let _ = native.drag_window();
            }
            _ => {}
        });
    });
    let weak = Rc::downgrade(state);
    window.on_navigate(move |index| {
        if let Some(state) = weak.upgrade()
            && let Some(page) = Page::ALL.get(index as usize)
        {
            state.borrow_mut().navigate(*page);
        }
    });
    let weak = Rc::downgrade(state);
    window.on_filter_projects(move |query, running, sort| {
        if let Some(state) = weak.upgrade() {
            let mut state = state.borrow_mut();
            state.project_query = query.to_string();
            if state.workspace.running_only != running || state.workspace.sort != sort {
                state.workspace.running_only = running;
                state.workspace.sort = sort;
                state.save_workspace();
            }
            state.render_projects();
        }
    });
    let weak = Rc::downgrade(state);
    window.on_inspect(move |alias| {
        if let Some(state) = weak.upgrade() {
            state.borrow_mut().inspect(alias.to_string());
        }
    });
    let weak = Rc::downgrade(state);
    window.on_filter(move |query| {
        if let Some(state) = weak.upgrade() {
            let mut state = state.borrow_mut();
            state.query = query.to_string();
            state.render();
        }
    });
    let weak = Rc::downgrade(state);
    window.on_filter_quick(move |query| {
        if let Some(state) = weak.upgrade() {
            state.borrow().render_quick(&query);
        }
    });
    let weak = Rc::downgrade(state);
    window.on_select(move |key| {
        if let Some(state) = weak.upgrade() {
            state.borrow_mut().select(key.to_string());
        }
    });
    let weak = Rc::downgrade(state);
    window.on_row_action(move |row, key| {
        if let Some(state) = weak.upgrade() {
            let mut state = state.borrow_mut();
            state.select(row.to_string());
            state.action(&key);
        }
    });
    let weak = Rc::downgrade(state);
    window.on_android_action(move |key, value| {
        if let Some(state) = weak.upgrade() {
            state.borrow_mut().android_action(&key, &value);
        }
    });
    let weak = Rc::downgrade(state);
    window.on_mode_changed(move |enabled| {
        if let Some(state) = weak.upgrade() {
            state.borrow_mut().set_mode(enabled);
        }
    });
    let weak = Rc::downgrade(state);
    window.on_refresh(move || {
        if let Some(state) = weak.upgrade() {
            state.borrow_mut().refresh();
        }
    });
    let weak = Rc::downgrade(state);
    window.on_action(move |key| {
        if let Some(state) = weak.upgrade() {
            state.borrow_mut().action(&key);
        }
    });
    let weak = Rc::downgrade(state);
    window.on_edit_action(move |key, value| {
        if let Some(state) = weak.upgrade() {
            state.borrow_mut().edit(&key, &value);
        }
    });
    let weak = Rc::downgrade(state);
    window.window().on_close_requested(move || {
        let Some(state) = weak.upgrade() else {
            return CloseRequestResponse::HideWindow;
        };
        let mut app = state.borrow_mut();
        if app.picker.is_some() {
            return CloseRequestResponse::KeepWindowShown;
        }
        app.remember_window();
        if app.preferences.quit_on_close {
            app.action("quit");
            return CloseRequestResponse::KeepWindowShown;
        }
        app.hidden = true;
        app.alerts_since = crate::activity::timestamp();
        if app.preferences.release_window_on_close {
            let weak = Rc::downgrade(&state);
            slint::Timer::single_shot(Duration::ZERO, move || {
                if let Some(state) = weak.upgrade() {
                    let mut app = state.borrow_mut();
                    if app.hidden {
                        app.window.take();
                        app.automatic_icons.clear();
                        app.project_images.get_mut().clear();
                        app.clear_log();
                        app.detail = None;
                        app.project_details = None;
                        app.android = android::State::default();
                        app.loaded = false;
                        app.last_external = None;
                        app.pending_refresh = None;
                        app.snapshot = Value::Null;
                        // Let the renderer finish dropping its window resources first.
                        slint::Timer::single_shot(Duration::from_millis(250), move || {
                            if let Some(state) = weak.upgrade()
                                && state.borrow().window.is_none()
                            {
                                platform::release_heap();
                            }
                        });
                    }
                }
            });
        }
        CloseRequestResponse::HideWindow
    });
}

fn system_light(window: &Portrove) -> bool {
    use slint::winit_030::{WinitWindowAccessor, winit::window::Theme};
    window
        .window()
        .with_winit_window(|native| native.theme() == Some(Theme::Light))
        .unwrap_or(false)
}

fn show(state: &State) -> Result<(), slint::PlatformError> {
    let mut app = state.borrow_mut();
    if app.stopping || app.picker.is_some() {
        return Ok(());
    }
    if app.window.is_none() {
        let window = Portrove::new()?;
        window.set_starting(app.window_state.is_none());
        window.set_version(env!("CARGO_PKG_VERSION").into());
        window.set_projects_query(app.project_query.as_str().into());
        window.set_project_scope(i32::from(app.workspace.running_only));
        window.set_sort_index(app.workspace.sort.clamp(0, 2));
        assets::install(&window);
        set_callbacks(&window, state);
        if let Some(geometry) = &app.window_state {
            window.window().set_size(geometry.size);
            window.window().set_position(geometry.position);
            window.window().set_maximized(geometry.maximized);
        }
        app.window = Some(window);
        app.read_project_details();
    }
    app.hidden = false;
    app.render();
    if let Some(window) = &app.window {
        window.show()?;
        if app.workspace.system_theme {
            window.set_light_theme(system_light(window));
        }
        platform::foreground(window.window());
        window.invoke_focus_shortcuts();
    }
    app.refresh();
    Ok(())
}

pub fn open(options: Options) -> io::Result<()> {
    fs::create_dir_all(&options.data)?;
    let Some(instance) = platform::Instance::acquire(&options.data)? else {
        return Ok(());
    };
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .select()
        .map_err(io::Error::other)?;
    let state = Rc::new(RefCell::new(App::new(options)));
    let opener = Rc::downgrade(&state);
    let quitter = Rc::downgrade(&state);
    let tray = instance.install(
        move |destination| {
            let Some(state) = opener.upgrade() else {
                return;
            };
            if let Err(error) = show(&state) {
                state.borrow().notice(&error.to_string());
            } else if let Some(page) = destination {
                let mut app = state.borrow_mut();
                if let Some(window) = &app.window {
                    window.set_settings_open(false);
                }
                app.navigate(page);
            }
        },
        move || {
            if let Some(state) = quitter.upgrade()
                && state.borrow().picker.is_none()
                && show(&state).is_ok()
            {
                state.borrow_mut().action("quit");
            }
        },
    )?;
    state.borrow_mut().tray = Some(tray);
    show(&state).map_err(io::Error::other)?;
    let timer = slint::Timer::default();
    let ticking = Rc::downgrade(&state);
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(200),
        move || {
            if let Some(state) = ticking.upgrade()
                && let Ok(mut app) = state.try_borrow_mut()
            {
                app.tick();
            }
        },
    );
    slint::run_event_loop_until_quit().map_err(io::Error::other)
}
