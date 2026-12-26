use super::{
    App, Confirmation, EditorPreview, Page, Reply, ResultValue, Selection, editor, model, platform,
    slint_model,
};
use model::{address, text, values};
use serde_json::{Value, json};
use slint::{ComponentHandle, SharedString};
use std::{path::Path, time::Instant};

impl App {
    pub(super) fn selected_port(&self) -> &Value {
        values(&self.overview()["ports"])
            .find(|port| format!("{}|{}", address(port), port["pid"]) == self.selected)
            .unwrap_or(&Value::Null)
    }

    pub(super) fn set_mode(&mut self, enabled: bool) {
        match self.page {
            Page::Ports => {
                self.workspace.all_ports = enabled;
                self.save_workspace();
            }
            Page::Processes => self.all_processes = enabled,
            _ => return,
        }
        self.selected.clear();
        self.clear_log();
        self.detail = None;
        if self.loaded {
            self.snapshot["items"] = Value::Null;
        }
        self.render();
        self.refresh();
    }

    fn start_project(&mut self, alias: &str) {
        if values(&self.project(alias)["services"]).next().is_some() {
            if self.project != alias {
                self.inspect(alias.to_owned());
            }
            self.tools("services");
        } else {
            self.start(alias)
        }
    }

    pub(super) fn start(&self, alias: &str) {
        if !alias.is_empty() {
            self.notice("Starting project…");
            self.call(
                Reply::Changed,
                "POST",
                "/api/runs",
                Some(json!({ "alias": alias })),
            );
        }
    }

    fn stop(&self, id: &str) {
        if !id.is_empty() {
            self.notice("Stopping run…");
            self.call(
                Reply::Changed,
                "POST",
                "/api/runs/stop",
                Some(json!({ "id": id })),
            );
        }
    }

    pub(super) fn open_folder(&self, path: &Path) {
        if path.is_absolute() && path.is_dir() {
            self.show_target(&path.to_string_lossy());
        } else {
            self.notice("The folder is unavailable.");
        }
    }

    pub(super) fn request_stop(&mut self, id: String) {
        if id.is_empty() {
            return;
        }
        if self.workspace.confirm_stop {
            let run = model::find(&self.overview()["runs"], "id", &id);
            let name = text(&self.project(text(&run["alias"]))["name"]);
            self.confirm(
                Confirmation::StopRun(id),
                &format!("Stop {name} and its child processes? Other projects will keep running."),
            );
        } else {
            self.stop(&id);
        }
    }

    pub(super) fn read_project_details(&self) {
        if !self.project.is_empty() {
            self.call(
                Reply::ProjectDetails(self.project.clone()),
                "GET",
                format!("/api/details/{}", self.project),
                None,
            );
        }
    }

    pub(super) fn read_logs(&mut self) {
        if self.pending_log {
            return;
        }
        let id = self.log_id().to_owned();
        if id.is_empty() {
            return;
        }
        let key = self.detail_key();
        if !self
            .log
            .as_ref()
            .is_some_and(|(target, run, _)| *target == key && *run == id)
        {
            self.log = Some((key.clone(), id.clone(), "Reading run output…".into()));
            self.styled_log = slint::StyledText::from_plain_text("Reading run output…");
        }
        self.pending_log = true;
        self.last_log = Instant::now();
        self.call(
            Reply::Logs(key, id.clone()),
            "GET",
            format!("/api/logs/{id}"),
            None,
        );
    }

    pub(super) fn read_icon(&mut self) {
        let unknown = values(&self.overview()["projects"]).find_map(|project| {
            let path = text(&project["path"]);
            (!path.is_empty() && !self.automatic_icons.contains_key(path)).then(|| path.to_owned())
        });
        if let Some(path) = unknown {
            self.next_icon = true;
            self.call(
                Reply::Icon(path.clone()),
                "POST",
                "/api/project-icon",
                Some(json!({ "path": path })),
            );
        }
    }

    fn pick(&mut self, selection: Selection, initial: &str) {
        let Some(window) = &self.window else { return };
        if self.picker.is_some() || window.get_importing() {
            return;
        }
        match platform::pick(
            window.window(),
            matches!(selection, Selection::Icon),
            initial,
        ) {
            Ok(handle) => self.picker = Some((selection, handle)),
            Err(error) => self.notice(&error.to_string()),
        }
    }

    pub(super) fn finish_picker(
        &mut self,
        selection: Selection,
        result: std::io::Result<Option<String>>,
    ) {
        let Some(window) = &self.window else { return };
        platform::foreground(window.window());
        let path = match result {
            Ok(path) => path,
            Err(error) => {
                self.notice(&error.to_string());
                return;
            }
        };
        match (selection, path) {
            (Selection::Import, Some(path)) => {
                self.notice("");
                self.tools(&format!("import:{path}"));
            }
            (Selection::Folder, Some(path)) => {
                let mut data = window.get_editor_data();
                window.set_editor_preview(EditorPreview::default());
                data.path = path.as_str().into();
                window.set_editor_data(data);
                self.inspect_folder(&path);
            }
            (Selection::Icon, Some(path)) => match editor::custom_icon(&path) {
                Ok(url) => {
                    let mut data = window.get_editor_data();
                    data.icon_mode = "custom".into();
                    data.icon_data = url.into();
                    window.set_editor_data(data);
                    self.update_editor_icon();
                }

                Err(error) => window.set_editor_error(error.into()),
            },
            (Selection::Icon, None) => {
                let mut data = window.get_editor_data();
                if data.icon_data.is_empty() {
                    data.icon_mode = "auto".into();
                    window.set_editor_data(data);
                }
                self.update_editor_icon();
            }
            _ => {}
        }
    }

    pub(super) fn begin_editor(&mut self, alias: &str) {
        let Some(window) = &self.window else {
            return;
        };
        let mut form = editor::project(self.project(alias));
        form.inspect_only = false;
        self.icons.apply(&mut form);
        let path = form.path.to_string();
        self.editor_alias = Some(alias.into());
        self.pending_preview = None;
        window.set_editor_data(form);
        window.set_editor_preview(EditorPreview::default());
        window.set_editor_error("".into());
        window.set_editor_busy(false);
        window.set_editing(!alias.is_empty());
        window.set_editor_open(true);
        self.update_editor_icon();
        if !path.is_empty() {
            self.inspect_folder(&path);
        }
    }

    fn update_editor_icon(&self) {
        let Some(window) = &self.window else {
            return;
        };
        let data = window.get_editor_data();
        let image = match data.icon_mode.as_str() {
            "initials" => slint::Image::default(),
            "custom" => editor::decode_image(&data.icon_data),
            _ => editor::decode_image(
                self.automatic_icons
                    .get(data.path.as_str())
                    .map_or("", String::as_str),
            ),
        };
        window.set_editor_icon(image);
    }

    fn inspect_folder(&mut self, path: &str) {
        let Some(window) = &self.window else {
            return;
        };
        let path = path.trim();
        if !Path::new(path).is_absolute() {
            window.set_editor_error("Choose a folder or enter its full path.".into());
            return;
        }
        self.pending_preview = Some(path.into());
        window.set_editor_busy(true);
        window.set_editor_error("".into());
        self.call(
            Reply::Preview(path.into()),
            "POST",
            "/api/project-preview",
            Some(json!({ "path": path })),
        );
    }

    fn save_editor(&mut self) {
        let Some(window) = &self.window else {
            return;
        };
        let Some(previous) = self.editor_alias.clone() else {
            return;
        };
        if window.get_editor_busy() {
            return;
        }
        let mut data = window.get_editor_data();
        if !previous.is_empty()
            && data.command.trim().is_empty()
            && data.avd.trim().is_empty()
            && data.port.trim().is_empty()
        {
            data.inspect_only = editor::project(self.project(&previous)).inspect_only;
        }
        match editor::payload(&data) {
            Ok(body) => {
                let (method, route) = if previous.is_empty() {
                    ("POST", "/api/projects".into())
                } else {
                    ("PUT", format!("/api/projects/{previous}"))
                };
                window.set_editor_busy(true);
                window.set_editor_error("".into());
                self.call(
                    Reply::ProjectSaved(previous, data),
                    method,
                    route,
                    Some(body),
                );
            }
            Err(error) => window.set_editor_error(error.into()),
        }
    }

    fn close_editor(&mut self) {
        self.editor_alias = None;
        self.pending_preview = None;
        if let Some(window) = &self.window {
            window.set_editor_open(false);
            window.set_editor_busy(false);
        }
    }

    pub(super) fn edit(&mut self, key: &str, value: &str) {
        let Some(window) = self.window.as_ref().map(ComponentHandle::clone_strong) else {
            return;
        };
        if self.editor_alias.is_none() {
            return;
        }
        match key {
            "browse-folder" => self.pick(Selection::Folder, value),
            "browse-icon" => self.pick(Selection::Icon, &window.get_editor_data().path),
            "inspect" => self.inspect_folder(value),
            "name" => {
                let mut data = window.get_editor_data();
                if !data.alias_manual {
                    data.alias = editor::alias(value).into();
                    window.set_editor_data(data);
                }
            }
            "path" => {
                self.pending_preview = None;
                window.set_editor_preview(EditorPreview::default());
                window.set_editor_busy(false);
                window.set_editor_error("".into());
                self.update_editor_icon();
            }
            "icon-mode" => self.update_editor_icon(),
            "avds" => self.call(Reply::Emulators, "GET", "/api/android", None),
            "save" => self.save_editor(),
            "close" => self.close_editor(),
            "remove" => {
                if let Some(alias) = &self.editor_alias
                    && !alias.is_empty()
                {
                    self.confirm(
                        Confirmation::Remove(alias.clone()),
                        "Remove this project from Portrove? Its files will stay on disk.",
                    );
                }
            }
            _ => {}
        }
    }

    pub(super) fn confirm(&mut self, request: Confirmation, message: &str) {
        self.confirm = Some(request);
        if let Some(window) = &self.window {
            window.set_confirm_message(message.into());
        }
    }

    fn dismiss_confirmation(&mut self) -> Option<Confirmation> {
        if let Some(window) = &self.window {
            window.set_confirm_message("".into());
        }
        self.confirm.take()
    }

    pub(super) fn show_target(&self, target: &str) {
        let Some(window) = &self.window else {
            return;
        };
        if let Err(error) = platform::open(window.window(), target) {
            self.notice(&error.to_string());
        }
    }

    pub(super) fn copy(&self, caption: &str, contents: &str) {
        if let Some(window) = &self.window {
            match platform::copy(window.window(), contents) {
                Ok(()) => self.notice(caption),
                Err(error) => self.notice(&error.to_string()),
            }
        }
    }

    pub(super) fn action(&mut self, key: &str) {
        if let Some(action) = key.strip_prefix("tools:") {
            self.tools(action);
            return;
        }
        if let Some(action) = key.strip_prefix("integration:") {
            self.integration_action(action);
            return;
        }
        if let Some((setting, value)) = key.split_once(':')
            && matches!(setting, "startup" | "refresh-rate" | "android-space")
        {
            self.choose_workspace(setting, value);
            self.render();
            return;
        }
        if let Some(target) = key.strip_prefix("quick-select:") {
            if let Some(window) = &self.window {
                window.set_quick_open(false);
            }
            if let Some(index) = target
                .strip_prefix("page:")
                .and_then(|index| index.parse::<usize>().ok())
                && let Some(page) = Page::ALL.get(index)
            {
                self.navigate(*page);
            } else if let Some(alias) = target.strip_prefix("project:") {
                self.navigate(Page::Projects);
                self.inspect(alias.into());
            }
            return;
        }
        if let Some((action, alias)) = key.split_once(':')
            && matches!(action, "open" | "folder" | "setup" | "start" | "stop")
        {
            let project = self.project(alias);
            if project.is_null() {
                return;
            }
            let run = self.project_run(alias);
            match action {
                "open" => {
                    if let Some(url) = run["url"].as_str().filter(|url| url.starts_with("http://"))
                    {
                        self.show_target(url);
                    }
                }
                "folder" => self.open_folder(Path::new(text(&project["path"]))),
                "setup" => self.begin_editor(alias),
                "start"
                    if run.is_null()
                        || values(&self.project(alias)["services"]).next().is_some() =>
                {
                    self.start_project(alias)
                }
                "stop" => self.request_stop(text(&run["id"]).to_owned()),
                _ => {}
            }
            return;
        }
        match key {
            "add" => self.pick(Selection::Import, ""),
            "scan-versions" => self.scan_versions(),
            "manual-add" => self.begin_editor(""),
            "edit" => self.begin_editor(&self.project.clone()),
            "back" => {
                if let Some(parent) = self.project(&self.project)["parent"].as_str() {
                    self.inspect(parent.to_owned());
                } else {
                    self.navigate(Page::Projects)
                }
            }
            "connect" => self.integration_action("client:codex"),
            "refresh" => self.refresh(),
            "project-refresh" => {
                self.read_project_details();
                self.refresh();
            }
            "project-remove" if !self.project.is_empty() => self.confirm(
                Confirmation::Remove(self.project.clone()),
                "Remove this project from Portrove? Its files will stay on disk.",
            ),
            "quick-search" => {
                if let Some(window) = &self.window {
                    let open = !window.get_quick_open();
                    window.set_quick_open(open);
                    if open {
                        window.set_quick_query("".into());
                        self.render_quick("");
                        window.invoke_focus_quick();
                    }
                }
            }
            "escape" => {
                if self.confirm.is_some() {
                    self.dismiss_confirmation();
                } else if self
                    .window
                    .as_ref()
                    .is_some_and(|w| !w.get_tools_title().is_empty())
                {
                    self.tools("close");
                } else if self.editor_alias.is_some() {
                    self.close_editor();
                } else if let Some(window) = &self.window
                    && window.get_quick_open()
                {
                    window.set_quick_open(false);
                } else if let Some(window) = &self.window
                    && !window.get_integration_client().is_empty()
                {
                    window.set_integration_client("".into());
                } else if let Some(window) = &self.window
                    && window.get_settings_open()
                {
                    window.set_settings_open(false);
                } else if self.page == Page::Projects && !self.project.is_empty() {
                    self.navigate(Page::Projects);
                }
            }
            "stop" => self.request_stop(text(&self.selected_run()["id"]).to_owned()),
            "open-project" if self.page == Page::Processes => {
                let alias = text(&self.selected_run()["alias"]).to_owned();
                if !self.project(&alias).is_null() {
                    self.navigate(Page::Projects);
                    self.inspect(alias);
                }
            }
            "start" => self.start_project(&self.project.clone()),
            "retry" => self.start(text(&self.selected_run()["alias"])),
            "keep" => {
                let id = text(&self.selected_run()["id"]);
                if !id.is_empty() {
                    self.call(
                        Reply::Changed,
                        "POST",
                        "/api/runs/keep",
                        Some(json!({"id": id})),
                    );
                }
            }
            "pin" => {
                if !self.workspace.pinned.remove(&self.project) {
                    self.workspace.pinned.insert(self.project.clone());
                }
                self.save_workspace();
            }
            "logs" => self.read_logs(),
            "close-detail" => {
                self.clear_log();
                self.detail = None;
            }
            "disk" => {
                self.notice("Measuring the project folder…");
                self.call(
                    Reply::Detail(self.detail_key()),
                    "GET",
                    format!("/api/disk/{}", self.project),
                    None,
                );
            }
            "copy" => {
                let output = if self.page == Page::Ports {
                    let port = self.selected_port();
                    if port.is_null() {
                        self.notice("This port is no longer listening.");
                        return;
                    }
                    address(port)
                } else {
                    self.open_log().unwrap_or_default().to_owned()
                };
                self.copy(
                    if self.page == Page::Ports {
                        "Local address copied (host and port)."
                    } else {
                        "Copied to clipboard."
                    },
                    &output,
                );
            }
            "copy-url" => self.copy("URL copied.", &self.project_url()),
            "copy-history" => {
                let history = serde_json::to_string_pretty(&self.snapshot["items"]["runs"])
                    .unwrap_or_default();
                self.copy("Run history copied.", &history);
            }
            "open-url" => {
                let url = if self.page == Page::Ports && !self.selected_port().is_null() {
                    format!("http://{}", address(self.selected_port()))
                } else {
                    text(&self.selected_run()["url"]).into()
                };
                if url.starts_with("http://") {
                    self.show_target(&url);
                }
            }
            "folder" => self.open_folder(Path::new(text(&self.project(&self.project)["path"]))),
            "data-folder" => self.open_folder(&self.data),
            "toggle-tray" | "toggle-release" => {
                let mut preferences = self.preferences;
                if key == "toggle-tray" {
                    preferences.quit_on_close = !preferences.quit_on_close;
                } else {
                    preferences.release_window_on_close = !preferences.release_window_on_close;
                }
                match preferences.save(&self.data) {
                    Ok(()) => self.preferences = preferences,
                    Err(error) => self.notice(&error.to_string()),
                }
            }
            "light-theme" | "dark-theme" | "system-theme" | "alerts" | "alert-sound"
            | "restore" | "compact-rows" | "default-ports" | "default-processes"
            | "confirm-stop" => self.change_workspace(key),
            "quit" => self.confirm(
                Confirmation::Quit,
                "Quit Portrove and stop its managed runs?",
            ),
            "stop-all" => self.confirm(Confirmation::StopAll, "Stop all runs started by Portrove?"),
            "cancel" => {
                self.dismiss_confirmation();
            }
            "confirm" => match self.dismiss_confirmation() {
                Some(Confirmation::Tool(key)) => self.tools(&key),
                Some(Confirmation::RemoveCodex) => {
                    self.setup_codex(super::checks::CodexAction::Remove)
                }
                Some(Confirmation::Quit) => self.start_quit(),
                Some(Confirmation::StopRun(id)) => self.stop(&id),
                Some(Confirmation::Remove(alias)) => {
                    if let Some(window) = &self.window {
                        window.set_editor_busy(true);
                    }
                    self.call(
                        Reply::ProjectRemoved(alias.clone()),
                        "DELETE",
                        format!("/api/projects/{alias}"),
                        None,
                    );
                }
                Some(Confirmation::StopAll) => {
                    for run in values(&self.overview()["runs"]) {
                        self.stop(text(&run["id"]));
                    }
                }
                None => {}
            },
            "dismiss" => self.notice(""),
            _ => {}
        }
        self.render();
    }

    fn integration_action(&mut self, action: &str) {
        let Some(window) = &self.window else {
            return;
        };
        match action {
            "setup-codex" => self.setup_codex(super::checks::CodexAction::Register),
            "check-codex" => self.setup_codex(super::checks::CodexAction::Check),
            "remove-codex" => self.confirm(Confirmation::RemoveCodex, "Remove Portrove from Codex? Existing sessions may remain connected until you restart Codex."),
            "close" => window.set_integration_client("".into()),
            "copy" => self.copy("Prompt copied.", &window.get_integration_prompt()),
            "copy-config" => self.copy("Configuration copied.", &window.get_integration_config()),
            _ => {
                if let Some(client) = action.strip_prefix("client:")
                    && matches!(client, "codex" | "antigravity" | "claude" | "other")
                {
                    window.set_integration_client(client.into());
                    window.set_integration_prompt(model::integration(client, &self.data).into());
                    window.set_integration_config(
                        model::integration_config(client, &self.data).into(),
                    );
                }
            }
        }
    }

    fn choose_workspace(&mut self, key: &str, value: &str) {
        let Ok(value) = value.parse::<u64>() else {
            return;
        };
        match key {
            "startup" if value < 5 => self.workspace.startup_page = value as usize,
            "refresh-rate" if [1000, 2500, 5000, 10000].contains(&value) => {
                self.workspace.refresh_ms = value
            }
            "android-space" if [256, 512, 1024, 2048, 4096].contains(&value) => {
                self.workspace.android_min_mib = value
            }
            _ => return,
        }
        self.save_workspace();
    }

    fn change_workspace(&mut self, key: &str) {
        let workspace = &mut self.workspace;
        match key {
            "restore" => workspace.restore_page = !workspace.restore_page,
            "system-theme" => {
                workspace.system_theme = true;
                if let Some(window) = &self.window {
                    window.set_light_theme(super::system_light(window));
                }
            }
            "light-theme" | "dark-theme" => {
                workspace.system_theme = false;
                workspace.light_theme = key == "light-theme";
            }
            "alerts" => workspace.alerts = !workspace.alerts,
            "alert-sound" => workspace.alert_sound = !workspace.alert_sound,
            "compact-rows" => workspace.compact_rows = !workspace.compact_rows,
            "default-ports" => workspace.all_ports = !workspace.all_ports,
            "default-processes" => {
                workspace.windows_processes = !workspace.windows_processes;
                self.all_processes = workspace.windows_processes;
            }
            "confirm-stop" => workspace.confirm_stop = !workspace.confirm_stop,
            _ => return,
        }
        self.save_workspace();
    }

    pub(super) fn respond(&mut self, reply: Reply, result: ResultValue) {
        match reply {
            Reply::Alerts(since) => {
                if self.hidden
                    && self.workspace.alerts
                    && since == self.alerts_since
                    && let Ok(report) = result
                    && let Some(tray) = &self.tray
                {
                    self.alerts_since = report["checked"].as_u64().unwrap_or(since);
                    let runs = &report["due"];
                    let due: std::collections::BTreeSet<_> = values(runs)
                        .filter_map(|run| run["id"].as_str())
                        .map(str::to_owned)
                        .collect();
                    if let Some(name) = report["failures"][0].as_str() {
                        tray.warn_failed(
                            name,
                            values(&report["failures"]).count(),
                            self.workspace.alert_sound,
                        );
                        // Leave new reminders eligible for the next poll.
                        self.warned.retain(|id| due.contains(id));
                        return;
                    }
                    if !due.is_subset(&self.warned)
                        && let Some(first) = values(runs).min_by_key(|run| run["seconds"].as_u64())
                    {
                        tray.warn_expiring(
                            first["name"].as_str().unwrap_or("Your app"),
                            due.len(),
                            first["seconds"].as_u64().unwrap_or(0),
                            self.workspace.alert_sound,
                        );
                    }
                    self.warned = due;
                }
                return;
            }
            Reply::External => {
                self.external_pending = false;
                if let Some(window) = &self.window {
                    let rows = result
                        .as_ref()
                        .map(|report| super::view::external_rows(report, &self.ignored_ports))
                        .unwrap_or_default();
                    window.set_external_rows(slint_model(rows));
                    window.set_external_status(if result.is_err() {
                        "Couldn’t check local ports".into()
                    } else {
                        "No other development ports detected".into()
                    });
                }
                return;
            }
            Reply::CodexSetup => {
                if let Some(w) = &self.window {
                    w.set_setup_busy(false);
                    w.set_codex_registered(
                        result.as_ref().is_ok_and(|info| info["registered"] == true),
                    );
                    w.set_setup_note(match result {
                        Ok(info) => text(&info["note"]).into(),
                        Err(error) => error.into(),
                    });
                }
            }
            Reply::VersionScan(alias) => {
                if let Some(w) = &self.window {
                    w.set_scan_busy(false);
                }
                if let Some((id, details)) = self.project_details.as_mut()
                    && *id == alias
                    && let Ok(versions) = result
                {
                    details["latest"] = versions;
                }
            }
            Reply::Tools(id, key) => self.tool_result(id, &key, result),
            Reply::Refresh(key) => {
                if self.pending_refresh != Some(key) {
                    return;
                }
                self.pending_refresh = None;
                if key.0 != self.page || key.1 != self.mode() {
                    return;
                }
                self.loaded = true;
                if result.is_err()
                    && let Some(window) = &self.window
                {
                    window.set_starting(false);
                }
                match result {
                    Ok(value) => {
                        self.snapshot = value;
                        if self.page == Page::Android {
                            self.android.error.clear();
                        }
                        if self.page == Page::Settings && self.selected.is_empty() {
                            self.selected = "window".into();
                        }
                        if !self.project.is_empty() && self.project(&self.project).is_null() {
                            self.project.clear();
                            self.selected.clear();
                            self.detail = None;
                            self.clear_log();
                        }
                    }
                    Err(error)
                        if self.page == Page::Android && self.snapshot["items"].is_null() =>
                    {
                        self.android.error = error;
                    }
                    Err(error) => self.notice(&error),
                }
            }
            Reply::AndroidRecommendation => {
                self.android.recommending = false;
                self.android.recommendation = Some(result);
            }
            Reply::AndroidDevice(request) => {
                if let Some((current, _, response)) = &mut self.android.device
                    && request == *current
                {
                    *response = Some(result);
                }
            }
            Reply::Detail(key) => {
                if key.project != self.project || self.project.is_empty() {
                    return;
                }
                match result {
                    Ok(value) => {
                        if let Some(bytes) = value["bytes"].as_u64() {
                            let path = text(&self.project(&self.project)["path"]).to_owned();
                            let history = self.workspace.disk_history.entry(path).or_default();
                            let now = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .unwrap_or_default()
                                .as_secs();
                            history.push((now, bytes));
                            history.drain(..history.len().saturating_sub(30));
                            self.save_workspace();
                        }
                        self.detail = Some((key, value));
                        self.notice("");
                    }
                    Err(error) => self.notice(&error),
                }
            }
            Reply::ProjectDetails(alias) => {
                if self.page != Page::Projects || self.project != alias {
                    return;
                }
                match result {
                    Ok(value) => self.project_details = Some((alias, value)),
                    Err(error) => self.notice(&error),
                }
            }
            Reply::Logs(key, id) => {
                self.pending_log = false;
                if self.window.is_none() || key != self.detail_key() {
                    return;
                }
                let output = match result {
                    Ok(value) => {
                        let log = model::clean_log(text(&value["text"]));
                        if log.is_empty() {
                            "Waiting for output…".into()
                        } else {
                            log
                        }
                    }
                    Err(error) => error,
                };
                let light = self.window.as_ref().is_some_and(|w| w.get_light_theme());
                if light != self.log_light
                    || self
                        .log
                        .as_ref()
                        .is_none_or(|(_, _, previous)| *previous != output)
                {
                    self.styled_log = super::terminal::styled(&output, light);
                    self.log_light = light;
                    self.log = Some((key, id, output));
                }
            }
            Reply::Imported { start } => {
                if let Some(window) = &self.window {
                    window.set_importing(false);
                }
                match result {
                    Ok(value) => {
                        let project = &value["project"];
                        let alias = text(&project["alias"]);
                        self.project_query.clear();
                        if let Some(window) = &self.window {
                            window.set_projects_query("".into());
                            window.set_project_scope(0);
                        }
                        self.navigate(Page::Projects);
                        if self.project(alias).is_null()
                            && let Some(projects) =
                                self.snapshot["overview"]["projects"].as_array_mut()
                        {
                            projects.push(project.clone());
                        }
                        self.project = alias.into();
                        self.selected = "overview".into();
                        self.read_project_details();
                        self.refresh();
                        if value["added"] != true {
                            self.notice("This folder is already in your projects.");
                        } else if start {
                            if values(&project["services"]).next().is_some() {
                                self.tools("launch");
                            } else {
                                self.start(alias);
                            }
                        }
                    }
                    Err(error) => self.notice(&error),
                }
            }
            Reply::Preview(path) => {
                if self.pending_preview.as_deref() != Some(&path) {
                    return;
                }
                self.pending_preview = None;
                if let Some(window) = &self.window {
                    window.set_editor_busy(false);
                    match result {
                        Ok(value) => {
                            let preview = editor::preview(&value);
                            let mut data = window.get_editor_data();
                            if data.name.trim().is_empty() {
                                data.name = preview.name.clone();
                                if !data.alias_manual {
                                    data.alias = editor::alias(&data.name).into();
                                }
                            }
                            window.set_editor_data(data);
                            window.set_editor_preview(preview);
                            if !self.automatic_icons.contains_key(&path) {
                                self.call(
                                    Reply::Icon(path.clone()),
                                    "POST",
                                    "/api/project-icon",
                                    Some(json!({ "path": path })),
                                );
                            }
                        }
                        Err(error) => window.set_editor_error(error.into()),
                    }
                }
            }
            Reply::Emulators => {
                if let Some(window) = &self.window {
                    match result {
                        Ok(value) => {
                            let names = values(&value["avds"])
                                .filter_map(|avd| avd["name"].as_str())
                                .map(SharedString::from)
                                .collect();
                            window.set_editor_avds(slint_model(names));
                        }
                        Err(error) => window.set_editor_error(error.into()),
                    }
                }
            }
            Reply::Icon(path) => {
                self.next_icon = false;
                for project in values(&self.overview()["projects"]) {
                    if text(&project["path"]) == path {
                        self.project_images
                            .borrow_mut()
                            .remove(text(&project["alias"]));
                    }
                }
                let url = result
                    .map(|result| text(&result["data_url"]).to_owned())
                    .unwrap_or_default();
                self.automatic_icons.insert(path, url);
                self.update_editor_icon();
            }
            Reply::ProjectSaved(previous, data) => match result {
                Ok(project) => {
                    let alias = text(&project["alias"]);
                    self.project_images.get_mut().remove(&previous);
                    self.project_images.get_mut().remove(alias);
                    if let Err(error) = self.icons.save(&self.data, &previous, alias, &data) {
                        self.notice(&format!("Project saved. Could not save its icon. {error}"));
                    } else {
                        self.notice("Project saved.");
                    }
                    if self.workspace.pinned.remove(&previous) {
                        self.workspace.pinned.insert(alias.into());
                        self.save_workspace();
                    }
                    if self.project == previous && !previous.is_empty() {
                        self.project = alias.into();
                    }
                    self.close_editor();
                    self.refresh();
                }
                Err(error) => self.editor_error(error),
            },
            Reply::ProjectRemoved(alias) => match result {
                Ok(_) => {
                    self.project_images.get_mut().remove(&alias);
                    let result = self.icons.remove(&self.data, &alias);
                    if self.workspace.pinned.remove(&alias) {
                        self.save_workspace();
                    }
                    self.close_editor();
                    self.navigate(Page::Projects);
                    match result {
                        Ok(()) => self.notice("Project removed."),
                        Err(error) => self.notice(&format!(
                            "Project removed. Could not remove its saved icon. {error}"
                        )),
                    }
                }
                Err(error) => self.editor_error(error),
            },
            Reply::Changed => {
                match result {
                    Ok(_) => self.notice(""),
                    Err(error) => self.notice(&error),
                }
                self.refresh();
            }
            Reply::Quit => {
                if let Err(error) = result {
                    self.stopping = false;
                    self.notice(&error);
                } else {
                    let _ = slint::quit_event_loop();
                }
            }
        }
        self.render();
    }

    fn editor_error(&self, error: String) {
        if let Some(window) = &self.window {
            window.set_editor_busy(false);
            window.set_editor_error(error.into());
        }
    }
}
