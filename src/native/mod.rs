mod controls;
use crate::dashboard_model as model;

use crate::{Options, folder};
use controls::*;
use model::*;
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::hash_map::DefaultHasher,
    fs,
    hash::{Hash, Hasher},
    io,
    mem::size_of,
    os::windows::fs::OpenOptionsExt,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::SystemServices::{SS_NOPREFIX, SS_RIGHT},
    UI::{
        Controls::{DRAWITEMSTRUCT, ODS_FOCUS, ODS_SELECTED},
        Input::KeyboardAndMouse::*,
        WindowsAndMessaging::*,
    },
};

const LIST: usize = 40;
const FILTER: usize = 41;
const NAV: usize = 100;
const ACTION: usize = 200;
const QUIT: usize = 400;
const FORM: usize = 500;
const JOB_READY: u32 = WM_APP + 3;
const WIDTH: i32 = 1080;
const HEIGHT: i32 = 730;
const SIDE: i32 = 161;
const ACTIONS: usize = 8;
const FIELDS: [&str; 6] = [
    "Name",
    "Local alias",
    "Project folder",
    "Startup command",
    "App port",
    "Android AVD",
];

#[derive(Clone, Copy)]
enum Action {
    None,
    Add,
    Edit,
    Start,
    Stop,
    Open,
    Details,
    Logs,
    Copy,
    Refresh,
    Alternate,
    Browse,
    Preview,
    Suggest,
    Save,
    Cancel,
    Remove,
    Measure,
    Folder,
    Config,
    Inspect,
    Recommend,
    RetryRun,
    ToggleTray,
}

struct Ui {
    window: HWND,
    data: PathBuf,
    jobs: Option<Sender<Request>>,
    responses: Option<Receiver<Response>>,
    page: Page,
    all_ports: bool,
    all_processes: bool,
    snapshot: Value,
    pending: Option<(Page, bool)>,
    rows: Vec<Row>,
    form: Option<String>,
    suggested: String,
    detail: Option<(Page, String, String)>,
    showing_log: bool,
    detail_text: String,
    log_focus: Option<(Page, String)>,
    closing: bool,
    tray_added: bool,
    tray_icon: HICON,
    explorer_message: u32,
    regular: HFONT,
    bold: HFONT,
    title_font: HFONT,
    mono: HFONT,
    canvas: HBRUSH,
    panel: HBRUSH,
    title: HWND,
    metrics: HWND,
    status: HWND,
    footer: HWND,
    filter: HWND,
    list: HWND,
    body: HWND,
    quit: HWND,
    nav: [HWND; 6],
    actions: [HWND; ACTIONS],
    action_map: [Action; ACTIONS],
    fields: [HWND; 6],
    captions: [HWND; 6],
    action_len: usize,
}

impl Ui {
    fn new(data: PathBuf, icon: HICON) -> Self {
        Self {
            window: null_mut(),
            data,
            jobs: None,
            responses: None,
            page: Page::Projects,
            all_ports: false,
            all_processes: false,
            snapshot: Value::Null,
            pending: None,
            rows: Vec::new(),
            form: None,
            suggested: String::new(),
            detail: None,
            showing_log: false,
            detail_text: String::new(),
            log_focus: None,
            closing: false,
            tray_added: false,
            tray_icon: icon,
            explorer_message: 0,
            regular: null_mut(),
            bold: null_mut(),
            title_font: null_mut(),
            mono: null_mut(),
            canvas: null_mut(),
            panel: null_mut(),
            title: null_mut(),
            metrics: null_mut(),
            status: null_mut(),
            footer: null_mut(),
            filter: null_mut(),
            list: null_mut(),
            body: null_mut(),
            quit: null_mut(),
            nav: [null_mut(); 6],
            actions: [null_mut(); ACTIONS],
            action_map: [Action::None; ACTIONS],
            fields: [null_mut(); 6],
            captions: [null_mut(); 6],
            action_len: 0,
        }
    }

    fn create(&mut self, window: HWND) {
        self.window = window;
        self.regular = font(15, false, "Segoe UI");
        self.bold = font(15, true, "Segoe UI");
        self.title_font = font(30, true, "Segoe UI");
        self.mono = font(14, false, "Cascadia Mono");
        unsafe {
            self.canvas = CreateSolidBrush(CANVAS);
            self.panel = CreateSolidBrush(PANEL);
            self.explorer_message = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
        }
        theme(window);
        self.title = label(window, 20);
        self.metrics = control(window, "STATIC", SS_RIGHT as u32 | SS_NOPREFIX as u32, 21);
        self.status = label(window, 22);
        self.footer = label(window, 23);
        self.filter = edit(window, FILTER, ES_AUTOHSCROLL as u32);
        self.list = control(
            window,
            "LISTBOX",
            WS_TABSTOP
                | WS_VSCROLL
                | LBS_NOTIFY as u32
                | LBS_OWNERDRAWFIXED as u32
                | LBS_HASSTRINGS as u32
                | LBS_NOINTEGRALHEIGHT as u32,
            LIST,
        );
        self.body = edit(
            window,
            43,
            WS_VSCROLL | ES_READONLY as u32 | ES_MULTILINE as u32 | ES_AUTOVSCROLL as u32,
        );
        self.quit = button(window, QUIT);
        set(self.quit, "Quit Portrove");
        for (index, page) in Page::ALL.iter().enumerate() {
            self.nav[index] = button(window, NAV + index);
            set(self.nav[index], page.name());
        }
        for (index, hwnd) in self.actions.iter_mut().enumerate() {
            *hwnd = button(window, ACTION + index);
        }
        for (index, &caption) in FIELDS.iter().enumerate() {
            self.captions[index] = label(window, 600 + index);
            self.fields[index] = edit(window, FORM + index, ES_AUTOHSCROLL as u32);
            set(self.captions[index], caption);
        }
        for control in [
            self.title,
            self.metrics,
            self.status,
            self.footer,
            self.filter,
            self.list,
            self.body,
            self.quit,
        ]
        .into_iter()
        .chain(self.nav)
        .chain(self.actions)
        .chain(self.fields)
        .chain(self.captions)
        {
            use_font(control, self.regular);
        }
        use_font(self.title, self.title_font);
        unsafe {
            SendMessageW(self.list, LB_SETITEMHEIGHT, 0, 54);
            SendMessageW(
                self.filter,
                0x1501,
                0,
                wide("Filter this view…").as_ptr() as isize,
            );
            SetTimer(window, 1, 2200, None);
        }
        self.tray_added = tray(window, self.tray_icon, true);
        self.switch(Page::Projects);
        set(self.status, "Connecting to Portrove…");
    }

    fn start_worker(&mut self, options: Options) {
        let (jobs, requests) = mpsc::channel::<Request>();
        let (output, responses) = mpsc::channel::<Response>();
        self.jobs = Some(jobs);
        self.responses = Some(responses);
        let hwnd = self.window as usize;
        thread::spawn(move || {
            let mut endpoint = None;
            for request in requests {
                let data = execute(&mut endpoint, &options, request.task);
                if output.send((request.reply, data)).is_err() {
                    break;
                }
                unsafe {
                    PostMessageW(hwnd as HWND, JOB_READY, 0, 0);
                }
            }
        });
        self.refresh(true);
    }

    fn submit(&self, reply: Reply, task: Task) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(Request { task, reply });
        }
    }

    fn request(
        &self,
        reply: Reply,
        method: &'static str,
        route: impl Into<String>,
        body: Option<Value>,
    ) {
        self.submit(reply, Task::Call(method, route.into(), body));
    }

    fn refresh(&mut self, manual: bool) {
        if self.jobs.is_none() || self.closing || self.form.is_some() {
            return;
        }
        if !manual
            && !matches!(
                self.page,
                Page::Projects | Page::Ports | Page::Processes | Page::Activity
            )
        {
            return;
        }
        if !manual && self.page == Page::Processes && self.all_processes {
            return;
        }
        let all = self.all_enabled();
        if self.pending == Some((self.page, all)) {
            return;
        }
        self.pending = Some((self.page, all));
        self.submit(
            Reply::Refresh(self.page, all),
            Task::Refresh(self.page, all),
        );
    }

    fn all_enabled(&self) -> bool {
        match self.page {
            Page::Ports => self.all_ports,
            Page::Processes => self.all_processes,
            _ => false,
        }
    }

    fn switch(&mut self, page: Page) {
        self.page = page;
        self.form = None;
        self.detail = None;
        self.log_focus = None;
        self.showing_log = false;
        self.rows.clear();
        unsafe {
            SendMessageW(self.list, LB_RESETCONTENT, 0, 0);
        }
        set(self.filter, "");
        self.render_rows(None);
        self.refresh(true);
        repaint(self.window);
    }

    fn process_responses(&mut self) {
        while let Some((reply, result)) = self.responses.as_ref().and_then(|r| r.try_recv().ok()) {
            if let Reply::Refresh(page, all) = reply
                && self.pending == Some((page, all))
            {
                self.pending = None;
            }
            if reply == Reply::Quit {
                unsafe {
                    PostMessageW(self.window, WM_APP + 8, 0, 0);
                }
                return;
            }
            let value = match result {
                Ok(value) => value,
                Err(error) => {
                    set(self.status, &error);
                    if matches!(
                        reply,
                        Reply::Detail(..) | Reply::Logs(..) | Reply::Preview(..)
                    ) {
                        self.write_detail(&error);
                    }
                    continue;
                }
            };
            match reply {
                Reply::Refresh(page, all) if self.page == page && self.all_enabled() == all => {
                    let selected = self.selection().map(|r| r.key.clone());
                    self.snapshot = value;
                    self.metrics();
                    if self.form.is_none() {
                        self.render_rows(selected.as_deref());
                    }
                    if text(&self.snapshot["items"]["notice"]).is_empty() {
                        set(self.status, "");
                    } else {
                        set(self.status, text(&self.snapshot["items"]["notice"]));
                    }
                    if let Some((page, key)) = self.log_focus.clone()
                        && let Some(row) = self.selection().cloned()
                    {
                        let id = self.run_id(&row).to_owned();
                        if !id.is_empty() && self.running(&row) {
                            self.request(
                                Reply::Logs(page, key),
                                "GET",
                                format!("/api/logs/{id}"),
                                None,
                            );
                        }
                    }
                }
                Reply::Changed => {
                    self.detail = None;
                    self.refresh(true);
                }
                Reply::Saved => {
                    self.form = None;
                    self.switch(Page::Projects);
                }
                Reply::Detail(page, key) if self.matches_selection(page, &key) => {
                    let content = if value["bytes"].is_u64() && page == Page::Projects {
                        format!(
                            "Project size\n\nSize on disk   {}\nFiles   {}\nSkipped entries   {}",
                            mib(&value["bytes"]),
                            display(&value["files"]),
                            display(&value["skipped"])
                        )
                    } else if page == Page::Projects {
                        details(&value)
                    } else if page == Page::Android {
                        android_details(&value, &self.snapshot["items"])
                    } else {
                        serde_json::to_string_pretty(&value).unwrap_or_default()
                    };
                    self.detail = Some((page, key, content));
                    self.showing_log = false;
                    self.presentation();
                }
                Reply::Logs(page, key) if self.matches_selection(page, &key) => {
                    self.detail = Some((page, key, clean_log(text(&value["text"]))));
                    self.showing_log = true;
                    self.presentation();
                }
                Reply::Preview(path)
                    if self.form.is_some() && get(self.fields[2]).trim() == path =>
                {
                    if get(self.fields[0]).trim().is_empty() {
                        let name = text(&value["name"]);
                        set(self.fields[0], name);
                        if get(self.fields[1]).is_empty() {
                            set(self.fields[1], &alias(name));
                        }
                    }
                    self.suggested = values(&value["commands"]).next().map_or("", text).into();
                    let mut preview = stack(&value["stack"]);
                    if !self.suggested.is_empty() {
                        preview
                            .push_str(&format!("\nSuggested startup command\n{}", self.suggested));
                    }
                    self.write_detail(&preview);
                    self.update_actions();
                }
                _ => {}
            }
        }
    }

    fn metrics(&self) {
        let runs = &self.snapshot["overview"]["runs"];
        let count = values(runs).count();
        let ram: u64 = values(runs).filter_map(|r| r["ram"].as_u64()).sum();
        let cpu: f64 = values(runs).filter_map(|r| r["cpu"].as_f64()).sum();
        set(
            self.metrics,
            &format!(
                "{count} managed     CPU {:.1}%     RAM {:.1} MiB",
                cpu.min(100.0),
                ram as f64 / 1048576.0
            ),
        );
    }

    fn render_rows(&mut self, previous: Option<&str>) {
        let filter = get(self.filter).to_lowercase();
        let mut next = rows(self.page, &self.snapshot, self.all_enabled());
        if !filter.is_empty() {
            next.retain(|row| row.searchable.contains(&filter));
        }
        if self.rows != next {
            let selected = previous.and_then(|key| next.iter().position(|row| row.key == key));
            unsafe {
                let top = SendMessageW(self.list, LB_GETTOPINDEX, 0, 0);
                SendMessageW(self.list, WM_SETREDRAW, 0, 0);
                SendMessageW(self.list, LB_RESETCONTENT, 0, 0);
                for row in &next {
                    SendMessageW(
                        self.list,
                        LB_ADDSTRING,
                        0,
                        wide(&row.title).as_ptr() as isize,
                    );
                }
                if !next.is_empty() {
                    SendMessageW(self.list, LB_SETCURSEL, selected.unwrap_or_default(), 0);
                    if selected.is_some() {
                        SendMessageW(self.list, LB_SETTOPINDEX, top.max(0) as usize, 0);
                    }
                }
                self.rows = next;
                SendMessageW(self.list, WM_SETREDRAW, 1, 0);
            }
            repaint(self.list);
        }
        self.presentation();
    }

    fn selection(&self) -> Option<&Row> {
        self.rows.get(selected(self.list)?)
    }
    fn matches_selection(&self, page: Page, key: &str) -> bool {
        self.page == page
            && self.form.is_none()
            && self.selection().map_or("", |row| row.key.as_str()) == key
    }
    fn project(&self, key: &str) -> &Value {
        find(&self.snapshot["overview"]["projects"], "alias", key)
    }
    fn run(&self, row: &Row) -> &Value {
        match self.page {
            Page::Projects => find(&self.snapshot["overview"]["runs"], "alias", &row.key),
            Page::Processes => find(&self.snapshot["overview"]["runs"], "id", &row.key),
            Page::Activity => find(&self.snapshot["items"]["runs"], "id", &row.key),
            _ => &Value::Null,
        }
    }
    fn running(&self, row: &Row) -> bool {
        self.page != Page::Activity && !self.run(row).is_null()
    }
    fn run_id<'a>(&'a self, row: &'a Row) -> &'a str {
        let run = self.run(row);
        if self.page == Page::Activity {
            return &row.key;
        }
        if !run.is_null() {
            return text(&run["id"]);
        }
        text(&find(&self.snapshot["overview"]["last_runs"], "alias", &row.key)["id"])
    }
    fn port(&self, row: &Row) -> &Value {
        values(&self.snapshot["overview"]["ports"])
            .find(|p| format!("{}|{}", address(p), p["pid"]) == row.key)
            .unwrap_or(&Value::Null)
    }

    fn presentation(&mut self) {
        if self.form.is_some() {
            return;
        }
        set(self.title, self.page.name());
        set(
            self.footer,
            match self.page {
                Page::Projects => "Local project library",
                Page::Ports => {
                    if self.all_ports {
                        "All listening TCP ports"
                    } else {
                        "Development ports"
                    }
                }
                Page::Processes => {
                    if self.all_processes {
                        "Windows process snapshot"
                    } else {
                        "Portrove-managed process trees"
                    }
                }
                Page::Android => "Configured emulators and ADB devices",
                Page::Activity => "Recent runs",
                Page::Settings => "Workspace settings and integrations",
            },
        );
        let active = self.selection().map(|row| row.key.as_str()).unwrap_or("");
        let detail = self
            .detail
            .as_ref()
            .filter(|(page, key, _)| *page == self.page && key == active)
            .map_or_else(|| self.describe(), |(_, _, text)| text.clone());
        use_font(
            self.body,
            if self.showing_log {
                self.mono
            } else {
                self.regular
            },
        );
        self.write_detail(&detail);
        self.update_actions();
    }

    fn describe(&self) -> String {
        let Some(row) = self.selection() else {
            return match self.page {
                Page::Projects => {
                    "Add a project folder to inspect its stack or start its local server.".into()
                }
                _ => "No matching items. Use Refresh or change the filter.".into(),
            };
        };
        match self.page {
            Page::Projects => {
                let p = self.project(&row.key);
                let run = self.run(row);
                let last = find(&self.snapshot["overview"]["last_runs"], "alias", &row.key);
                let mut result = format!(
                    "{}\n{}\n\nFolder\n  {}\n\nStartup command\n  {}\n\nApp URL\n  {}\n\nAndroid emulator\n  {}",
                    row.title,
                    row.subtitle,
                    display(&p["path"]),
                    display(&p["command"]),
                    display(&run["url"]),
                    display(&p["avd"])
                );
                if !run.is_null() {
                    result.push_str(&format!(
                        "\n\nRuntime\n  CPU {}   ·   RAM {}\n  PIDs {}\n  TCP ports {}",
                        cpu(&run["cpu"]),
                        mib(&run["ram"]),
                        display(&run["pids"]),
                        display(&run["ports"])
                    ));
                }
                if let Some(code) = run["exit_code"]
                    .as_u64()
                    .or_else(|| last["exit_code"].as_u64())
                {
                    result.push_str(&format!(
                        "\n\nExit code {code}. Open Logs to see the run’s output."
                    ));
                }
                result
            }
            Page::Ports => {
                let port = self.port(row);
                format!(
                    "{}\n\nEndpoint\n  {}\n\nProcess\n  {}   ·   PID {}\n\nSource\n  {}",
                    row.title,
                    address(port),
                    display(&port["name"]),
                    display(&port["pid"]),
                    if port["managed"] == true {
                        "Portrove"
                    } else {
                        "Windows / external"
                    }
                )
            }
            Page::Processes if self.all_processes => format!(
                "{}\n{}\n\nWindows process snapshot. Managed processes can be stopped from Managed runs.",
                row.title, row.subtitle
            ),
            Page::Processes => {
                let run = self.run(row);
                format!(
                    "{}\n{}\n\nCPU   {}\nRAM   {}\nUptime   {} s\n\nOwned PIDs\n  {}\n\nPorts\n  {}",
                    row.title,
                    row.subtitle,
                    cpu(&run["cpu"]),
                    mib(&run["ram"]),
                    display(&run["age"]),
                    display(&run["pids"]),
                    display(&run["ports"])
                )
            }
            Page::Android => {
                if let Some(name) = row.key.strip_prefix("avd:") {
                    let avd = find(&self.snapshot["items"]["avds"], "name", name);
                    let related = values(&avd["projects"])
                        .map(|p| display(&p["name"]))
                        .collect::<Vec<_>>()
                        .join(", ");
                    format!(
                        "{name}\n{}\n\nAVD folder\n  {}\n\nConfigured projects\n  {}",
                        row.subtitle,
                        display(&avd["path"]),
                        if related.is_empty() { "—" } else { &related }
                    )
                } else {
                    format!(
                        "{}\n{}\n\nSerial\n  {}\n\nInspect to view available storage and third-party packages.",
                        row.title,
                        row.subtitle,
                        row.key.strip_prefix("device:").unwrap_or("")
                    )
                }
            }
            Page::Activity => {
                let run = self.run(row);
                format!(
                    "{}\n{}\n\nRun ID\n  {}\n\nRequested port\n  {}\n\nExit code\n  {}",
                    row.title,
                    row.subtitle,
                    row.key,
                    display(&run["port"]),
                    display(&run["exit_code"])
                )
            }
            Page::Settings if row.key == "window" => format!(
                "Window behavior\n\nWhen Portrove closes\n  {}\n\nThe system tray keeps the Rust supervisor running with your managed projects.",
                if self.quit_on_close() {
                    "Quit Portrove and stop managed runs"
                } else {
                    "Keep Portrove in the notification area"
                }
            ),
            Page::Settings => integration(&row.key, &self.data),
        }
    }

    fn write_detail(&mut self, text: &str) {
        let formatted = text.replace("\r\n", "\n").replace('\n', "\r\n");
        if formatted == self.detail_text {
            return;
        }
        set(self.body, &formatted);
        self.detail_text = formatted;
    }

    fn update_actions(&mut self) {
        let row = self.selection().cloned();
        let mut actions = Vec::<(Action, &str)>::new();
        if self.form.is_some() {
            actions.extend([
                (Action::Save, "Save project"),
                (Action::Browse, "Browse…"),
                (Action::Preview, "Detect stack"),
            ]);
            if !self.suggested.is_empty() {
                actions.push((Action::Suggest, "Use suggestion"));
            }
            actions.push((Action::Cancel, "Cancel"));
        } else {
            match self.page {
                Page::Projects => {
                    actions.push((Action::Add, "Add project"));
                    if let Some(row) = &row {
                        let active = self.running(row);
                        let p = self.project(&row.key);
                        if active {
                            actions.push((Action::Stop, "Stop"));
                        } else if !text(&p["command"]).is_empty() || !p["avd"].is_null() {
                            actions.push((Action::Start, "Start"));
                        }
                        if !active {
                            actions.push((Action::Edit, "Edit project"));
                        }
                        if !self.run(row)["url"].is_null() {
                            actions.push((Action::Open, "Open app"));
                        }
                        if !self.run_id(row).is_empty() {
                            actions.push((Action::Logs, "Logs"));
                        }
                        actions.push((Action::Details, "Stack / Git"));
                        if self.showing_log {
                            actions.push((Action::Copy, "Copy logs"));
                        } else {
                            actions.push((Action::Folder, "Open folder"));
                        }
                        actions.push((Action::Measure, "Measure size"));
                        if !active && actions.len() < ACTIONS {
                            actions.push((Action::Remove, "Remove"));
                        }
                    }
                }
                Page::Ports => {
                    actions.extend([
                        (Action::Refresh, "Refresh"),
                        (
                            Action::Alternate,
                            if self.all_ports {
                                "Dev ports"
                            } else {
                                "All ports"
                            },
                        ),
                    ]);
                    if row.is_some() {
                        actions.extend([
                            (Action::Copy, "Copy endpoint"),
                            (Action::Open, "Open endpoint"),
                        ]);
                    }
                }
                Page::Processes => {
                    actions.extend([
                        (Action::Refresh, "Refresh"),
                        (
                            Action::Alternate,
                            if self.all_processes {
                                "Managed runs"
                            } else {
                                "Windows processes"
                            },
                        ),
                    ]);
                    if row.is_some() && !self.all_processes {
                        actions.extend([(Action::Stop, "Stop"), (Action::Logs, "Logs")]);
                        if self.showing_log {
                            actions.push((Action::Copy, "Copy logs"));
                        }
                    }
                }
                Page::Android => {
                    actions.extend([
                        (Action::Refresh, "Refresh"),
                        (Action::Recommend, "Recommend"),
                    ]);
                    if let Some(row) = &row {
                        if row.key.starts_with("avd:") {
                            actions.extend([
                                (Action::Folder, "Open folder"),
                                (Action::Config, "Open config"),
                            ]);
                        } else {
                            actions.push((Action::Inspect, "Inspect device"));
                        }
                    }
                }
                Page::Activity => {
                    actions.push((Action::Refresh, "Refresh"));
                    if let Some(row) = &row {
                        actions.push((Action::Logs, "Logs"));
                        if self.showing_log {
                            actions.push((Action::Copy, "Copy logs"));
                        }
                        let alias = text(&self.run(row)["alias"]);
                        if self.project(alias).is_object()
                            && find(&self.snapshot["overview"]["runs"], "alias", alias).is_null()
                        {
                            actions.push((Action::RetryRun, "Run again"));
                        }
                    }
                }
                Page::Settings => match row.as_ref().map(|r| r.key.as_str()) {
                    Some("window") => actions.push((
                        Action::ToggleTray,
                        if self.quit_on_close() {
                            "Keep in tray"
                        } else {
                            "Quit on close"
                        },
                    )),
                    Some(_) => actions.push((Action::Copy, "Copy prompt")),
                    _ => {}
                },
            }
        }
        self.action_len = actions.len().min(ACTIONS);
        self.action_map = [Action::None; ACTIONS];
        for (i, hwnd) in self.actions.iter().copied().enumerate() {
            let active = actions.get(i);
            if let Some(&(action, title)) = active {
                self.action_map[i] = action;
                set(hwnd, title);
            }
            show(hwnd, active.is_some());
        }
        self.layout();
    }

    fn begin_form(&mut self, key: Option<&str>) {
        let p = key
            .map(|key| self.project(key))
            .unwrap_or(&Value::Null)
            .clone();
        self.form = Some(key.unwrap_or_default().to_owned());
        self.suggested.clear();
        self.showing_log = false;
        self.log_focus = None;
        for (i, field) in ["name", "alias", "path", "command", "port", "avd"]
            .iter()
            .enumerate()
        {
            set(
                self.fields[i],
                if p[field].is_null() {
                    String::new()
                } else {
                    display(&p[field])
                }
                .as_str(),
            );
        }
        use_font(self.body, self.regular);
        set(
            self.title,
            if key.is_some() {
                "Edit project"
            } else {
                "Add project"
            },
        );
        set(
            self.footer,
            "Leave the startup command empty to register a project for inspection.",
        );
        self.write_detail(
            "Choose a folder and select Detect stack to check for frameworks and startup commands.",
        );
        self.update_actions();
        focus(self.fields[2]);
    }

    fn preview(&mut self) {
        let path = get(self.fields[2]).trim().to_owned();
        if !local_folder(&path) {
            set(self.status, "Choose an existing project folder.");
            return;
        }
        self.write_detail("Reading project manifests…");
        self.request(
            Reply::Preview(path.clone()),
            "POST",
            "/api/project-preview",
            Some(json!({"path":path})),
        );
    }

    fn save(&mut self) {
        let inputs = self.fields.map(|hwnd| get(hwnd).trim().to_owned());
        let [name, mut alias_text, path, command, port, avd] = inputs;
        if alias_text.is_empty() {
            alias_text = alias(&name);
        }
        if name.is_empty() || !crate::state::valid_alias(&alias_text) || !local_folder(&path) {
            set(
                self.status,
                "Enter a name, valid local alias, and existing project folder.",
            );
            return;
        }
        let port = if port.is_empty() {
            None
        } else if let Some(port) = port.parse::<u16>().ok().filter(|port| *port > 0) {
            Some(port)
        } else {
            set(self.status, "The port must be between 1 and 65535.");
            return;
        };
        let avd = (!avd.is_empty()).then_some(avd);
        let project = json!({ "name":name,"alias":alias_text,"path":path,"command":command,"port":port,"avd":avd });
        let old = self.form.as_deref().unwrap_or_default();
        if old.is_empty() {
            self.request(Reply::Saved, "POST", "/api/projects", Some(project));
        } else {
            self.request(
                Reply::Saved,
                "PUT",
                format!("/api/projects/{old}"),
                Some(project),
            );
        }
        set(self.status, "Saving project…");
    }

    fn act(&mut self, action: Action) {
        let row = self.selection().cloned();
        let selected = row.as_ref().map(|r| r.key.as_str()).unwrap_or("");
        match action {
            Action::Add => self.begin_form(None),
            Action::Edit => self.begin_form(Some(selected)),
            Action::Browse => match folder::pick(self.window as isize, &get(self.fields[2])) {
                Ok(Some(folder)) => {
                    set(self.fields[2], &folder);
                    self.preview();
                }
                Ok(None) => {}
                Err(error) => set(self.status, &error.to_string()),
            },
            Action::Preview => self.preview(),
            Action::Suggest => set(self.fields[3], &self.suggested),
            Action::Save => self.save(),
            Action::Cancel => self.switch(Page::Projects),
            Action::Refresh => self.refresh(true),
            Action::Alternate => {
                if self.page == Page::Ports {
                    self.all_ports = !self.all_ports;
                }
                if self.page == Page::Processes {
                    self.all_processes = !self.all_processes;
                }
                self.snapshot["items"] = Value::Null;
                self.detail = None;
                self.showing_log = false;
                self.log_focus = None;
                self.render_rows(None);
                self.refresh(true);
            }
            Action::Start | Action::RetryRun => {
                let alias = if matches!(action, Action::RetryRun) {
                    row.as_ref().map_or("", |r| text(&self.run(r)["alias"]))
                } else {
                    selected
                };
                if !alias.is_empty() {
                    self.request(
                        Reply::Changed,
                        "POST",
                        "/api/runs",
                        Some(json!({"alias":alias})),
                    );
                    set(self.status, "Starting project…");
                }
            }
            Action::Stop => {
                if let Some(row) = &row {
                    let id = self.run_id(row);
                    if self.running(row) {
                        self.request(
                            Reply::Changed,
                            "POST",
                            "/api/runs/stop",
                            Some(json!({"id":id})),
                        );
                    }
                }
            }
            Action::Remove => {
                if self.confirm("Remove this project from Portrove? Its files will stay on disk.") {
                    self.request(
                        Reply::Changed,
                        "DELETE",
                        format!("/api/projects/{selected}"),
                        None,
                    );
                }
            }
            Action::Details => {
                self.log_focus = None;
                self.write_detail("Reading stack, versions, and local Git…");
                self.request(
                    Reply::Detail(self.page, selected.into()),
                    "GET",
                    format!("/api/details/{selected}"),
                    None,
                );
            }
            Action::Measure => {
                self.log_focus = None;
                self.write_detail("Measuring the project folder…");
                self.request(
                    Reply::Detail(self.page, selected.into()),
                    "GET",
                    format!("/api/disk/{selected}"),
                    None,
                );
            }
            Action::Logs => {
                if let Some(row) = &row {
                    let id = self.run_id(row).to_owned();
                    if id.is_empty() {
                        return;
                    }
                    self.log_focus = Some((self.page, selected.into()));
                    self.write_detail("Reading run output…");
                    self.request(
                        Reply::Logs(self.page, selected.into()),
                        "GET",
                        format!("/api/logs/{id}"),
                        None,
                    );
                }
            }
            Action::Open => {
                if let Some(row) = &row {
                    let uri = if self.page == Page::Ports {
                        format!("http://{}", address(self.port(row)))
                    } else {
                        text(&self.run(row)["url"]).into()
                    };
                    if uri.starts_with("http://") {
                        self.open_target(&uri, false);
                    }
                }
            }
            Action::Copy => {
                let data = if self.page == Page::Ports {
                    row.as_ref()
                        .map_or_else(String::new, |r| address(self.port(r)))
                } else {
                    self.detail_text.clone()
                };
                match clipboard(self.window, &data) {
                    Ok(()) => set(self.status, "Copied to clipboard."),
                    Err(error) => set(self.status, &error.to_string()),
                }
            }
            Action::Folder | Action::Config => {
                let base = if let Some(name) = selected.strip_prefix("avd:") {
                    text(&find(&self.snapshot["items"]["avds"], "name", name)["path"])
                } else {
                    text(&self.project(selected)["path"])
                };
                if matches!(action, Action::Config) {
                    let path = PathBuf::from(base).join("config.ini");
                    if path.is_file() {
                        self.open_target(&path.to_string_lossy(), false);
                    } else {
                        set(self.status, "AVD configuration is unavailable.");
                    }
                } else if local_folder(base) {
                    self.open_target(base, true);
                }
            }
            Action::Inspect => {
                if let Some(serial) = selected.strip_prefix("device:") {
                    self.request(
                        Reply::Detail(self.page, selected.into()),
                        "POST",
                        "/api/android/device",
                        Some(json!({"serial":serial})),
                    );
                }
            }
            Action::Recommend => self.request(
                Reply::Detail(self.page, selected.into()),
                "POST",
                "/api/android/recommend",
                Some(json!({"min_free_mib":512})),
            ),
            Action::ToggleTray => {
                let mut settings = self.window_settings();
                settings["quit_on_close"] = json!(!self.quit_on_close());
                let target = self.data.join("window-settings.json");
                let temp = self
                    .data
                    .join(format!("window-settings-{}.tmp", std::process::id()));
                let result =
                    fs::write(&temp, settings.to_string()).and_then(|_| fs::rename(temp, target));
                if let Err(error) = result {
                    set(self.status, &error.to_string());
                }
                self.presentation();
            }
            Action::None => {}
        }
    }

    fn open_target(&self, target: &str, folder: bool) {
        if let Err(error) = shell_open(self.window, target, folder) {
            set(self.status, &error.to_string());
        }
    }
    fn window_settings(&self) -> Value {
        fs::read(self.data.join("window-settings.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({}))
    }
    fn quit_on_close(&self) -> bool {
        self.window_settings()["quit_on_close"] == true
    }
    fn confirm(&self, text: &str) -> bool {
        unsafe {
            MessageBoxW(
                self.window,
                wide(text).as_ptr(),
                wide("Portrove").as_ptr(),
                MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
            ) == IDYES
        }
    }
    fn quit(&mut self, ask: bool) {
        if self.closing || (ask && !self.confirm("Quit Portrove and stop its managed runs?")) {
            return;
        }
        self.closing = true;
        self.request(Reply::Quit, "POST", "/api/shutdown", None);
    }

    fn layout(&self) {
        let mut area = RECT::default();
        unsafe {
            GetClientRect(self.window, &mut area);
        }
        let x = SIDE + 22;
        let width = (area.right - x - 22).max(0);
        let h = area.bottom;
        let form = self.form.is_some();
        place(self.title, x, 54, width, 40);
        place(self.metrics, SIDE, 15, (area.right - SIDE - 22).max(0), 24);
        place(self.footer, x, 100, width, 26);
        place(self.status, x, h - 31, width, 23);
        place(self.quit, 12, h - 47, SIDE - 24, 34);
        for (i, hwnd) in self.nav.iter().copied().enumerate() {
            place(hwnd, 12, 66 + i as i32 * 42, SIDE - 24, 35);
            show(hwnd, true);
        }
        for hwnd in [
            self.title,
            self.metrics,
            self.footer,
            self.status,
            self.quit,
            self.body,
        ] {
            show(hwnd, true);
        }
        let columns = (width / 116).clamp(1, ACTIONS as i32) as usize;
        let step = (width / columns as i32).min(164);
        let top = 134;
        let action_rows = self.action_len.div_ceil(columns).max(1) as i32;
        for (i, hwnd) in self
            .actions
            .iter()
            .copied()
            .enumerate()
            .take(self.action_len)
        {
            place(
                hwnd,
                x + (i % columns) as i32 * step,
                top + (i / columns) as i32 * 38,
                step - 7,
                33,
            );
        }
        let y = top + action_rows * 38 + 6;
        show(self.filter, !form);
        show(self.list, !form);
        for hwnd in self.fields.into_iter().chain(self.captions) {
            show(hwnd, form);
        }
        if form {
            let cell = (width - 12) / 2;
            for (i, hwnd) in self.fields.iter().copied().enumerate() {
                let left = x + (i % 2) as i32 * (cell + 12);
                let top = y + (i / 2) as i32 * 59;
                place(self.captions[i], left, top, cell, 19);
                place(hwnd, left, top + 23, cell, 28);
            }
            place(self.body, x, y + 180, width, h - y - 222);
        } else {
            place(self.filter, x, y, width, 31);
            let y = y + 41;
            let list_width = (width * 41 / 100).max(202);
            place(self.list, x, y, list_width, h - y - 43);
            place(
                self.body,
                x + list_width + 16,
                y,
                width - list_width - 16,
                h - y - 43,
            );
        }
    }

    fn draw_item(&self, item: &DRAWITEMSTRUCT) {
        if item.CtlID as usize == LIST {
            let Some(row) = self.rows.get(item.itemID as usize) else {
                return;
            };
            let r = item.rcItem;
            let selected = item.itemState & ODS_SELECTED as u32 != 0;
            fill(item.hDC, &r, if selected { ACTIVE } else { PANEL });
            fill(
                item.hDC,
                &rect(r.left, r.bottom - 1, r.right, r.bottom),
                LINE,
            );
            if selected {
                fill(item.hDC, &rect(r.left, r.top, r.left + 3, r.bottom), ACCENT);
            }
            draw(
                item.hDC,
                &row.title,
                rect(r.left + 14, r.top + 5, r.right - 12, r.top + 27),
                WHITE,
                DT_SINGLELINE | DT_END_ELLIPSIS | DT_VCENTER,
                self.bold,
            );
            draw(
                item.hDC,
                &row.subtitle,
                rect(r.left + 14, r.top + 27, r.right - 12, r.bottom - 4),
                row.color,
                DT_SINGLELINE | DT_END_ELLIPSIS | DT_VCENTER,
                self.regular,
            );
            if item.itemState & ODS_FOCUS as u32 != 0 {
                unsafe {
                    DrawFocusRect(item.hDC, &r);
                }
            }
            return;
        }
        let id = item.CtlID as usize;
        let nav = (NAV..NAV + 6).contains(&id);
        let current = nav && Page::ALL[id - NAV] == self.page;
        let pressed = item.itemState & ODS_SELECTED as u32 != 0;
        let action = (ACTION..ACTION + ACTIONS)
            .contains(&id)
            .then(|| self.action_map[id - ACTION]);
        let primary = matches!(action, Some(Action::Add | Action::Save));
        let danger = matches!(action, Some(Action::Stop));
        let background = if primary {
            if pressed { rgb(224, 226, 229) } else { WHITE }
        } else if current || pressed {
            ACTIVE
        } else if nav || id == QUIT {
            SIDEBAR
        } else {
            PANEL
        };
        fill(item.hDC, &item.rcItem, background);
        let r = item.rcItem;
        if !nav && id != QUIT {
            fill(
                item.hDC,
                &rect(r.left, r.bottom - 1, r.right, r.bottom),
                LINE,
            );
        }
        let text_color = if primary {
            CANVAS
        } else if danger {
            RED
        } else if current {
            ACCENT
        } else {
            WHITE
        };
        let bounds = rect(r.left + 9, r.top, r.right - 9, r.bottom);
        draw(
            item.hDC,
            &get(item.hwndItem),
            bounds,
            text_color,
            DT_SINGLELINE
                | DT_VCENTER
                | DT_END_ELLIPSIS
                | if nav || id == QUIT {
                    DT_LEFT
                } else {
                    DT_CENTER
                },
            if current || primary {
                self.bold
            } else {
                self.regular
            },
        );
        if item.itemState & ODS_FOCUS as u32 != 0 {
            unsafe {
                DrawFocusRect(item.hDC, &bounds);
            }
        }
    }

    fn paint(&self) {
        let mut paint = PAINTSTRUCT::default();
        let dc = unsafe { BeginPaint(self.window, &mut paint) };
        let mut bounds = RECT::default();
        unsafe {
            GetClientRect(self.window, &mut bounds);
        }
        fill(dc, &bounds, CANVAS);
        fill(dc, &rect(0, 0, SIDE, bounds.bottom), SIDEBAR);
        fill(dc, &rect(SIDE - 1, 0, SIDE, bounds.bottom), LINE);
        fill(dc, &rect(0, 42, bounds.right, 43), LINE);
        unsafe {
            DrawIconEx(dc, 15, 9, self.tray_icon, 24, 24, 0, null_mut(), DI_NORMAL);
        }
        draw(
            dc,
            "Portrove",
            rect(47, 0, SIDE - 10, 42),
            WHITE,
            DT_SINGLELINE | DT_VCENTER,
            self.bold,
        );
        unsafe {
            EndPaint(self.window, &paint);
        }
    }
}

impl Drop for Ui {
    fn drop(&mut self) {
        for value in [
            self.regular,
            self.bold,
            self.title_font,
            self.mono,
            self.canvas,
            self.panel,
        ] {
            if !value.is_null() {
                unsafe {
                    DeleteObject(value);
                }
            }
        }
    }
}

fn alias(name: &str) -> String {
    let mut result = String::new();
    for ch in name.chars() {
        if result.len() >= 60 {
            break;
        }
        if ch.is_ascii_alphanumeric() {
            result.push(ch.to_ascii_lowercase());
        } else if !result.is_empty() && !result.ends_with('-') {
            result.push('-');
        }
    }
    result.trim_end_matches('-').into()
}

unsafe extern "system" fn procedure(window: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_NCCREATE {
        let create = unsafe { &*(l as *const CREATESTRUCTW) };
        unsafe {
            SetWindowLongPtrW(window, GWLP_USERDATA, create.lpCreateParams as isize);
        }
        return 1;
    }
    if msg == WM_NCDESTROY {
        unsafe {
            SetWindowLongPtrW(window, GWLP_USERDATA, 0);
        }
        return unsafe { DefWindowProcW(window, msg, w, l) };
    }
    let ptr = unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) } as *const RefCell<Ui>;
    let Some(cell) = (unsafe { ptr.as_ref() }) else {
        return unsafe { DefWindowProcW(window, msg, w, l) };
    };
    let Ok(mut ui) = cell.try_borrow_mut() else {
        return unsafe { DefWindowProcW(window, msg, w, l) };
    };
    match msg {
        WM_CREATE => ui.create(window),
        WM_SIZE => ui.layout(),
        WM_GETMINMAXINFO => {
            let bounds = unsafe { &mut *(l as *mut MINMAXINFO) };
            bounds.ptMinTrackSize.x = 690;
            bounds.ptMinTrackSize.y = 545;
        }
        WM_ERASEBKGND => return 1,
        WM_PAINT => ui.paint(),
        WM_DRAWITEM => {
            ui.draw_item(unsafe { &*(l as *const DRAWITEMSTRUCT) });
            return 1;
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => return text_colors(w as HDC, ui.panel, true),
        WM_CTLCOLORSTATIC => {
            if l as HWND == ui.title {
                unsafe {
                    SetTextColor(w as HDC, WHITE);
                    SetBkMode(w as HDC, TRANSPARENT as i32);
                }
                return ui.canvas as LRESULT;
            }
            return text_colors(
                w as HDC,
                if l as HWND == ui.body {
                    ui.panel
                } else {
                    ui.canvas
                },
                l as HWND == ui.body,
            );
        }
        WM_COMMAND => {
            let id = w & 0xffff;
            let notification = (w >> 16) as u32 & 0xffff;
            if id == LIST && notification == LBN_SELCHANGE as u32 {
                ui.detail = None;
                ui.showing_log = false;
                ui.log_focus = None;
                ui.presentation();
            } else if id == FILTER && notification == EN_CHANGE as u32 && ui.form.is_none() {
                let current = ui.selection().map(|row| row.key.clone());
                ui.render_rows(current.as_deref());
            } else if (NAV..NAV + 6).contains(&id) {
                ui.switch(Page::ALL[id - NAV]);
                focus(ui.filter);
            } else if (ACTION..ACTION + ACTIONS).contains(&id) {
                let action = ui.action_map[id - ACTION];
                ui.act(action);
            } else if id == QUIT {
                ui.quit(true);
            }
        }
        WM_TIMER if w == 1 => {
            if unsafe { IsWindowVisible(window) != 0 && IsIconic(window) == 0 } {
                ui.refresh(false);
            }
        }
        JOB_READY => ui.process_responses(),
        WM_CLOSE => {
            if ui.quit_on_close() || !ui.tray_added {
                ui.quit(false);
            } else {
                unsafe {
                    ShowWindow(window, SW_HIDE);
                }
            }
        }
        REOPEN => {
            reveal(window);
            ui.refresh(true);
        }
        TRAY => {
            let msg = l as u32 & 0xffff;
            if msg == WM_LBUTTONUP || msg == WM_LBUTTONDBLCLK {
                reveal(window);
                ui.refresh(true);
            }
            if msg == WM_RBUTTONUP {
                match tray_menu(window) {
                    TRAY_OPEN => {
                        reveal(window);
                        ui.refresh(true);
                    }
                    TRAY_QUIT => ui.quit(false),
                    _ => {}
                }
            }
        }
        id if id == WM_APP + 8 => {
            drop(ui);
            unsafe {
                DestroyWindow(window);
            }
        }
        WM_DESTROY => {
            tray(window, ui.tray_icon, false);
            unsafe {
                KillTimer(window, 1);
                PostQuitMessage(0);
            }
        }
        id if id == ui.explorer_message => ui.tray_added = tray(window, ui.tray_icon, true),
        _ => return unsafe { DefWindowProcW(window, msg, w, l) },
    }
    0
}

pub fn open(options: Options) -> io::Result<()> {
    fs::create_dir_all(&options.data)?;
    let mut hasher = DefaultHasher::new();
    options
        .data
        .canonicalize()?
        .to_string_lossy()
        .to_ascii_lowercase()
        .hash(&mut hasher);
    let class = wide(&format!("Portrove.Native.{:016x}", hasher.finish()));
    let _lock = match fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .share_mode(0)
        .open(options.data.join("native-window.lock"))
    {
        Ok(lock) => lock,
        Err(error) if error.raw_os_error() == Some(32) => {
            for _ in 0..20 {
                let hwnd = unsafe { FindWindowW(class.as_ptr(), null()) };
                if !hwnd.is_null() {
                    unsafe {
                        PostMessageW(hwnd, REOPEN, 0, 0);
                    }
                    return Ok(());
                }
                thread::sleep(Duration::from_millis(80));
            }
            return Err(io::Error::other("Another Portrove window is starting."));
        }
        Err(error) => return Err(error),
    };
    let ico = icon();
    let instance = instance();
    let wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(procedure),
        hInstance: instance,
        lpszClassName: class.as_ptr(),
        hIcon: ico,
        hIconSm: ico,
        hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
        ..Default::default()
    };
    if unsafe { RegisterClassExW(&wc) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let state = Box::new(RefCell::new(Ui::new(options.data.clone(), ico)));
    let context = (&*state as *const RefCell<Ui>).cast();
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            wide("Portrove").as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            WIDTH,
            HEIGHT,
            null_mut(),
            null_mut(),
            instance,
            context,
        )
    };
    if hwnd.is_null() {
        return Err(io::Error::last_os_error());
    }
    state.borrow_mut().start_worker(options);
    reveal(hwnd);
    let mut message = MSG::default();
    loop {
        let result = unsafe { GetMessageW(&mut message, null_mut(), 0, 0) };
        if result == -1 {
            return Err(io::Error::last_os_error());
        }
        if result == 0 {
            return Ok(());
        }
        if message.message == WM_KEYDOWN && unsafe { GetKeyState(VK_CONTROL as i32) } < 0 {
            if message.wParam == usize::from(b'F') {
                focus(state.borrow().filter);
                continue;
            }
            if message.wParam == usize::from(b'N') {
                state.borrow_mut().begin_form(None);
                continue;
            }
        }
        if unsafe { IsDialogMessageW(hwnd, &message) } == 0 {
            unsafe {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}
