//! Windows notification area for GameJetty. It has a separate message pump so the
//! graphics window and its swap chain can be destroyed while the app is parked.
use iced::futures::channel::mpsc::{self, UnboundedReceiver, UnboundedSender};
use std::{
    cell::{Cell, OnceCell},
    ffi::OsString,
    hash::{DefaultHasher, Hash, Hasher},
    mem::{size_of, zeroed},
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    sync::mpsc::{RecvTimeoutError, sync_channel},
    thread,
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{
        CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM,
        LRESULT, POINT, WPARAM,
    },
    System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
    UI::{Shell::*, WindowsAndMessaging::*},
};

const EVENT: u32 = WM_APP + 10;
const PLACE: u32 = WM_APP + 11;
const REMOVE: u32 = WM_APP + 12;
const WAKE: u32 = WM_APP + 13;
const END: u32 = WM_APP + 14;
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
const STEAM_ON: u32 = WM_APP + 15;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Restore,
    ReleaseWindow(usize),
    Recent,
    Favorites,
    Accounts,
    Downloads,
    Settings,
    Game(u32, Option<u64>),
    Profile(u64),
    Steam,
    Exit,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Placement {
    Unavailable,
    Ready,
    Timed,
}

pub enum Instance {
    Primary(Bridge, UnboundedReceiver<Event>),
    Activated,
    Busy,
    Unavailable,
}
pub struct Bridge {
    choices: SharedMenu,
    hwnd: usize,
    thread: Option<thread::JoinHandle<()>>,
}

impl Bridge {
    pub(crate) fn set_shortcuts(&self, value: Shortcuts) {
        if let Ok(mut menu) = self.choices.lock() {
            *menu = value
        }
    }
    pub fn steam_enabled(&self, enabled: bool) {
        // SAFETY: local value sent only to our own tray window.
        unsafe {
            PostMessageW(self.hwnd as HWND, STEAM_ON, usize::from(enabled), 0);
        }
    }
    pub fn place(&self) -> bool {
        self.park(0) == Placement::Ready
    }
    // A non-zero ticket keeps the renderer reusable for a quick restore.
    pub fn park(&self, ticket: usize) -> Placement {
        let mut result = 0;
        // SAFETY: the receiver is our own window. No pointers cross the message boundary.
        let delivered = unsafe {
            SendMessageTimeoutW(
                self.hwnd as HWND,
                PLACE,
                ticket,
                0,
                SMTO_ABORTIFHUNG | SMTO_BLOCK,
                1800,
                &mut result,
            ) != 0
        };
        match (delivered, result) {
            (true, 1) => Placement::Ready,
            (true, 2) => Placement::Timed,
            _ => Placement::Unavailable,
        }
    }
    pub fn remove(&self, ticket: usize) {
        // SAFETY: only the pump owns the icon. A queued remove must not
        // remove an icon belonging to a later request to park.
        unsafe {
            PostMessageW(self.hwnd as HWND, REMOVE, ticket, 0);
        }
    }
}
impl Drop for Bridge {
    fn drop(&mut self) {
        // SAFETY: the window is destroyed on its owner thread.
        unsafe {
            PostMessageW(self.hwnd as HWND, END, 0, 0);
        }
        if let Some(worker) = self.thread.take() {
            let _ = worker.join();
            // The final iced action can run in winit's AboutToWait handler.
            // With no visible HWND left, the following wait might otherwise
            // block until unrelated input even though exit was requested.
            // SAFETY: queue a harmless wake-up on this very thread only.
            unsafe {
                PostThreadMessageW(
                    windows_sys::Win32::System::Threading::GetCurrentThreadId(),
                    WM_NULL,
                    0,
                    0,
                );
            }
        }
    }
}

thread_local! {
    static CHOICES:OnceCell<SharedMenu>=const{OnceCell::new()};
    static OUTPUT:OnceCell<UnboundedSender<Event>>=const{OnceCell::new()};
    static ALLOW_STEAM:Cell<bool>=const{Cell::new(false)};
    static VISIBLE:Cell<bool>=const{Cell::new(false)};
    static TICKET:Cell<usize>=const{Cell::new(0)};
    static TASKBAR:Cell<u32>=const{Cell::new(0)};
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn key() -> String {
    let data = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    key_for(
        data.as_deref(),
        std::env::current_exe().ok().as_deref(),
        &std::env::args_os().skip(1).collect::<Vec<_>>(),
    )
}

fn key_for(data: Option<&Path>, exe: Option<&Path>, args: &[OsString]) -> String {
    let mut h = DefaultHasher::new();
    // Installed and portable copies share all writable files under LocalAppData.
    // Match App::start: sample sizes and measurement flags alone still open real data.
    data.map(|dir| PathBuf::from(dir.to_string_lossy().to_lowercase()))
        .hash(&mut h);
    #[cfg(test)]
    std::process::id().hash(&mut h);
    if args.iter().any(|a| a == "--demo") {
        "demo".hash(&mut h);
        exe.hash(&mut h);
        args.iter()
            .find(|a| matches!(a.to_str(), Some("--games=300" | "--games=1000")))
            .hash(&mut h);
        args.iter().any(|a| a == "--measure").hash(&mut h);
    } else if args.iter().any(|a| a == "--inspect-library") {
        "inspect".hash(&mut h);
        exe.hash(&mut h);
    }
    format!("GameJetty.Tray.{:016x}", h.finish())
}

pub fn connect() -> Instance {
    connect_with_key(key())
}

fn connect_with_key(name: String) -> Instance {
    enum Ready {
        Window(usize),
        Activated,
        Busy,
    }
    let (events, input) = mpsc::unbounded();
    // A late worker must not enter its message loop after startup timed out.
    let (ready, result) = sync_channel(0);
    let choices = SharedMenu::default();
    let for_icon = choices.clone();
    let worker = thread::Builder::new()
        .name("gj-notification".into())
        .spawn(move || {
            let class = wide(&name);
            let lock = wide(&format!("Local\\{name}"));
            // SAFETY: UTF-16 buffers and the process instance remain alive for the
            // entire message loop. Only this thread creates or destroys its window.
            unsafe {
                let mutex = CreateMutexW(null(), 0, lock.as_ptr());
                if mutex.is_null() {
                    // Another instance may own the mutex at a higher privilege level.
                    if GetLastError() == ERROR_ACCESS_DENIED {
                        let _ = ready.send(Ready::Busy);
                    }
                    return;
                }
                if GetLastError() == ERROR_ALREADY_EXISTS {
                    let mut status = Ready::Busy;
                    for _ in 0..40 {
                        let old = FindWindowW(class.as_ptr(), null());
                        if !old.is_null() && PostMessageW(old, WAKE, 0, 0) != 0 {
                            status = Ready::Activated;
                            break;
                        }
                        thread::sleep(Duration::from_millis(25));
                    }
                    CloseHandle(mutex);
                    // Even when the first window cannot be woken, its mutex
                    // forbids starting a second writer via the tray fallback.
                    let _ = ready.send(status);
                    return;
                }
                let module = GetModuleHandleW(null());
                let definition = WNDCLASSW {
                    lpfnWndProc: Some(callback),
                    hInstance: module,
                    lpszClassName: class.as_ptr(),
                    ..zeroed()
                };
                if RegisterClassW(&definition) == 0 {
                    CloseHandle(mutex);
                    return;
                }
                OUTPUT.with(|o| {
                    let _ = o.set(events);
                });
                CHOICES.with(|o| {
                    let _ = o.set(for_icon);
                });
                TASKBAR.set(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));
                // Top-level and hidden, so Explorer's TaskbarCreated broadcast reaches us.
                let hwnd = CreateWindowExW(
                    WS_EX_TOOLWINDOW,
                    class.as_ptr(),
                    null(),
                    WS_POPUP,
                    0,
                    0,
                    0,
                    0,
                    null_mut(),
                    null_mut(),
                    module,
                    null(),
                );
                if !hwnd.is_null() {
                    if ready.send(Ready::Window(hwnd as usize)).is_ok() {
                        let mut msg: MSG = zeroed();
                        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                            TranslateMessage(&msg);
                            DispatchMessageW(&msg);
                        }
                    }
                    remove(hwnd);
                    DestroyWindow(hwnd);
                }
                UnregisterClassW(class.as_ptr(), module);
                CloseHandle(mutex);
            }
        });
    let Ok(worker) = worker else {
        return Instance::Unavailable;
    };
    match result.recv_timeout(Duration::from_secs(5)) {
        Ok(Ready::Busy) | Err(RecvTimeoutError::Timeout) => Instance::Busy,
        Ok(Ready::Activated) => Instance::Activated,
        Ok(Ready::Window(hwnd)) => Instance::Primary(
            Bridge {
                hwnd,
                choices,
                thread: Some(worker),
            },
            input,
        ),
        Err(RecvTimeoutError::Disconnected) => Instance::Unavailable,
    }
}

fn send(action: Event) {
    OUTPUT.with(|out| {
        if let Some(tx) = out.get() {
            let _ = tx.unbounded_send(action);
        }
    });
}

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    // SAFETY: zero is a valid initial value for unused NOTIFYICONDATA fields.
    unsafe {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            ..zeroed()
        }
    }
}
fn place(hwnd: HWND) -> bool {
    if VISIBLE.get() {
        return true;
    }
    let mut info = data(hwnd);
    info.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE | NIF_SHOWTIP;
    info.uCallbackMessage = EVENT;
    let tip = wide("GameJetty");
    info.szTip[..tip.len()].copy_from_slice(&tip);
    // SAFETY: resource 1 is the shared application icon in app.rc. The shell
    // copies the data synchronously. A failed add must never hide the window.
    unsafe {
        info.hIcon = LoadImageW(
            GetModuleHandleW(null()),
            std::ptr::without_provenance::<u16>(1), // MAKEINTRESOURCEW(1)
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_SHARED,
        );
        if info.hIcon.is_null() || Shell_NotifyIconW(NIM_ADD, &info) == 0 {
            return false;
        }
        info.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        if Shell_NotifyIconW(NIM_SETVERSION, &info) == 0 {
            Shell_NotifyIconW(NIM_DELETE, &info);
            return false;
        }
    }
    VISIBLE.set(true);
    true
}
fn stop_timer(hwnd: HWND) {
    let timer = TICKET.get();
    if timer != 0 {
        // SAFETY: the tray thread owns this HWND and the timer.
        unsafe { KillTimer(hwnd, timer) };
    }
}
fn remove(hwnd: HWND) {
    stop_timer(hwnd);
    if VISIBLE.replace(false) {
        // SAFETY: remove only the icon owned by this hidden window.
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &data(hwnd));
        }
    }
}
fn shortcut(command: i32) -> Option<Event> {
    match command {
        1 => Some(Event::Restore),
        2 => Some(Event::Exit),
        3 => Some(Event::Recent),
        4 => Some(Event::Favorites),
        5 => Some(Event::Downloads),
        6 => Some(Event::Accounts),
        7 if ALLOW_STEAM.get() => Some(Event::Steam),
        8 => Some(Event::Settings),
        _ => None,
    }
}
#[derive(Clone, Default)]
pub(crate) struct Shortcuts {
    pub(crate) recent: Vec<(String, Event)>,
    pub(crate) favorites: Vec<(String, Event)>,
    pub(crate) accounts: Vec<(String, Event)>,
}
type SharedMenu = std::sync::Arc<std::sync::Mutex<Shortcuts>>;
fn menu_label(value: &str) -> String {
    let mut chars = value.chars().filter(|&ch| crate::i18n::label_char(ch));
    let mut name = chars
        .by_ref()
        .take(62)
        .collect::<String>()
        .replace('&', "&&");
    if chars.next().is_some() {
        name.push('…')
    }
    if name.trim().is_empty() {
        return "(…)".to_owned();
    }
    name
}
const FIRST_DYNAMIC: usize = 64;
fn selected(command: i32, actions: &[Event]) -> Option<Event> {
    shortcut(command).or_else(|| {
        let slot = usize::try_from(command).ok()?.checked_sub(FIRST_DYNAMIC)?;
        actions.get(slot).copied()
    })
}
/// The parent owns attached popups. Drop unattached handles if building a branch fails.
fn branch(
    parent: HMENU,
    caption: &str,
    entries: &[(String, Event)],
    more: (&str, usize),
    actions: &mut Vec<Event>,
) {
    // SAFETY: this helper is used only while composing our own Win32 menu on the icon thread.
    unsafe {
        let child = if entries.is_empty() {
            null_mut()
        } else {
            CreatePopupMenu()
        };
        if child.is_null() {
            AppendMenuW(parent, MF_STRING, more.1, wide(caption).as_ptr());
            return;
        }
        let start = actions.len();
        for (text, action) in entries {
            if AppendMenuW(
                child,
                MF_STRING,
                FIRST_DYNAMIC + actions.len(),
                wide(&menu_label(text)).as_ptr(),
            ) != 0
            {
                actions.push(*action);
            }
        }
        AppendMenuW(child, MF_SEPARATOR, 0, null());
        AppendMenuW(child, MF_STRING, more.1, wide(more.0).as_ptr());
        if AppendMenuW(parent, MF_POPUP, child as usize, wide(caption).as_ptr()) == 0 {
            actions.truncate(start);
            DestroyMenu(child);
            AppendMenuW(parent, MF_STRING, more.1, wide(caption).as_ptr());
        }
    }
}

fn menu(hwnd: HWND, wp: WPARAM) {
    let mut point = POINT {
        x: wp as i16 as i32,
        y: (wp >> 16) as i16 as i32,
    };
    // SAFETY: no menu handles escape this call. TPM_RETURNCMD delivers the
    // selection locally, not through an externally supplied WM_COMMAND.
    unsafe {
        if point.x == -1 && point.y == -1 {
            GetCursorPos(&mut point);
        }
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        AppendMenuW(
            menu,
            MF_STRING,
            1,
            wide(crate::tr!("Открыть GameJetty", "Open GameJetty")).as_ptr(),
        );
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        let shortcuts = CHOICES.with(|slot| {
            slot.get()
                .and_then(|store| store.lock().ok().map(|value| value.clone()))
                .unwrap_or_default()
        });
        let mut actions = Vec::new();
        branch(
            menu,
            crate::tr!("Недавние игры", "Recent games"),
            &shortcuts.recent,
            (
                crate::tr!("Карточка последней игры", "Most recent game details"),
                3,
            ),
            &mut actions,
        );
        branch(
            menu,
            crate::tr!("Избранное", "Favorites"),
            &shortcuts.favorites,
            (crate::tr!("Всё избранное", "All favorites"), 4),
            &mut actions,
        );
        AppendMenuW(
            menu,
            MF_STRING,
            5,
            wide(crate::tr!("Загрузки", "Downloads")).as_ptr(),
        );
        let accounts = crate::tr!("Аккаунты", "Accounts");
        let switch = if shortcuts.accounts.is_empty() {
            accounts
        } else {
            crate::tr!("Сменить аккаунт", "Switch account")
        };
        branch(
            menu,
            switch,
            &shortcuts.accounts,
            (accounts, 6),
            &mut actions,
        );
        AppendMenuW(
            menu,
            MF_STRING,
            8,
            wide(crate::tr!("Настройки", "Settings")).as_ptr(),
        );

        if ALLOW_STEAM.get() {
            AppendMenuW(
                menu,
                MF_STRING,
                7,
                wide(crate::tr!("Открыть Steam", "Open Steam")).as_ptr(),
            );
        }
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(
            menu,
            MF_STRING,
            2,
            wide(crate::tr!("Выйти", "Quit")).as_ptr(),
        );
        SetForegroundWindow(hwnd);
        let command = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            point.x,
            point.y,
            0,
            hwnd,
            null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        if let Some(action) = selected(command, &actions) {
            send(action)
        }
    }
}

unsafe extern "system" fn callback(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        STEAM_ON => ALLOW_STEAM.set(wp != 0),
        PLACE => {
            stop_timer(hwnd);
            TICKET.set(wp);
            if !place(hwnd) {
                return 0;
            }
            // SAFETY: the private tray window receives WM_TIMER on this pump.
            // No callbacks, extra threads or periodic work once the window is gone.
            if wp != 0 && unsafe { SetTimer(hwnd, wp, 4000, None) } != 0 {
                return 2;
            }
            return 1;
        }
        WM_TIMER if wp != 0 && wp == TICKET.get() => {
            stop_timer(hwnd);
            send(Event::ReleaseWindow(wp));
        }
        REMOVE if wp == TICKET.get() => remove(hwnd),
        WAKE => send(Event::Restore),
        EVENT if VISIBLE.get() && (lp as u32 >> 16) == 1 => match lp as u32 & 0xffff {
            NIN_SELECT | NIN_KEYSELECT => send(Event::Restore),
            WM_CONTEXTMENU => menu(hwnd, wp),
            _ => {}
        },
        m if m != 0 && m == TASKBAR.get() => {
            if VISIBLE.replace(false) && !place(hwnd) {
                send(Event::Restore);
            }
        }
        // SAFETY: terminates this private pump only. The owner joins the thread.
        END => unsafe {
            PostQuitMessage(0);
        },
        WM_CLOSE => send(Event::Restore),
        // SAFETY: all original arguments are provided by the system.
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Foundation::RECT;

    #[test]
    fn writers_share_the_data_key_but_read_only_modes_are_isolated() {
        let installed = Some(Path::new(r"C:\Programs\GameJetty.exe"));
        let portable = Some(Path::new(r"D:\Portable\GameJetty.exe"));
        let data = Some(Path::new(r"C:\Local\Data"));
        let normal = key_for(data, installed, &[]);
        assert_eq!(
            normal,
            key_for(Some(Path::new("c:/local/data/")), portable, &[])
        );
        assert_ne!(
            normal,
            key_for(Some(Path::new(r"C:\Other")), installed, &[])
        );
        for flag in [
            "--welcome",
            "--measure",
            "--games=300",
            "--games=1000",
            "--downloads",
        ] {
            assert_eq!(normal, key_for(data, portable, &[flag.into()]));
        }
        let inspect = key_for(data, installed, &["--inspect-library".into()]);
        let demo = key_for(data, installed, &["--demo".into()]);
        assert_ne!(normal, inspect);
        assert_ne!(normal, demo);
        assert_ne!(demo, inspect);
        assert_ne!(
            demo,
            key_for(data, installed, &["--demo".into(), "--games=300".into()])
        );
        assert_ne!(
            key_for(data, installed, &["--demo".into(), "--games=300".into()]),
            key_for(
                data,
                installed,
                &["--demo".into(), "--games=300".into(), "--measure".into()]
            )
        );
    }

    #[test]
    fn occupied_mutex_without_window_still_stops_the_second_writer() {
        let name = format!("GameJetty.Test.NoWindow.{}", std::process::id());
        let lock = wide(&format!("Local\\{name}"));
        // SAFETY: this test owns a process-specific mutex with no associated HWND.
        let mutex = unsafe { CreateMutexW(null(), 0, lock.as_ptr()) };
        assert!(!mutex.is_null());
        let second = connect_with_key(name);
        // SAFETY: only the handle returned above is closed here.
        unsafe { CloseHandle(mutex) };
        assert!(matches!(second, Instance::Busy));
    }

    #[test]
    fn tray_commands_include_only_explicit_actions() {
        assert_eq!(shortcut(0), None);
        assert_eq!(shortcut(3), Some(Event::Recent));
        assert_eq!(shortcut(4), Some(Event::Favorites));
        assert_eq!(shortcut(7), None);
        ALLOW_STEAM.set(true);
        assert_eq!(shortcut(7), Some(Event::Steam));
        ALLOW_STEAM.set(false);
        assert_eq!(shortcut(8), Some(Event::Settings));
        assert_eq!(shortcut(9), None);
    }
    #[test]
    fn dynamic_commands_use_the_exact_menu_snapshot() {
        let mut actions = vec![];
        assert_eq!(menu_label("A&B\tC\n\u{202e}"), "A&&BC");
        assert_eq!(menu_label(" \r"), "(…)");
        assert_eq!(menu_label(&"z".repeat(80)).chars().count(), 63);
        // SAFETY: this test creates a private menu, never shows it and destroys its own handles.
        unsafe {
            let parent = CreatePopupMenu();
            assert!(!parent.is_null());
            let games = vec![
                ("First".into(), Event::Game(111, Some(12))),
                ("Second".into(), Event::Game(222, None)),
            ];
            branch(parent, "Recent", &games, ("More", 3), &mut actions);
            branch(
                parent,
                "Accounts",
                &[("Name".into(), Event::Profile(70))],
                ("More", 6),
                &mut actions,
            );
            branch(parent, "Favorites", &[], ("More", 4), &mut actions);
            assert_eq!(GetMenuItemCount(parent), 3);
            let sub = GetSubMenu(parent, 0);
            assert!(!sub.is_null());
            assert_eq!(GetMenuItemCount(sub), 4);
            for (i, entry) in games.iter().enumerate() {
                assert_eq!(
                    selected(GetMenuItemID(sub, i as i32) as i32, &actions),
                    Some(entry.1)
                );
            }
            assert_eq!(
                selected(GetMenuItemID(sub, 3) as i32, &actions),
                Some(Event::Recent)
            );
            assert_eq!(
                selected(GetMenuItemID(GetSubMenu(parent, 1), 0) as i32, &actions),
                Some(Event::Profile(70))
            );
            assert_eq!(
                selected(GetMenuItemID(parent, 2) as i32, &actions),
                Some(Event::Favorites)
            );
            assert_eq!(selected(-1, &actions), None);
            assert_eq!(selected(FIRST_DYNAMIC as i32 + 3, &actions), None);
            assert_ne!(DestroyMenu(parent), 0);
        }
    }
    fn registered(bridge: &Bridge) -> bool {
        // SAFETY: this test queries only our own hidden window and icon.
        unsafe {
            let item = NOTIFYICONIDENTIFIER {
                cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
                hWnd: bridge.hwnd as HWND,
                uID: 1,
                ..zeroed()
            };
            let mut rect: RECT = zeroed();
            Shell_NotifyIconGetRect(&item, &mut rect) >= 0
        }
    }

    fn expect_icon(bridge: &Bridge, expected: bool) {
        for _ in 0..50 {
            if registered(bridge) == expected {
                return;
            }
            thread::sleep(Duration::from_millis(30));
        }
        assert_eq!(registered(bridge), expected);
    }

    #[test]
    #[ignore = "requires the Windows desktop and notification area"]
    fn native_tray_roundtrip() {
        let Instance::Primary(bridge, mut events) = connect() else {
            panic!("test notification window not created");
        };
        expect_icon(&bridge, false);
        assert!(bridge.place());
        expect_icon(&bridge, true);
        assert!(bridge.place());
        let notify = |id: u32, kind: u32| {
            // SAFETY: synchronous test notification for the Rust test's own HWND.
            unsafe { SendMessageW(bridge.hwnd as HWND, EVENT, 0, (id << 16 | kind) as LPARAM) };
        };
        notify(2, NIN_SELECT);
        assert!(events.try_recv().is_err());
        for selection in [NIN_SELECT, NIN_KEYSELECT] {
            notify(1, selection);
            assert_eq!(events.try_recv().ok(), Some(Event::Restore));
        }
        assert!(matches!(connect(), Instance::Activated));
        for _ in 0..50 {
            if events.try_recv().ok() == Some(Event::Restore) {
                assert_eq!(bridge.park(73), Placement::Timed);
                bridge.remove(72);
                // SAFETY: test only our tray HWND. An earlier ticket cannot expire this one.
                unsafe {
                    SendMessageW(bridge.hwnd as HWND, WM_TIMER, 72, 0);
                    SendMessageW(bridge.hwnd as HWND, WM_TIMER, 73, 0);
                }
                assert_eq!(events.try_recv().ok(), Some(Event::ReleaseWindow(73)));
                expect_icon(&bridge, true);
                bridge.remove(73);
                expect_icon(&bridge, false);
                notify(1, NIN_SELECT);
                assert!(events.try_recv().is_err());
                return;
            }
            thread::sleep(Duration::from_millis(25));
        }
        panic!("missing restore action from duplicate launch");
    }
}
