use std::path::Path;
use win32::{
    Win32::{
        Foundation::{ERROR_CANCELLED, HWND},
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoTaskMemFree, CoUninitialize,
        },
        UI::Shell::{
            FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, IShellItem,
            SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
        },
    },
    core::{HRESULT, HSTRING, Result, w},
};

pub fn pick(owner: isize, initial: &str) -> Result<Option<String>> {
    pick_path(owner, initial, Selection::Folder)
}

#[cfg(feature = "slint-ui")]
pub fn pick_image(owner: isize, initial: &str) -> Result<Option<String>> {
    pick_path(owner, initial, Selection::Image)
}

enum Selection {
    Folder,
    #[cfg(feature = "slint-ui")]
    Image,
}

fn pick_path(owner: isize, initial: &str, selection: Selection) -> Result<Option<String>> {
    // The request thread may already own an STA; balance both successful initialization results.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
    let result = show(HWND(owner as *mut _), Path::new(initial), selection);
    unsafe { CoUninitialize() };
    result
}

fn show(owner: HWND, initial: &Path, selection: Selection) -> Result<Option<String>> {
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        let options = dialog.GetOptions()? | FOS_FORCEFILESYSTEM;
        match selection {
            Selection::Folder => {
                dialog.SetTitle(w!("Select project folder"))?;
                dialog.SetOptions(options | FOS_PICKFOLDERS)?;
            }
            #[cfg(feature = "slint-ui")]
            Selection::Image => {
                use win32::Win32::UI::Shell::{Common::COMDLG_FILTERSPEC, FOS_FILEMUSTEXIST};
                dialog.SetTitle(w!("Select project icon"))?;
                dialog.SetOptions(options | FOS_FILEMUSTEXIST)?;
                dialog.SetFileTypes(&[COMDLG_FILTERSPEC {
                    pszName: w!("Supported images"),
                    pszSpec: w!("*.svg;*.png;*.ico;*.webp;*.jpg;*.jpeg"),
                }])?;
            }
        }
        let directory = if initial.is_dir() {
            Some(initial)
        } else {
            initial.parent()
        };
        if let Some(directory) = directory.filter(|path| path.is_absolute() && path.is_dir())
            && let Ok(folder) = SHCreateItemFromParsingName::<_, _, IShellItem>(
                &HSTRING::from(directory.to_string_lossy().as_ref()),
                None,
            )
        {
            dialog.SetFolder(&folder)?;
        }
        match dialog.Show(Some(owner)) {
            Err(error) if error.code() == HRESULT::from_win32(ERROR_CANCELLED.0) => {
                return Ok(None);
            }
            result => result?,
        }
        let path = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let result = path.to_string();
        CoTaskMemFree(Some(path.0.cast()));
        Ok(Some(result?))
    }
}
