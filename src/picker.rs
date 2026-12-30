//! Windows file dialogs owned by GameJetty. Paths stay in the local UI task.
use std::{os::windows::ffi::OsStringExt, path::PathBuf};
use windows_sys::Win32::UI::Controls::Dialogs::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Image,
    Game,
    Export,
    Import,
}
impl Kind {
    pub fn pick(self, window: &dyn iced::window::Window) -> Option<PathBuf> {
        use iced::window::raw_window_handle::RawWindowHandle;
        let RawWindowHandle::Win32(handle) = window.window_handle().ok()?.as_raw() else {
            return None;
        };
        let (title, mask, default, save) = match self {
            Self::Export => (
                crate::tr!("Экспортировать копию", "Export a backup"),
                "GameJetty\0*.gjbackup\0\0",
                "GameJetty.gjbackup",
                true,
            ),
            Self::Import => (
                crate::tr!("Открыть копию", "Open backup"),
                "GameJetty\0*.gjbackup\0\0",
                "",
                false,
            ),
            Self::Game => (
                crate::tr!("Выберите файл игры", "Choose game executable"),
                "EXE\0*.exe\0\0",
                "",
                false,
            ),
            Self::Image => (
                crate::tr!("Выберите изображение", "Choose an image"),
                "PNG, JPEG\0*.png;*.jpg;*.jpeg\0\0",
                "",
                false,
            ),
        };
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
        let mut path = vec![0u16; 32768];
        let name = wide(default);
        path[..name.len()].copy_from_slice(&name);
        let filter = wide(mask);
        let title = wide(title);
        let suffix = wide("gjbackup");
        // SAFETY: all buffers and the parent HWND remain live throughout this synchronous modal dialog.
        unsafe {
            let mut dialog = OPENFILENAMEW {
                lStructSize: size_of::<OPENFILENAMEW>() as u32,
                hwndOwner: handle.hwnd.get() as _,
                lpstrFilter: filter.as_ptr(),
                lpstrTitle: title.as_ptr(),
                lpstrDefExt: if save {
                    suffix.as_ptr()
                } else {
                    std::ptr::null()
                },
                nFilterIndex: 1,
                lpstrFile: path.as_mut_ptr(),
                nMaxFile: path.len() as u32,
                Flags: OFN_EXPLORER
                    | OFN_NOCHANGEDIR
                    | OFN_DONTADDTORECENT
                    | OFN_PATHMUSTEXIST
                    | OFN_HIDEREADONLY
                    | if save {
                        OFN_OVERWRITEPROMPT
                    } else {
                        OFN_FILEMUSTEXIST
                    },
                ..std::mem::zeroed()
            };
            let ok = if save {
                GetSaveFileNameW(&mut dialog)
            } else {
                GetOpenFileNameW(&mut dialog)
            };
            if ok == 0 {
                return None;
            }
        }
        let end = path.iter().position(|v| *v == 0)?;
        Some(std::ffi::OsString::from_wide(&path[..end]).into())
    }
}
