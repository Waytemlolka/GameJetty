//! Defer to Steam's own close-to-tray behavior. Never hide an arbitrary
//! foreground window or a sign-in prompt, and never close the Steam process.
use crate::steam;
use std::sync::atomic::{AtomicU64, Ordering};
use std::{path::Path, ptr::null_mut, thread, time::Duration};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{
        FindWindowExW, GW_ENABLEDPOPUP, GW_OWNER, GWL_STYLE, GetWindow, GetWindowLongW,
        GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE, WS_CHILD, WS_DISABLED,
    },
};

fn is_helper(root: &Path, image: &Path) -> bool {
    ["cef.win64", "cef.win32"].iter().any(|arch| {
        let expected = root
            .join("bin")
            .join("cef")
            .join(arch)
            .join("steamwebhelper.exe");
        image.as_os_str().eq_ignore_ascii_case(expected.as_os_str())
    })
}

fn eligible(root: &Path, hwnd: HWND) -> bool {
    let mut pid = 0;
    // SAFETY: hwnd was returned by FindWindowExW. These queries are read-only,
    // handles may become invalid, and pid points to a live local variable.
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let popup = GetWindow(hwnd, GW_ENABLEDPOPUP);
        if style == 0
            || style & (WS_DISABLED | WS_CHILD) != 0
            || IsWindowVisible(hwnd) == 0
            || !GetWindow(hwnd, GW_OWNER).is_null()
            || (!popup.is_null() && popup != hwnd && IsWindowVisible(popup) != 0)
            || GetWindowThreadProcessId(hwnd, &mut pid) == 0
        {
            return false;
        }
    }
    steam::process_path(pid).is_some_and(|image| is_helper(root, &image))
}

fn main_window(root: &Path) -> Option<HWND> {
    let class = windows_sys::w!("SDL_app");
    let title = windows_sys::w!("Steam");
    let mut after = null_mut();
    let mut found = None;
    // Only top-level windows with both the main class and the exact Steam
    // caption. If two windows match or the window list is unstable, skip it.
    for _ in 0..16 {
        // SAFETY: both UTF-16 literals are static and zero terminated.
        after = unsafe { FindWindowExW(null_mut(), after, class, title) };
        if after.is_null() {
            return found;
        }
        if eligible(root, after) && found.replace(after).is_some() {
            return None;
        }
    }
    None
}

fn post_close(root: &Path, user: u64) -> bool {
    if let Some(hwnd) = main_window(root)
        && super::current(root) == Ok(Some(user))
        && eligible(root, hwnd)
    {
        // SAFETY: target is the verified client window. WM_CLOSE carries no
        // pointers. Steam can decline the request or hide itself in the tray.
        return unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) != 0 };
    }
    false
}

pub(crate) fn visible() -> bool {
    super::client_root().is_ok_and(|root| main_window(&root).is_some())
}

pub(super) fn minimize(root: &Path, user: u64) {
    post_close(root, user);
}

// Steam may show its main window shortly after accepting a command. Stop
// permanently on a successful post, sign-out or a different active account.
fn wait_for_window(
    same_session: impl Fn() -> bool,
    mut post: impl FnMut() -> bool,
    mut sleep: impl FnMut(Duration),
) {
    for delay in [0, 150, 300, 450, 600] {
        if delay != 0 {
            sleep(Duration::from_millis(delay));
        }
        if !same_session() || post() {
            break;
        }
    }
}

// Explicitly opening Steam downloads always supersedes any queued hide.
static GENERATION: AtomicU64 = AtomicU64::new(0);

pub(super) fn cancel() {
    GENERATION.fetch_add(1, Ordering::Relaxed);
}

fn startup_window(
    login: bool,
    same: impl Fn() -> bool,
    current: impl Fn() -> super::Result<Option<u64>>,
    mut post: impl FnMut(u64) -> bool,
    mut wait: impl FnMut(Duration),
) {
    for tick in 0..=30 {
        if tick > 0 {
            wait(Duration::from_millis(500));
        }
        if !same() {
            return;
        }
        match current() {
            Ok(Some(user)) => {
                if login {
                    wait_for_window(
                        || same() && current() == Ok(Some(user)),
                        || post(user),
                        wait,
                    );
                } else if same() {
                    post(user);
                }
                return;
            }
            Ok(None) if login => continue,
            _ => return,
        }
    }
}

/// At normal startup inspect the client once. At Windows sign-in the two
/// startup apps can arrive out of order. Give a concurrent Steam login one
/// bounded opportunity, then leave future manual opens alone.
pub(super) fn at_start(login: bool) -> impl Future<Output = ()> {
    let generation = GENERATION.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    async move {
        let Ok(root) = super::client_root() else {
            return;
        };
        let hide = move || {
            startup_window(
                login,
                || GENERATION.load(Ordering::Relaxed) == generation,
                || super::current(&root),
                |user| post_close(&root, user),
                thread::sleep,
            )
        };
        if login {
            // Keep the bounded Steam startup wait off the UI executor.
            let _ = thread::Builder::new()
                .name("gj-session-start".into())
                .spawn(hide);
        } else {
            hide();
        }
    }
}
pub(super) fn after_action(user: u64) -> impl Future<Output = ()> {
    let generation = GENERATION.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    async move {
        if let Ok(root) = super::client_root() {
            wait_for_window(
                || {
                    GENERATION.load(Ordering::Relaxed) == generation
                        && super::current(&root) == Ok(Some(user))
                },
                || post_close(&root, user),
                thread::sleep,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_login_handles_a_ready_user_before_the_first_window() {
        for ready_at in [0, 2] {
            let time = std::cell::Cell::new(Duration::ZERO);
            let mut attempts = 0;
            let tick = || time.get() >= Duration::from_secs(ready_at);
            startup_window(
                true,
                || true,
                || Ok(tick().then_some(101)),
                |user| {
                    assert_eq!(user, 101);
                    attempts += 1;
                    attempts == 3
                },
                |delay| time.set(time.get() + delay),
            );
            assert_eq!(attempts, 3);
            assert_eq!(
                time.get(),
                Duration::from_secs(ready_at) + Duration::from_millis(450)
            );
        }
    }

    #[test]
    fn normal_startup_checks_once_and_login_stops_on_manual_open_or_session_change() {
        for active in [Some(1), None] {
            let mut posts = 0;
            startup_window(
                false,
                || true,
                || Ok(active),
                |_| {
                    posts += 1;
                    false
                },
                |_| panic!("manual startup must not wait"),
            );
            assert_eq!(posts, usize::from(active.is_some()));
        }
        let cancelled = std::cell::Cell::new(false);
        startup_window(
            true,
            || !cancelled.get(),
            || Ok(None),
            |_| panic!("cancelled"),
            |_| assert!(!cancelled.replace(true)),
        );
        let user = std::cell::Cell::new(1);
        let mut posts = 0;
        startup_window(
            true,
            || true,
            || Ok(Some(user.get())),
            |id| {
                assert_eq!(id, 1);
                posts += 1;
                false
            },
            |_| user.set(2),
        );
        assert_eq!(posts, 1);
        let mut total = Duration::ZERO;
        startup_window(
            true,
            || true,
            || Ok(None),
            |_| panic!("signed out"),
            |delay| total += delay,
        );
        assert_eq!(total, Duration::from_secs(15));
        startup_window(
            true,
            || true,
            || Err("unexpected client"),
            |_| panic!("different client"),
            |_| panic!("stop on path mismatch"),
        );
    }

    #[test]
    fn late_window_is_closed_once_and_never_polled_after_success() {
        let mut attempts = 0;
        wait_for_window(
            || true,
            || {
                attempts += 1;
                attempts == 3
            },
            |_| {},
        );
        assert_eq!(attempts, 3);
    }

    #[test]
    fn a_changed_account_stops_the_retry_before_posting() {
        let active = std::cell::Cell::new(true);
        let mut attempts = 0;
        wait_for_window(
            || active.get(),
            || {
                attempts += 1;
                false
            },
            |_| active.set(false),
        );
        assert_eq!(attempts, 1);
    }

    #[test]
    fn no_main_window_has_a_short_deadline() {
        let mut elapsed = Duration::ZERO;
        wait_for_window(|| true, || false, |delay| elapsed += delay);
        assert_eq!(elapsed, Duration::from_millis(1500));
    }
    #[test]
    fn only_a_web_helper_in_the_active_steam_installation_can_receive_close() {
        let root = Path::new(r"c:\program files (x86)\steam");
        assert!(is_helper(
            root,
            Path::new(r"C:\Program Files (x86)\Steam\bin\cef\cef.win64\steamwebhelper.exe")
        ));
        for other in [
            r"C:\Steam\bin\cef\cef.win64\steamwebhelper.exe",
            r"C:\Program Files (x86)\Steam\steam.exe",
            r"C:\Program Files (x86)\Steam\steamapps\common\steamwebhelper.exe",
            r"C:\Program Files (x86)\Steam\bin\cef\cef.win64\steamwebhelper.exe.bak",
        ] {
            assert!(!is_helper(root, Path::new(other)));
        }
    }
}
