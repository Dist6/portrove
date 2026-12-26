use super::{Art, NavItem, Portrove, model, slint_model};
use slint::{Color, ComponentHandle, Image};

const SOLAR: &str = include_str!("../../ui/solar.svg");
const ANDROID: &[u8] = include_bytes!("../../ui/brands/android.svg");
const SETTINGS: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M4 7h16M4 17h16M9 4v6m6 4v6" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/></svg>"#;
const CHEVRON: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="m6 9 6 6 6-6" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
const CLOSE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="m6 6 12 12M18 6 6 18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/></svg>"#;
const IMAGE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="16" rx="3" fill="none" stroke="currentColor" stroke-width="1.6"/><circle cx="8.5" cy="9" r="1.5" fill="currentColor"/><path d="m4 17 4-4 3 2 4-4 6 6" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"/></svg>"#;

pub fn color(value: u32) -> Color {
    Color::from_argb_encoded(0xff000000 | value)
}

pub fn status_color(colorref: u32) -> Color {
    Color::from_rgb_u8(
        colorref as u8,
        (colorref >> 8) as u8,
        (colorref >> 16) as u8,
    )
}

fn svg(bytes: &[u8]) -> Image {
    Image::load_from_svg_data(bytes).expect("decode bundled icon")
}

fn solar(name: &str) -> Image {
    let (_, tail) = SOLAR
        .split_once(&format!("<symbol id=\"{name}\" "))
        .expect("Solar icon in bundled sprite");
    let (body, _) = tail.split_once("</symbol>").expect("valid Solar sprite");
    svg(format!("<svg xmlns=\"http://www.w3.org/2000/svg\" {body}</svg>").as_bytes())
}

pub fn install(window: &Portrove) {
    let art = window.global::<Art>();
    art.set_search(solar("magnifer"));
    art.set_add(solar("add-circle"));
    art.set_chevron(svg(CHEVRON));
    art.set_bookmark(solar("bookmark"));
    art.set_play(solar("play"));
    art.set_stop(svg(br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect x="4" y="4" width="16" height="16" rx="3"/></svg>"#));
    art.set_settings(svg(SETTINGS));
    art.set_power(solar("power"));
    art.set_folder(solar("folder"));
    art.set_close(svg(CLOSE));
    art.set_image(svg(IMAGE));
    art.set_trash(solar("trash-bin-trash"));
    art.set_copy(solar("copy"));
    art.set_edit(solar("pen-2"));
    art.set_refresh(solar("restart"));
    art.set_more(solar("menu-dots"));
    art.set_plug(solar("plug-circle"));
    art.set_open(solar("arrow-right-up"));
    art.set_overview(solar("widget-2"));
    art.set_repository(solar("folder-with-files"));
    art.set_stack(solar("box"));
    art.set_logs(solar("document-text"));
    art.set_link(solar("link"));
    art.set_clock(solar("clock-circle"));
    art.set_cpu(solar("cpu"));
    art.set_ram(solar("monitor"));
    art.set_port(solar("server-2"));
    art.set_disk(solar("database"));
    art.set_terminal(solar("programming"));
    art.set_back(svg(br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="m15 5-7 7 7 7" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>"#));
    art.set_right(solar("alt-arrow-right"));
    art.set_android(svg(ANDROID));
    let icons = [
        solar("folder-bold"),
        solar("server-2-bold"),
        solar("cpu-bold"),
        svg(ANDROID),
        solar("clock-circle-bold"),
        art.get_settings(),
    ];
    let rows = model::Page::ALL
        .into_iter()
        .zip(icons)
        .enumerate()
        .map(|(index, (page, glyph))| NavItem {
            label: page.name().into(),
            glyph,
            tint: color(match index {
                0 => 0xfcfcfc,
                3 => 0x34a853,
                _ => 0xaaaaaa,
            }),
        })
        .collect();
    window.set_navigation(slint_model(rows));
}

pub fn command_icon(window: &Portrove, key: &str) -> Image {
    let art = window.global::<Art>();
    match key {
        "tools:discover" => art.get_search(),
        key if key.starts_with("quick-select:project:") => art.get_open(),
        "copy" | "copy-history" | "copy-url" => art.get_copy(),
        "logs" => art.get_logs(),
        "retry" | "start" => art.get_play(),
        "stop" | "stop-all" => art.get_stop(),
        "keep" | "pin" => art.get_bookmark(),
        "open-url" => art.get_open(),
        "folder" | "data-folder" => art.get_folder(),
        "config" => art.get_terminal(),
        "stack-heading" => art.get_terminal(),
        "repository-heading" => art.get_repository(),
        "refresh" => art.get_refresh(),
        "inspect-device" | "recommend" | "inspect-recommendation" => art.get_android(),
        _ => Image::default(),
    }
}
