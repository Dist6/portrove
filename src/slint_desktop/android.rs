use super::{
    AndroidAvdRow, AndroidDeviceDetails, AndroidDeviceRow, AndroidPackageRow,
    AndroidRecommendation, App, Reply, ResultValue, slint_model, tables::byte_size,
    view::path_preview,
};
use crate::dashboard_model::{display, text, values};
use serde_json::{Value, json};
use std::path::Path;

#[derive(Default)]
pub(super) struct State {
    pub(super) error: String,
    pub(super) recommending: bool,
    pub(super) recommendation: Option<ResultValue>,
    pub(super) device: Option<(u64, String, Option<ResultValue>)>,
    request: u64,
}

impl App {
    pub(super) fn android_action(&mut self, action: &str, value: &str) {
        match action {
            "manage" => self.tools("devices"),
            "refresh" => {
                self.android.error.clear();
                self.refresh();
            }
            "recommend" if !self.android.recommending => {
                self.android.recommending = true;
                self.android.recommendation = None;
                self.call(
                    Reply::AndroidRecommendation,
                    "POST",
                    "/api/android/recommend",
                    Some(json!({"min_free_mib": self.workspace.android_min_mib.clamp(256, 4096)})),
                );
            }
            "inspect" if !value.is_empty() => {
                self.android.request += 1;
                let request = self.android.request;
                self.android.device = Some((request, value.into(), None));
                self.call(
                    Reply::AndroidDevice(request),
                    "POST",
                    "/api/android/device",
                    Some(json!({"serial": value})),
                );
            }
            "close-details" => self.android.device = None,
            "open-folder" | "open-config" => {
                let path = Path::new(value);
                let config = path.join("config.ini");
                if action == "open-config" && config.is_absolute() && config.is_file() {
                    self.show_target(&config.to_string_lossy());
                } else if action == "open-folder" && path.is_absolute() && path.is_dir() {
                    self.show_target(&path.to_string_lossy());
                } else if action == "open-config" {
                    self.notice("AVD configuration is unavailable.");
                } else {
                    self.notice("The folder is unavailable.");
                }
            }
            _ => return,
        }
        self.render_android();
    }

    pub(super) fn render_android(&self) {
        let Some(window) = &self.window else { return };
        let items = &self.snapshot["items"];
        window.set_android_ready(items["devices"].is_array() && items["avds"].is_array());
        window.set_android_error(self.android.error.as_str().into());
        window.set_android_notice(text(&items["notice"]).into());
        window.set_android_devices(slint_model(
            values(&items["devices"])
                .map(|device| {
                    let emulator = device["emulator"] == true;
                    let online = device["status"] == "device";
                    let model = match text(&device["model"]) {
                        "" if emulator => "Android emulator",
                        "" => "Android device",
                        name => name,
                    };
                    AndroidDeviceRow {
                        model: model.into(),
                        serial: display(&device["serial"]).into(),
                        kind: if emulator { "Emulator" } else { "Physical" }.into(),
                        status: if online {
                            "Online".into()
                        } else {
                            display(&device["status"]).into()
                        },
                        project: value_or_dash(text(&device["project"])).into(),
                        inspectable: online,
                    }
                })
                .collect(),
        ));
        window.set_android_avds(slint_model(
            values(&items["avds"])
                .map(|avd| {
                    let path = text(&avd["path"]);
                    let projects = values(&avd["projects"])
                        .map(|project| text(&project["name"]))
                        .collect::<Vec<_>>()
                        .join(", ");
                    AndroidAvdRow {
                        name: display(&avd["name"]).into(),
                        ram: byte_size(
                            avd["ram_mib"]
                                .as_u64()
                                .filter(|value| *value > 0)
                                .and_then(|value| value.checked_mul(1024 * 1024)),
                        )
                        .into(),
                        disk: avd["disk_bytes"]
                            .as_u64()
                            .map(|size| byte_size(Some(size)))
                            .unwrap_or_else(|| value_or_dash(text(&avd["disk"])).into())
                            .into(),
                        projects: value_or_dash(&projects).into(),
                        location: path_preview(path).into(),
                        path: path.into(),
                        config_available: avd["config_available"] == true,
                    }
                })
                .collect(),
        ));
        window.set_android_recommendation(self.android.recommendation_view());
        window.set_android_details(self.android.detail_view(&items["application_ids"]));
    }
}

impl State {
    fn recommendation_view(&self) -> AndroidRecommendation {
        let mut view = AndroidRecommendation {
            visible: self.recommending || self.recommendation.is_some(),
            pending: self.recommending,
            ..AndroidRecommendation::default()
        };
        match &self.recommendation {
            Some(Ok(report)) => {
                let device = &report["recommended"];
                view.serial = text(&device["serial"]).into();
                view.free_space = storage(device);
                view.installed_apps = device["packages"].as_array().map_or_else(
                    || "Unavailable".into(),
                    |apps| apps.len().to_string().into(),
                );
                view.empty_text = format!(
                    "No authorized running emulator has {} MiB of measured free space.",
                    report["minimum_free_mib"].as_u64().unwrap_or(512),
                )
                .into();
            }
            Some(Err(error)) => view.error = error.as_str().into(),
            None => {}
        }
        view
    }

    fn detail_view(&self, applications: &Value) -> AndroidDeviceDetails {
        let Some((_, serial, result)) = &self.device else {
            return AndroidDeviceDetails::default();
        };
        let mut view = AndroidDeviceDetails {
            visible: true,
            pending: result.is_none(),
            serial: serial.as_str().into(),
            ..AndroidDeviceDetails::default()
        };
        match result {
            Some(Ok(device)) => {
                view.free_space = storage(device);
                view.packages_available = device["packages"].is_array();
                view.packages = slint_model(
                    values(&device["packages"])
                        .filter_map(Value::as_str)
                        .map(|name| {
                            let projects = values(applications)
                                .filter(|project| project["package"] == name)
                                .map(|project| text(&project["name"]))
                                .collect::<Vec<_>>()
                                .join(", ");
                            AndroidPackageRow {
                                name: name.into(),
                                project: value_or_dash(&projects).into(),
                            }
                        })
                        .collect(),
                );
            }
            Some(Err(error)) => view.error = error.as_str().into(),
            None => {}
        }
        view
    }
}

fn value_or_dash(value: &str) -> &str {
    if value.is_empty() { "—" } else { value }
}

fn storage(device: &Value) -> slint::SharedString {
    device["free_bytes"]
        .as_u64()
        .map_or_else(|| "Unavailable".into(), |size| byte_size(Some(size)).into())
}
