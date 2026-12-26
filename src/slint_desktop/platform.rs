use super::{Page, PortroveTray};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use serde::{Deserialize, Serialize};
use std::{
    collections::hash_map::DefaultHasher,
    fs::{self, File, OpenOptions},
    hash::{Hash, Hasher},
    io,
    os::windows::fs::OpenOptionsExt,
    path::Path,
    ptr::{copy_nonoverlapping, null, null_mut},
    rc::Rc,
    thread,
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{ERROR_SHARING_VIOLATION, GlobalFree, HWND, LPARAM, LRESULT, WPARAM},
    System::{
        DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData},
        LibraryLoader::GetModuleHandleW,
        Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
    },
    UI::{Shell::ShellExecuteW, WindowsAndMessaging::*},
};

const REOPEN: u32 = WM_APP + 7;
const UNICODE_TEXT: u32 = 13;

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq, Debug)]
#[serde(default)]
pub struct Preferences {
    pub quit_on_close: bool,
    pub release_window_on_close: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            quit_on_close: false,
            release_window_on_close: true,
        }
    }
}

impl Preferences {
    pub fn load(data: &Path) -> Self {
        fs::read(data.join("window-settings.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(self, data: &Path) -> io::Result<()> {
        let temporary = data.join(format!("window-settings-{}.tmp", std::process::id()));
        fs::write(&temporary, serde_json::to_vec(&self)?)?;
        if let Err(error) = fs::rename(&temporary, data.join("window-settings.json")) {
            let _ = fs::remove_file(temporary);
            return Err(error);
        }
        Ok(())
    }
}

pub struct Instance {
    _lock: File,
    class_name: Vec<u16>,
}

impl Instance {
    pub fn acquire(data: &Path) -> io::Result<Option<Self>> {
        fs::create_dir_all(data)?;
        let mut hasher = DefaultHasher::new();
        data.canonicalize()?
            .to_string_lossy()
            .to_ascii_lowercase()
            .hash(&mut hasher);
        // The legacy native dashboard uses the same per-profile lock and reopen message.
        let class_name = wide(&format!("Portrove.Native.{:016x}", hasher.finish()));
        for _ in 0..20 {
            match OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .share_mode(0)
                .open(data.join("native-window.lock"))
            {
                Ok(lock) => {
                    return Ok(Some(Self {
                        _lock: lock,
                        class_name,
                    }));
                }
                Err(error) if error.raw_os_error() == Some(ERROR_SHARING_VIOLATION as i32) => {}
                Err(error) => return Err(error),
            }
            let existing = unsafe { FindWindowW(class_name.as_ptr(), null()) };
            if !existing.is_null() {
                let mut pid = 0;
                unsafe {
                    GetWindowThreadProcessId(existing, &mut pid);
                    if pid != 0 {
                        AllowSetForegroundWindow(pid);
                    }
                    if PostMessageW(existing, REOPEN, 0, 0) != 0 {
                        return Ok(None);
                    }
                }
            }
            thread::sleep(Duration::from_millis(80));
        }
        Err(io::Error::other("Another Portrove window is starting."))
    }

    pub fn install(
        self,
        on_open: impl Fn(Option<Page>) + 'static,
        on_quit: impl Fn() + 'static,
    ) -> io::Result<Tray> {
        let open: ReopenAction = Rc::new(on_open);
        let tray = PortroveTray::new().map_err(io::Error::other)?;
        let menu_open = open.clone();
        tray.on_open(move || menu_open(None));
        tray.on_quit(on_quit);
        tray.show().map_err(io::Error::other)?;
        let reopen = ReopenWindow::new(&self.class_name, open)?;
        Ok(Tray {
            _reopen: reopen,
            _tray: tray,
            _instance: self,
        })
    }
}

pub struct Tray {
    _reopen: ReopenWindow,
    _tray: PortroveTray,
    _instance: Instance,
}

const ALERT: u32 = WM_APP + 9;
const RIPPLE: u32 = WM_APP + 10;
const SILENT_FAILURE: u32 = WM_APP + 11;
const DROP: u32 = WM_APP + 12;

fn play_alert(failure: bool) {
    use windows_sys::Win32::Media::Audio::*;
    let sound: &[u8] = if failure {
        include_bytes!("drop.wav")
    } else {
        include_bytes!("ripple.wav")
    };
    // The asynchronous player needs the WAV buffer for the entire playback.
    let ok = unsafe {
        PlaySoundW(
            sound.as_ptr().cast(),
            null_mut(),
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT | SND_SYSTEM,
        )
    };
    trace_alert(if ok != 0 {
        if failure {
            "playing Drop"
        } else {
            "playing Ripple"
        }
    } else {
        "audio unavailable"
    });
}

fn short_name(name: &str) -> String {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut short = String::new();
    for ch in name.chars().filter(|ch| !ch.is_control()) {
        if short.encode_utf16().count() + ch.len_utf16() > 28 {
            short.push('…');
            break;
        }
        short.push(ch);
    }
    short
}

fn reminder(name: &str, count: usize, seconds: u64) -> (String, String) {
    let short = short_name(name);
    let when = match seconds {
        0..=15 => "in a few seconds",
        16..=59 => "in less than a minute",
        60..=89 => "in about a minute",
        _ => "in about 2 minutes",
    };
    if count > 1 {
        (
            format!("{count} apps are about to stop"),
            format!("{short} stops {when}. Open Portrove to choose which apps to keep running."),
        )
    } else {
        (
            format!("{short} will stop {when}"),
            "Still working? Open Portrove and select Keep to leave it running.".into(),
        )
    }
}

#[cfg(test)]
mod reminder_tests {
    use super::reminder;

    #[test]
    fn fits_windows_notification_buffers() {
        for count in [1, 4] {
            for seconds in [5, 40, 75, 120] {
                let (title, body) = reminder(&"🌿".repeat(80), count, seconds);
                assert!(title.encode_utf16().count() < 64);
                assert!(body.encode_utf16().count() < 256);
            }
        }
        assert_eq!(
            reminder("Café Atlas", 1, 110).0,
            "Café Atlas will stop in about 2 minutes"
        );
    }
}

fn trace_alert(event: &str) {
    if std::env::var_os("PORTROVE_TRACE_ALERTS").is_some() {
        use std::io::Write;
        let _ = writeln!(std::io::stderr(), "Portrove alert {event}");
    }
}

impl Tray {
    pub fn warn_expiring(&self, name: &str, count: usize, seconds: u64, sound: bool) {
        self.notify(
            reminder(name, count, seconds),
            if sound { RIPPLE } else { ALERT },
        );
    }
    pub fn warn_failed(&self, name: &str, count: usize, sound: bool) {
        let title = if count > 1 {
            format!("{count} apps failed")
        } else {
            format!("{} failed", short_name(name))
        };
        self.notify(
            (
                title,
                "Open Activity to review the logs and see what went wrong.".into(),
            ),
            if sound { DROP } else { SILENT_FAILURE },
        );
    }
    fn notify(&self, (title, body): (String, String), callback: u32) {
        use windows_sys::Win32::UI::Shell::*;
        let mut notification = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self._reopen.window,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE,
            uCallbackMessage: callback,
            dwInfoFlags: NIIF_NOSOUND
                | if matches!(callback, SILENT_FAILURE | DROP) {
                    NIIF_ERROR
                } else {
                    NIIF_USER | NIIF_LARGE_ICON
                },
            ..Default::default()
        };

        for (target, label) in [
            (&mut notification.szInfoTitle[..], title),
            (&mut notification.szInfo[..], body),
        ] {
            for (unit, ch) in target.iter_mut().zip(label.encode_utf16()) {
                *unit = ch;
            }
        }
        // Shared resource, owned by Windows. The notification icon lives only for this alert.
        unsafe {
            notification.hIcon = LoadIconW(GetModuleHandleW(null()), 1usize as _);
            if notification.hIcon.is_null() {
                notification.hIcon = LoadIconW(null_mut(), IDI_INFORMATION);
            }
            // Register the callback before asking the shell to display the balloon.
            Shell_NotifyIconW(NIM_ADD, &notification);
            notification.hBalloonIcon = notification.hIcon;
            notification.uFlags = NIF_INFO | NIF_MESSAGE;
            if Shell_NotifyIconW(NIM_MODIFY, &notification) == 0 {
                trace_alert("rejected");
                clear_alert(notification.hWnd);
            } else {
                trace_alert("submitted");
            }
        }
    }
}

fn clear_alert(window: HWND) {
    use windows_sys::Win32::UI::Shell::*;
    let notification = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: 1,
        ..Default::default()
    };
    unsafe {
        Shell_NotifyIconW(NIM_DELETE, &notification);
    }
}

type ReopenAction = Rc<dyn Fn(Option<Page>)>;

struct ReopenWindow {
    window: HWND,
    class_name: Vec<u16>,
    _action: Box<ReopenAction>,
}

impl ReopenWindow {
    fn new(class_name: &[u16], action: ReopenAction) -> io::Result<Self> {
        let action = Box::new(action);
        let instance = unsafe { GetModuleHandleW(null()) };
        let window_class = WNDCLASSW {
            lpfnWndProc: Some(reopen_procedure),
            hInstance: instance,
            lpszClassName: class_name.as_ptr(),
            ..Default::default()
        };
        if unsafe { RegisterClassW(&window_class) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // The receiver is a hidden top-level window because FindWindow does not find message-only windows.
        let window = unsafe {
            CreateWindowExW(
                0,
                class_name.as_ptr(),
                null(),
                0,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                instance,
                null(),
            )
        };
        if window.is_null() {
            let error = io::Error::last_os_error();
            unsafe { UnregisterClassW(class_name.as_ptr(), instance) };
            return Err(error);
        }
        unsafe {
            SetWindowLongPtrW(
                window,
                GWLP_USERDATA,
                (&*action as *const ReopenAction) as isize,
            )
        };
        Ok(Self {
            window,
            class_name: class_name.to_vec(),
            _action: action,
        })
    }
}

impl Drop for ReopenWindow {
    fn drop(&mut self) {
        unsafe {
            clear_alert(self.window);
            DestroyWindow(self.window);
            UnregisterClassW(self.class_name.as_ptr(), GetModuleHandleW(null()));
        }
    }
}

unsafe extern "system" fn reopen_procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    use windows_sys::Win32::UI::Shell::{
        NIN_BALLOONHIDE, NIN_BALLOONSHOW, NIN_BALLOONTIMEOUT, NIN_BALLOONUSERCLICK,
    };
    let failure = matches!(message, SILENT_FAILURE | DROP);
    let alert = failure || matches!(message, ALERT | RIPPLE);
    if alert && lparam as u32 == NIN_BALLOONSHOW {
        trace_alert("shown");
        if matches!(message, RIPPLE | DROP) {
            play_alert(failure);
        }
    }
    if alert
        && matches!(
            lparam as u32,
            NIN_BALLOONHIDE | NIN_BALLOONTIMEOUT | NIN_BALLOONUSERCLICK | WM_LBUTTONUP
        )
    {
        clear_alert(window);
    }
    if message == REOPEN || (alert && matches!(lparam as u32, NIN_BALLOONUSERCLICK | WM_LBUTTONUP))
    {
        let context = unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) } as *const ReopenAction;
        if let Some(action) = unsafe { context.as_ref() } {
            let action = action.clone();
            // Let Winit finish dispatching the Windows message before rebuilding a Slint window.
            slint::Timer::single_shot(Duration::ZERO, move || {
                action(alert.then_some(if failure {
                    Page::Activity
                } else {
                    Page::Processes
                }))
            });
        }
        return 0;
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

fn wide(value: &str) -> Vec<u16> {
    value
        .encode_utf16()
        .filter(|unit| *unit != 0)
        .chain([0])
        .collect()
}

fn hwnd(window: &slint::Window) -> Option<HWND> {
    let handle = window.window_handle();
    match handle.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get() as HWND),
        _ => None,
    }
}

pub fn request_close(window: &slint::Window) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
    if let Some(handle) = hwnd(window) {
        unsafe {
            PostMessageW(handle, WM_CLOSE, 0, 0);
        }
    }
}

pub fn foreground(window: &slint::Window) {
    if let Some(window) = hwnd(window) {
        unsafe {
            use windows_sys::Win32::Graphics::Dwm::{
                DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
            };
            // Windows 11 ignores this preference for maximized windows.
            let corner = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                window,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                (&corner as *const i32).cast(),
                std::mem::size_of_val(&corner) as u32,
            );
            if IsIconic(window) != 0 {
                ShowWindow(window, SW_RESTORE);
            }
            SetForegroundWindow(window);
        }
    }
}

// Shell extensions stay loaded for the lifetime of their host. Keep them out
// of the long-lived dashboard and return just the selected path over stdout.
pub fn run_picker() -> io::Result<()> {
    let mut args = std::env::args_os().skip(2);
    let owner = args
        .next()
        .and_then(|s| s.to_str()?.parse::<isize>().ok())
        .ok_or_else(|| io::Error::other("Missing dialog owner"))?;
    let mode = args.next().unwrap_or_default();
    let initial = args.next().unwrap_or_default();
    let path = if mode == "image" {
        crate::folder::pick_image(owner, &initial.to_string_lossy())
    } else {
        crate::folder::pick(owner, &initial.to_string_lossy())
    }
    .map_err(io::Error::other)?;
    serde_json::to_writer(io::stdout(), &path).map_err(io::Error::other)
}

pub type Picker = thread::JoinHandle<io::Result<Option<String>>>;

pub fn pick(window: &slint::Window, image: bool, initial: &str) -> io::Result<Picker> {
    use std::os::windows::process::CommandExt;
    let owner = hwnd(window).ok_or_else(|| io::Error::other("Missing dialog owner"))?;
    let mut command = std::process::Command::new(std::env::current_exe()?);
    command
        .arg("--picker")
        .arg((owner as isize).to_string())
        .arg(if image { "image" } else { "folder" })
        .arg(initial)
        .creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    thread::Builder::new().spawn(move || {
        let output = command.output()?;
        if !output.status.success() {
            return Err(io::Error::other(
                String::from_utf8_lossy(&output.stderr).into_owned(),
            ));
        }
        serde_json::from_slice(&output.stdout).map_err(io::Error::other)
    })
}

pub fn release_heap() {
    use windows_sys::Win32::System::Memory::{
        GetProcessHeap, HeapOptimizeResources, HeapSetInformation,
    };
    // HEAP_OPTIMIZE_RESOURCES_INFORMATION v1, no flags. Only decommit free pages.
    let info = [1u32, 0];
    unsafe {
        HeapSetInformation(
            GetProcessHeap(),
            HeapOptimizeResources,
            info.as_ptr().cast(),
            size_of_val(&info),
        );
    }
}

pub fn copy(window: &slint::Window, text: &str) -> io::Result<()> {
    let window =
        hwnd(window).ok_or_else(|| io::Error::other("The Portrove window is unavailable."))?;
    let text = wide(text);
    unsafe {
        if OpenClipboard(window) == 0 {
            return Err(io::Error::last_os_error());
        }
        let result = copy_to_open_clipboard(&text);
        CloseClipboard();
        result
    }
}

fn copy_to_open_clipboard(text: &[u16]) -> io::Result<()> {
    unsafe {
        let buffer = GlobalAlloc(GMEM_MOVEABLE, size_of_val(text));
        if buffer.is_null() {
            return Err(io::Error::last_os_error());
        }
        let data = GlobalLock(buffer);
        if data.is_null() {
            let error = io::Error::last_os_error();
            GlobalFree(buffer);
            return Err(error);
        }
        copy_nonoverlapping(text.as_ptr(), data.cast(), text.len());
        GlobalUnlock(buffer);
        if EmptyClipboard() == 0 || SetClipboardData(UNICODE_TEXT, buffer).is_null() {
            let error = io::Error::last_os_error();
            GlobalFree(buffer);
            return Err(error);
        }
    }
    Ok(())
}

pub fn open(window: &slint::Window, target: &str) -> io::Result<()> {
    let verb = wide("open");
    let target = wide(target);
    let result = unsafe {
        ShellExecuteW(
            hwnd(window).unwrap_or(null_mut()),
            verb.as_ptr(),
            target.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    } as isize;
    if result <= 32 {
        return Err(io::Error::other(
            "Windows could not open this address or file.",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_compatible_with_native_and_tauri() {
        let native: Preferences = serde_json::from_str(r#"{"quit_on_close":true}"#).unwrap();
        assert_eq!(
            native,
            Preferences {
                quit_on_close: true,
                ..Preferences::default()
            }
        );

        let tauri = Preferences {
            quit_on_close: false,
            release_window_on_close: false,
        };
        let json = serde_json::to_vec(&tauri).unwrap();
        assert_eq!(serde_json::from_slice::<Preferences>(&json).unwrap(), tauri);
    }
}

pub fn recycle_cache(path: &Path) -> Result<(), String> {
    use win32::{
        Win32::{
            System::Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                CoUninitialize,
            },
            UI::Shell::{
                FOF_ALLOWUNDO, FOFX_ADDUNDORECORD, FOFX_RECYCLEONDELETE, FileOperation,
                IFileOperation, IShellItem, SHCreateItemFromParsingName,
            },
        },
        core::HSTRING,
    };
    let recycle = || -> win32::core::Result<bool> {
        unsafe {
            let operation: IFileOperation =
                CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
            operation
                .SetOperationFlags(FOFX_RECYCLEONDELETE | FOFX_ADDUNDORECORD | FOF_ALLOWUNDO)?;
            let item: IShellItem =
                SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None)?;
            operation.DeleteItem(&item, None)?;
            operation.PerformOperations()?;
            Ok(!operation.GetAnyOperationsAborted()?.as_bool())
        }
    };
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok() }.map_err(|e| e.to_string())?;
    let result = recycle();
    unsafe { CoUninitialize() };
    match result {
        Ok(true) => Ok(()),
        Ok(false) => Err("Cleanup cancelled.".into()),
        Err(error) => Err(error.to_string()),
    }
}
