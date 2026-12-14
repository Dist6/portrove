use std::{
    io,
    mem::size_of,
    path::Path,
    ptr::{copy_nonoverlapping, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::DwmSetWindowAttribute, Gdi::*},
    System::{
        DataExchange::*, LibraryLoader::GetModuleHandleW, Memory::*, SystemServices::SS_NOPREFIX,
    },
    UI::{Shell::*, WindowsAndMessaging::*},
};

use super::model::{MUTED, rgb};

pub const CANVAS: u32 = rgb(19, 19, 21);
pub const SIDEBAR: u32 = rgb(24, 24, 27);
pub const PANEL: u32 = rgb(29, 29, 33);
pub const ACTIVE: u32 = rgb(54, 45, 36);
pub const LINE: u32 = rgb(56, 57, 62);
pub const WHITE: u32 = rgb(242, 243, 245);
pub const ACCENT: u32 = rgb(251, 154, 67);
pub const TRAY: u32 = WM_APP + 6;
pub const TRAY_OPEN: u32 = 901;
pub const TRAY_QUIT: u32 = 902;
pub const REOPEN: u32 = WM_APP + 7;

pub fn wide(value: &str) -> Vec<u16> {
    value.replace('\0', "").encode_utf16().chain([0]).collect()
}

pub fn instance() -> HINSTANCE {
    unsafe { GetModuleHandleW(std::ptr::null()) }
}

pub fn control(parent: HWND, name: &str, style: u32, id: usize) -> HWND {
    unsafe {
        CreateWindowExW(
            0,
            wide(name).as_ptr(),
            std::ptr::null(),
            WS_CHILD | style,
            0,
            0,
            0,
            0,
            parent,
            id as HMENU,
            instance(),
            std::ptr::null(),
        )
    }
}

pub fn label(parent: HWND, id: usize) -> HWND {
    control(parent, "STATIC", SS_NOPREFIX as u32, id)
}
pub fn button(parent: HWND, id: usize) -> HWND {
    control(parent, "BUTTON", BS_OWNERDRAW as u32 | WS_TABSTOP, id)
}
pub fn edit(parent: HWND, id: usize, style: u32) -> HWND {
    control(parent, "EDIT", WS_TABSTOP | WS_BORDER | style, id)
}
pub fn font(pixels: i32, bold: bool, family: &str) -> HFONT {
    unsafe {
        CreateFontW(
            -pixels,
            0,
            0,
            0,
            if bold { 650 } else { 400 },
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            0,
            0,
            CLEARTYPE_QUALITY as u32,
            0,
            wide(family).as_ptr(),
        )
    }
}
pub fn use_font(hwnd: HWND, font: HFONT) {
    unsafe {
        SendMessageW(hwnd, WM_SETFONT, font as usize, 1);
    }
}
pub fn set(hwnd: HWND, text: &str) {
    unsafe {
        SetWindowTextW(hwnd, wide(text).as_ptr());
    }
}
pub fn get(hwnd: HWND) -> String {
    unsafe {
        let length = GetWindowTextLengthW(hwnd);
        let mut buffer = vec![0; length as usize + 1];
        let written = GetWindowTextW(hwnd, buffer.as_mut_ptr(), length + 1);
        String::from_utf16_lossy(&buffer[..written.max(0) as usize])
    }
}
pub fn show(hwnd: HWND, visible: bool) {
    unsafe {
        ShowWindow(hwnd, if visible { SW_SHOWNA } else { SW_HIDE });
    }
}
pub fn place(hwnd: HWND, x: i32, y: i32, w: i32, h: i32) {
    unsafe {
        MoveWindow(hwnd, x, y, w.max(0), h.max(0), 1);
    }
}
pub fn focus(hwnd: HWND) {
    unsafe {
        windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus(hwnd);
    }
}
pub fn repaint(hwnd: HWND) {
    unsafe {
        InvalidateRect(hwnd, std::ptr::null(), 0);
    }
}
pub fn selected(list: HWND) -> Option<usize> {
    usize::try_from(unsafe { SendMessageW(list, LB_GETCURSEL, 0, 0) }).ok()
}

pub fn draw(dc: HDC, text: &str, mut bounds: RECT, color: u32, style: u32, font: HFONT) {
    let string = wide(text);
    unsafe {
        let old = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, color);
        DrawTextW(dc, string.as_ptr(), -1, &mut bounds, style | DT_NOPREFIX);
        SelectObject(dc, old);
    }
}
pub fn fill(dc: HDC, bounds: &RECT, color: u32) {
    unsafe {
        let brush = CreateSolidBrush(color);
        FillRect(dc, bounds, brush);
        DeleteObject(brush);
    }
}
pub fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
    RECT {
        left,
        top,
        right,
        bottom,
    }
}

pub fn theme(window: HWND) {
    let dark = 1u32;
    unsafe {
        DwmSetWindowAttribute(
            window,
            20,
            (&dark as *const u32).cast(),
            size_of::<u32>() as u32,
        );
    }
}

pub fn icon() -> HICON {
    let source = include_bytes!("../../icons/portrove.ico");
    let count = u16::from_le_bytes([source[4], source[5]]) as usize;
    for entry in source[6..].chunks_exact(16).take(count) {
        if entry[0] != 32 {
            continue;
        }
        let size = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
        let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
        if let Some(data) = source.get(offset..offset.saturating_add(size)) {
            let result = unsafe {
                CreateIconFromResourceEx(
                    data.as_ptr(),
                    data.len() as u32,
                    1,
                    0x00030000,
                    32,
                    32,
                    LR_DEFAULTCOLOR,
                )
            };
            if !result.is_null() {
                return result;
            }
        }
    }
    unsafe { LoadIconW(null_mut(), IDI_APPLICATION) }
}

pub fn tray(window: HWND, icon: HICON, add: bool) -> bool {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: TRAY,
        hIcon: icon,
        ..Default::default()
    };
    let tooltip = wide("Portrove");
    data.szTip[..tooltip.len()].copy_from_slice(&tooltip);
    unsafe { Shell_NotifyIconW(if add { NIM_ADD } else { NIM_DELETE }, &data) != 0 }
}

pub fn reveal(window: HWND) {
    unsafe {
        if IsIconic(window) != 0 {
            ShowWindow(window, SW_RESTORE);
        } else {
            ShowWindow(window, SW_SHOW);
        }
        SetForegroundWindow(window);
    }
}

pub fn tray_menu(window: HWND) -> u32 {
    unsafe {
        let menu = CreatePopupMenu();
        AppendMenuW(
            menu,
            MF_STRING,
            TRAY_OPEN as usize,
            wide("Open Portrove").as_ptr(),
        );
        AppendMenuW(
            menu,
            MF_STRING,
            TRAY_QUIT as usize,
            wide("Quit Portrove").as_ptr(),
        );
        let mut point = POINT::default();
        GetCursorPos(&mut point);
        SetForegroundWindow(window);
        let command = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            window,
            std::ptr::null(),
        );
        DestroyMenu(menu);
        PostMessageW(window, WM_NULL, 0, 0);
        command as u32
    }
}

pub fn clipboard(window: HWND, text: &str) -> io::Result<()> {
    if unsafe { OpenClipboard(window) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let result = (|| {
        let text = wide(text);
        let size = text.len() * size_of::<u16>();
        unsafe {
            let buffer = GlobalAlloc(GMEM_MOVEABLE, size);
            if buffer.is_null() {
                return Err(io::Error::last_os_error());
            }
            let ptr = GlobalLock(buffer);
            if ptr.is_null() {
                GlobalFree(buffer);
                return Err(io::Error::last_os_error());
            }
            copy_nonoverlapping(text.as_ptr(), ptr.cast(), text.len());
            GlobalUnlock(buffer);
            if EmptyClipboard() == 0 || SetClipboardData(13, buffer).is_null() {
                let error = io::Error::last_os_error();
                GlobalFree(buffer);
                return Err(error);
            }
        }
        Ok(())
    })();
    unsafe {
        CloseClipboard();
    }
    result
}

pub fn shell_open(window: HWND, target: &str, folder: bool) -> io::Result<()> {
    let verb = wide("open");
    let target = wide(target);
    let status = unsafe {
        ShellExecuteW(
            window,
            verb.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    } as isize;
    if status <= 32 {
        let label = if folder { "folder" } else { "address or file" };
        return Err(io::Error::other(format!(
            "Windows could not open the {label}."
        )));
    }
    Ok(())
}

pub fn local_folder(path: &str) -> bool {
    let candidate = Path::new(path);
    candidate.is_absolute() && candidate.is_dir()
}

pub fn text_colors(dc: HDC, backgrounds: HBRUSH, edit: bool) -> LRESULT {
    unsafe {
        SetTextColor(dc, if edit { WHITE } else { MUTED });
        if edit {
            SetBkColor(dc, PANEL);
        } else {
            SetBkMode(dc, TRANSPARENT as i32);
        }
    }
    backgrounds as LRESULT
}
