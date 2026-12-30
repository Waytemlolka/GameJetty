//! Native hit testing for the single, borderless Windows window.
//! Windows handles dragging, double click, snap and resize loops.
use std::sync::OnceLock;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
    System::LibraryLoader::{GetModuleHandleW, GetProcAddress},
    UI::{
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};
pub const HEIGHT: u32 = 34;
pub const GRIP: i32 = 24;
pub const BUTTON: u32 = 46;
pub const MENUS: [u32; 4] = [130, 52, 112, 82];

type DpiQuery = unsafe extern "system" fn(HWND) -> u32;

// Early Windows 10 builds lack GetDpiForWindow. Cache absence as well as success.
fn dpi_query() -> Option<DpiQuery> {
    static QUERY: OnceLock<Option<DpiQuery>> = OnceLock::new();
    // SAFETY: user32 is already imported for the lifetime of this process.
    // The exported GetDpiForWindow function has the DpiQuery signature.
    *QUERY.get_or_init(|| unsafe {
        let module = GetModuleHandleW(windows_sys::w!("user32.dll"));
        if module.is_null() {
            return None;
        }
        let proc = GetProcAddress(module, windows_sys::s!("GetDpiForWindow"))?;
        Some(std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            DpiQuery,
        >(proc))
    })
}

fn hit_test_dpi(dpi: Option<u32>) -> i32 {
    dpi.filter(|&value| value != 0).unwrap_or(96) as i32
}

// Window and monitor rectangles are both in physical screen coordinates.
// A negative origin is valid on a monitor left of or above the primary one.
fn fitted_bounds(window: RECT, work: RECT) -> Option<[i32; 4]> {
    let axis = |start: i32, end: i32, near: i32, far: i32| {
        let length = end.checked_sub(start)?.min(far.checked_sub(near)?);
        (length > 0).then(|| (start.clamp(near, far - length), length))
    };
    let (x, w) = axis(window.left, window.right, work.left, work.right)?;
    let (y, h) = axis(window.top, window.bottom, work.top, work.bottom)?;
    (x != window.left || y != window.top || x + w != window.right || y + h != window.bottom)
        .then_some([x, y, w, h])
}

// SAFETY: hwnd belongs to our window on this thread. Keep the system's
// minimized/maximized bounds and avoid moving an already visible restored window.
unsafe fn fit_on_open(hwnd: HWND) {
    unsafe {
        if IsZoomed(hwnd) != 0 || IsIconic(hwnd) != 0 {
            return;
        }
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..std::mem::zeroed()
        };
        let mut bounds = std::mem::zeroed();
        if !monitor.is_null()
            && GetMonitorInfoW(monitor, &mut info) != 0
            && GetWindowRect(hwnd, &mut bounds) != 0
            && let Some([x, y, width, height]) = fitted_bounds(bounds, info.rcWork)
        {
            // A small screen can have less space than the normal resize minimum.
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                x,
                y,
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOSENDCHANGING,
            );
        }
    }
}

fn hit(x: i32, y: i32, w: i32, h: i32, zoom: bool) -> u32 {
    if !zoom {
        if x >= w - GRIP && y >= h - GRIP {
            return HTBOTTOMRIGHT;
        }
        let left = x < 5;
        let right = x >= w - 5;
        let top = y < 4;
        let bottom = y >= h - 5;
        match (left, right, top, bottom) {
            (true, _, true, _) => return HTTOPLEFT,
            (_, true, true, _) => return HTTOPRIGHT,
            (true, _, _, true) => return HTBOTTOMLEFT,
            (_, true, _, true) => return HTBOTTOMRIGHT,
            (true, _, _, _) => return HTLEFT,
            (_, true, _, _) => return HTRIGHT,
            (_, _, true, _) => return HTTOP,
            (_, _, _, true) => return HTBOTTOM,
            _ => {}
        }
    }
    if y < HEIGHT as i32 && x >= MENUS.iter().sum::<u32>() as i32 && x < w - (BUTTON * 3) as i32 {
        HTCAPTION
    } else {
        HTCLIENT
    }
}

// SAFETY: installed only on the creating thread of this HWND, with no borrowed state.
unsafe extern "system" fn procedure(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    // SAFETY: window and message arguments are provided by the system for this call.
    unsafe {
        if msg == WM_NCDESTROY {
            RemoveWindowSubclass(hwnd, Some(procedure), id);
        } else if msg == WM_NCHITTEST {
            let mut r = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            let mut p = windows_sys::Win32::Foundation::POINT {
                x: lp as i16 as i32,
                y: (lp >> 16) as i16 as i32,
            };
            if windows_sys::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut p) != 0
                && GetClientRect(hwnd, &mut r) != 0
            {
                let dpi = hit_test_dpi(dpi_query().map(|query| query(hwnd)));
                let unit = |v: i32| v * 96 / dpi;
                return hit(
                    unit(p.x),
                    unit(p.y),
                    unit(r.right),
                    unit(r.bottom),
                    IsZoomed(hwnd) != 0,
                ) as LRESULT;
            }
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }
}

pub fn install(window: &dyn iced::window::Window) -> bool {
    use iced::window::raw_window_handle::RawWindowHandle;
    let Ok(handle) = window.window_handle() else {
        return false;
    };
    let RawWindowHandle::Win32(native) = handle.as_raw() else {
        return false;
    };
    // SAFETY: iced invokes window::run on the owning event loop thread.
    unsafe {
        let hwnd = native.hwnd.get() as HWND;
        if SetWindowSubclass(hwnd, Some(procedure), 1, 0) == 0 {
            return false;
        }
        fit_on_open(hwnd);
        true
    }
}

/// Only navigate a local directory via Explorer. Do not execute a shell verb
/// or treat paths from Steam as command lines.
pub fn reveal(path: &std::path::Path) -> bool {
    use std::os::windows::{ffi::OsStrExt, fs::MetadataExt};
    use windows_sys::Win32::{
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
        UI::Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems},
    };
    if !crate::storage::local_volume(path)
        || path
            .ancestors()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .any(|parent| {
                std::fs::symlink_metadata(parent)
                    .map_or(true, |m| !m.is_dir() || m.file_attributes() & 0x400 != 0)
            })
    {
        return false;
    }
    let path: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: the UTF-16 buffer is live until ILCreateFromPathW returns.
    // Balance COM initialization and dispose the returned PIDL exactly once.
    unsafe {
        let hr = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        if hr < 0 && hr != windows_sys::Win32::Foundation::RPC_E_CHANGED_MODE {
            return false;
        }
        let pidl = ILCreateFromPathW(path.as_ptr());
        let opened =
            !pidl.is_null() && SHOpenFolderAndSelectItems(pidl, 0, std::ptr::null(), 0) >= 0;
        if !pidl.is_null() {
            ILFree(pidl);
        }
        if hr >= 0 {
            CoUninitialize();
        }
        opened
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rect([left, top, right, bottom]: [i32; 4]) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }
    #[test]
    fn hit_test_uses_default_dpi_for_missing_or_failed_query() {
        assert_eq!(hit_test_dpi(None), 96);
        assert_eq!(hit_test_dpi(Some(0)), 96);
        assert_eq!(hit_test_dpi(Some(144)), 144);
    }
    #[test]
    fn initial_window_fits_work_area_at_different_display_scales() {
        for (dpi, expected) in [
            (96, None),
            (120, Some([160, 20, 1600, 1000])),
            (144, Some([0, 0, 1920, 1008])),
            (192, Some([0, 0, 1920, 984])),
        ] {
            let w = 1280 * dpi / 96;
            let h = 800 * dpi / 96;
            let x = (1920 - w) / 2;
            let y = (1080 - h) / 2;
            let work = rect([0, 0, 1920, 1080 - 48 * dpi / 96]);
            assert_eq!(fitted_bounds(rect([x, y, x + w, y + h]), work), expected);
        }
    }
    #[test]
    fn laptop_taskbar_reduces_only_height_and_restored_bounds_are_stable() {
        let work = rect([0, 40, 1366, 768]);
        assert_eq!(
            fitted_bounds(rect([43, -16, 1323, 784]), work),
            Some([43, 40, 1280, 728])
        );
        assert_eq!(fitted_bounds(rect([43, 40, 1323, 768]), work), None);
    }
    #[test]
    fn restore_keeps_valid_positions_and_fits_the_selected_monitor() {
        let secondary = rect([-1920, -180, 0, 860]);
        assert_eq!(
            fitted_bounds(rect([-1800, -120, -520, 680]), secondary),
            None
        );
        assert_eq!(
            fitted_bounds(rect([-2400, -360, -1120, 440]), secondary),
            Some([-1920, -180, 1280, 800])
        );
        // The second screen disappeared. Preserve size and move to the nearest work area.
        let primary = rect([48, 0, 1920, 1080]);
        assert_eq!(
            fitted_bounds(rect([-1800, 450, -520, 1250]), primary),
            Some([48, 280, 1280, 800])
        );
        assert_eq!(fitted_bounds(rect([0, 0, 0, 0]), primary), None);
        assert_eq!(fitted_bounds(primary, rect([0, 0, 0, 0])), None);
    }
    #[test]
    fn edges_drag_space_and_controls_do_not_overlap() {
        for (x, y, expected) in [
            (0, 0, HTTOPLEFT),
            (0, 799, HTBOTTOMLEFT),
            (1279, 0, HTTOPRIGHT),
            (1279, 799, HTBOTTOMRIGHT),
            (1265, 786, HTBOTTOMRIGHT),
            (1255, 785, HTCLIENT),
            (1265, 775, HTCLIENT),
            (1265, 798, HTBOTTOMRIGHT),
            (0, 88, HTLEFT),
            (1279, 90, HTRIGHT),
            (701, 0, HTTOP),
            (900, 799, HTBOTTOM),
            (200, 16, HTCLIENT),
            (610, 14, HTCAPTION),
            (1210, 16, HTCLIENT),
            (700, 35, HTCLIENT),
        ] {
            assert_eq!(hit(x, y, 1280, 800, false), expected)
        }
        assert_eq!(hit(1265, 786, 1280, 800, true), HTCLIENT);
        assert_eq!(hit(0, 0, 1280, 800, true), HTCLIENT);
        assert_eq!(hit(601, 0, 1280, 800, true), HTCAPTION);
    }
}
