//! Launch, install and uninstall requests go to the installed Steam client.
//! Steam owns the installation dialogs and all changes to game files.
//! Switching and submitting the AppID are separate, cancellable steps.
#[path = "autosync.rs"]
pub(crate) mod autosync;
#[path = "tray.rs"]
pub(crate) mod tray;
use crate::{App, Msg, Panel, activity, settings::HideSteam, steam, transfers};
use iced::Task;
use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use winreg::{
    RegKey,
    enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE},
};
type Result<T> = std::result::Result<T, &'static str>;
const FAILED: &str = "Не удалось открыть Steam. Запустите клиент вручную и повторите.";
const BUSY: &str = "В Steam запущена игра или программа. Завершите её и повторите переключение.";
const TRANSFER_BUSY: &str = "Steam занят. Проверьте раздел «Загрузки» и дождитесь завершения операции перед сменой аккаунта.";
const TRANSFER_UNKNOWN: &str =
    "Не удалось проверить загрузки Steam. Проверьте папки библиотек или смените аккаунт вручную.";
const CHANGED: &str =
    "В Steam открыт другой аккаунт. Действие отменено. Проверьте выбранный профиль.";
const NO_ACCESS: &str =
    "Установка или доступ больше не подтверждены. Обновите библиотеку и проверьте аккаунт.";
pub(crate) const CANCELLED: &str = "Запуск отменён.";
const SIGN_IN: &str =
    "Не удалось подтвердить вход. Войдите в выбранный профиль в Steam и попробуйте снова.";
const PATH_MISMATCH: &str = "Путь к работающему Steam отличается от найденной установки.";

// Keep existing failure codes stable and translate them when rendered.
pub(crate) fn message(error: &'static str) -> &'static str {
    match error {
        FAILED => crate::tr!(
            FAILED,
            "Couldn’t open Steam. Start Steam manually and try again."
        ),
        BUSY => crate::tr!(
            BUSY,
            "A game or app is running in Steam. Close it before switching accounts."
        ),
        TRANSFER_BUSY => crate::tr!(
            TRANSFER_BUSY,
            "Steam is busy. Check Downloads and wait for the operation to finish before switching accounts."
        ),
        TRANSFER_UNKNOWN => crate::tr!(
            TRANSFER_UNKNOWN,
            "Couldn’t check Steam downloads. Check your library folders or switch accounts manually."
        ),
        CHANGED => crate::tr!(
            CHANGED,
            "Steam is signed in to a different account. Action cancelled. Check your selected account."
        ),
        NO_ACCESS => crate::tr!(
            NO_ACCESS,
            "Installation or access could no longer be confirmed. Refresh your library and check the account."
        ),
        CANCELLED => crate::tr!(CANCELLED, "Launch cancelled."),
        SIGN_IN => crate::tr!(
            SIGN_IN,
            "Couldn’t verify sign-in. Sign in to the selected Steam account and try again."
        ),
        PATH_MISMATCH => crate::tr!(
            PATH_MISMATCH,
            "Steam is running from a different location than the detected installation."
        ),
        _ => error,
    }
}

const OPEN: u8 = 0;
const CANCEL: u8 = 1;
const SUBMITTED: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Change,
    Play,
    Install,
    Uninstall,
}

impl Action {
    pub(crate) fn hide_event(self) -> HideSteam {
        match self {
            Self::Change => HideSteam::Switch,
            Self::Play => HideSteam::Launch,
            Self::Install => HideSteam::Install,
            Self::Uninstall => HideSteam::Uninstall,
        }
    }
    fn allowed(self, installed: bool, access: impl FnOnce() -> bool) -> bool {
        match self {
            Self::Change => false,
            Self::Play => installed && access(),
            Self::Install => !installed && access(),
            // Removing local files is independent of which account owns the game.
            Self::Uninstall => installed,
        }
    }

    fn needs_confirmation(self, active: Option<u64>, selected: u64) -> bool {
        self == Self::Uninstall || active != Some(selected)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Phase {
    Confirm,
    Switching,
    Cancelling,
    Waiting,
    Checking,
    Sent,
    Started,
    Failed(&'static str),
}
impl Phase {
    pub fn finished(self) -> bool {
        matches!(self, Self::Started | Self::Failed(_))
    }
}
pub(crate) struct Launch {
    pub action: Action,
    pub quick: bool,
    app: u32,
    pub index: usize,
    pub user: u64,
    pub original: Option<u64>,
    pub phase: Phase,
    pub(crate) gate: Arc<AtomicU8>,
}
impl Drop for Launch {
    fn drop(&mut self) {
        let _ = self
            .gate
            .compare_exchange(OPEN, CANCEL, Ordering::SeqCst, Ordering::SeqCst);
    }
}

#[derive(Clone)]
struct Request {
    action: Action,
    user: u64,
    original: Option<u64>,
    app: u32,
    tray: bool,
    switch_tray: bool,
    quick: bool,
    gate: Arc<AtomicU8>,
}
impl Request {
    fn check(&self) -> Result<()> {
        if self.gate.load(Ordering::SeqCst) == CANCEL {
            Err(CANCELLED)
        } else {
            Ok(())
        }
    }
    fn claim(&self) -> Result<()> {
        self.gate
            .compare_exchange(OPEN, SUBMITTED, Ordering::SeqCst, Ordering::SeqCst)
            .map(|_| ())
            .map_err(|_| CANCELLED)
    }
}

fn current(root: &Path) -> Result<Option<u64>> {
    match steam::running() {
        Some((id, path))
            if path
                .as_os_str()
                .eq_ignore_ascii_case(root.join("steam.exe").as_os_str()) =>
        {
            Ok(Some(id))
        }
        Some(_) => Err(PATH_MISMATCH),
        None => Ok(None),
    }
}
fn client_root() -> Result<PathBuf> {
    steam::root()
        .filter(|r| r.join("steam.exe").is_file())
        .ok_or(FAILED)
}
fn checked_root(req: &Request) -> Result<PathBuf> {
    let root = client_root()?;
    if !req.action.allowed(steam::is_installed(&root, req.app), || {
        steam::has_access(&root, req.user, req.app)
    }) {
        return Err(NO_ACCESS);
    }
    Ok(root)
}
fn steam_command(root: &Path) -> Command {
    let mut cmd = crate::client_process(&root.join("steam.exe"));
    cmd.current_dir(root);
    cmd
}
fn client_command(root: &Path, tray: bool, remembered: bool) -> Command {
    let mut cmd = steam_command(root);
    if tray && remembered {
        cmd.arg("-silent");
    }
    cmd
}
fn game_command(root: &Path, tray: bool, app: u32) -> Command {
    let mut cmd = client_command(root, tray, true);
    cmd.arg("-applaunch").arg(app.to_string());
    cmd
}
fn action_command(root: &Path, action: Action, tray: bool, quick: bool, app: u32) -> Command {
    if quick && matches!(action, Action::Install | Action::Uninstall) {
        // Only a fixed command and the numeric AppID. Steam chooses its library
        // and owns the transfer. Never retry a destructive command implicitly.
        let mut cmd = client_command(root, tray, true);
        let verb = if action == Action::Install {
            "+app_install"
        } else {
            "+app_uninstall"
        };
        cmd.arg(verb).arg(app.to_string());
        return cmd;
    }
    // Keep storage dialogs visible even when launches normally use the tray.
    // Pass a single fixed-scheme URI as an argument, without invoking a shell.
    let uri = match action {
        // Change never reaches dispatch. Even a malformed request cannot install or launch.
        Action::Change => return steam_command(root),
        Action::Play => return game_command(root, tray, app),
        Action::Install => format!("steam://install/{app}"),
        Action::Uninstall => format!("steam://uninstall/{app}"),
    };
    let mut cmd = steam_command(root);
    cmd.arg(uri);
    cmd
}

pub(crate) fn open_client() -> Result<()> {
    let root = client_root()?;
    let _ = current(&root)?;
    steam_command(&root).spawn().map(|_| ()).map_err(|_| FAILED)
}
pub(crate) fn open_downloads() -> Result<()> {
    let root = client_root()?;
    let _ = current(&root)?;
    steam_command(&root)
        .arg("steam://open/downloads")
        .spawn()
        .map(|_| ())
        .map_err(|_| FAILED)
}
fn action_before_switch(
    original: Option<u64>,
    active: Option<u64>,
    target: u64,
    running: bool,
    busy: bool,
) -> Result<Switch> {
    if active == Some(target) {
        return Ok(Switch::Wait);
    }
    if active.is_some() && active != original {
        return Err(CHANGED);
    }
    if running && active.is_none() {
        return Ok(Switch::Wait);
    }
    if busy {
        return Err(BUSY);
    }
    if running {
        Ok(Switch::Restart)
    } else {
        Ok(Switch::Start)
    }
}
#[derive(Debug, PartialEq)]
enum Switch {
    Restart,
    Start,
    Wait,
}

// Use the current user's remembered Steam account selector. Do not edit
// loginusers.vdf, RememberPassword, launch options, saved games, or tokens.
fn start_client(root: &Path, selector: Option<&str>, tray: bool) -> Result<()> {
    if activity::client_running()? {
        return Err(CHANGED);
    }
    let mut cmd = client_command(root, tray, selector.is_some());
    let Some(name) = selector else {
        return cmd.spawn().map(|_| ()).map_err(|_| FAILED);
    };
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(r"Software\Valve\Steam", KEY_READ | KEY_SET_VALUE)
        .map_err(|_| SIGN_IN)?;
    let previous: Option<String> = match key.get_value("AutoLoginUser") {
        Ok(value) => Some(value),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return Err(SIGN_IN),
    };
    key.set_value("AutoLoginUser", &name).map_err(|_| SIGN_IN)?;
    if cmd.spawn().is_err() {
        if let Some(old) = previous {
            let _ = key.set_value("AutoLoginUser", &old);
        } else {
            let _ = key.delete_value("AutoLoginUser");
        }
        return Err(FAILED);
    }
    Ok(())
}
// The background monitor may be idle when Steam starts a download externally.
// Refresh from disk only on the worker that is about to restart the client.
fn check_transfers(root: &Path) -> Result<()> {
    let mut info = steam::Info::default();
    let mut monitor = transfers::Monitor::default();
    monitor.poll(&steam::folders(root, &mut info));
    if transfers::active(&monitor.items) {
        return Err(TRANSFER_BUSY);
    }
    if info.problems != 0 || !monitor.fully_read() {
        return Err(TRANSFER_UNKNOWN);
    }
    Ok(())
}

fn switch(req: &Request) -> Result<Phase> {
    switch_checked(req, false, None)
}

fn switch_checked(req: &Request, require_source: bool, stop: Option<&AtomicBool>) -> Result<Phase> {
    let root = if req.action == Action::Change {
        client_root()?
    } else {
        checked_root(req)?
    };
    let running = activity::client_running()?;
    let selector = steam::saved_selector(&root, req.user);
    let active = current(&root)?;
    if require_source
        && (!running || active.is_none() || active != req.original || selector.is_none())
    {
        return Err(CHANGED);
    }
    let action = action_before_switch(
        req.original,
        active,
        req.user,
        running,
        running && activity::busy()?,
    )?;
    req.check()?;
    match action {
        Switch::Wait => return Ok(Phase::Waiting),
        Switch::Restart => {
            if selector.is_none() {
                return Ok(Phase::Waiting);
            }
            check_transfers(&root)?;
            if activity::busy()? {
                return Err(BUSY);
            }
            if current(&root)? != req.original || req.original.is_none() {
                return Err(CHANGED);
            }
            if stop.is_some_and(|c| c.load(Ordering::Acquire)) {
                return Err(CANCELLED);
            }
            req.check()?;
            steam_command(&root)
                .arg("-shutdown")
                .spawn()
                .map_err(|_| FAILED)?;
            let deadline = Instant::now() + Duration::from_secs(30);
            while activity::client_running()? {
                if Instant::now() >= deadline {
                    return Err(crate::tr!(
                        "Steam не завершил работу за 30 секунд. Проверьте окно клиента. Принудительное закрытие отключено.",
                        "Steam didn’t close within 30 seconds. Check the Steam window. GameJetty won’t force it to close."
                    ));
                }
                thread::sleep(Duration::from_millis(300));
            }
            // If shutdown is already in progress, cancelling starts Steam normally.
            if req.check().is_err() {
                start_client(&root, None, false)?;
                return Err(CANCELLED);
            }
        }
        Switch::Start => req.check()?,
    }
    // After shutdown, even a late cancellation must not leave Steam closed.
    start_client(&root, selector.as_deref(), req.switch_tray)?;
    Ok(Phase::Waiting)
}

// A stale ActiveUser alone is not evidence that a session is ready.
fn wait_for_session(req: &Request) -> Result<Phase> {
    wait_for_stable_session(req, 4, None)
}
fn wait_for_stable_session(
    req: &Request,
    required: u8,
    stop: Option<&AtomicBool>,
) -> Result<Phase> {
    let root = steam::root().ok_or(FAILED)?;
    let started = Instant::now();
    let mut matches = 0;
    let mut stopping = None;
    while started.elapsed() < Duration::from_secs(100) {
        req.check()?;
        // A restart may have already happened. Allow a short grace period to
        // identify the target so the batch can safely restore the source.
        if stop.is_some_and(|c| c.load(Ordering::Acquire))
            && stopping.get_or_insert_with(Instant::now).elapsed() >= Duration::from_secs(12)
        {
            return Err(SIGN_IN);
        }
        match current(&root)? {
            Some(id) if id == req.user => {
                matches += 1;
                if matches >= required {
                    req.check()?;
                    if req.switch_tray {
                        tray::minimize(&root, req.user);
                    }
                    return Ok(Phase::Checking);
                }
            }
            _ => matches = 0,
        }
        thread::sleep(Duration::from_millis(450))
    }
    Err(SIGN_IN)
}

fn dispatch(
    req: &Request,
    active: Option<u64>,
    send: impl FnOnce(u32) -> Result<()>,
) -> Result<Phase> {
    if req.action == Action::Change {
        return Err(NO_ACCESS);
    }
    if req.action == Action::Uninstall && req.quick && (active.is_none() || req.original != active)
    {
        return Err(CHANGED);
    }
    if req.action != Action::Uninstall && active != Some(req.user) {
        return Err(CHANGED);
    }
    req.claim()?;
    send(req.app)?;
    Ok(Phase::Sent)
}
fn submit(req: &Request) -> Result<Phase> {
    req.check()?;
    let root = checked_root(req)?;
    if activity::launched(req.app) {
        return Err(match req.action {
            Action::Uninstall => crate::tr!(
                "Сначала закройте игру или программу, затем повторите удаление.",
                "Close the game or app before trying to uninstall it again."
            ),
            _ => crate::tr!(
                "Это приложение уже запущено в Steam.",
                "This app is already running in Steam."
            ),
        });
    }
    dispatch(req, current(&root)?, |app| {
        action_command(&root, req.action, req.tray, req.quick, app)
            .spawn()
            .map(|_| ())
            .map_err(|_| FAILED)
    })
}
fn verify(req: &Request) -> Result<Phase> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(18) {
        if steam::active_user() != Some(req.user) {
            return Err(crate::tr!(
                "После отправки команды профиль Steam изменился. Проверьте клиент.",
                "The Steam account changed after the request was sent. Check Steam."
            ));
        }
        if activity::launched(req.app) {
            return Ok(Phase::Started);
        }
        thread::sleep(Duration::from_millis(450))
    }
    Err(crate::tr!(
        "Команда отправлена. Steam ещё не подтвердил запуск. Проверьте обновления, доступ к семейной копии и диалоги Steam.",
        "Steam hasn’t confirmed the launch yet. Check for updates, available family copies and prompts in Steam."
    ))
}
impl App {
    pub(crate) fn hide_at_startup(&self) -> Task<Msg> {
        let login = self.desktop.at_login;
        if self.local_only()
            || self.local.is_none()
            || matches!(self.panel, Panel::Welcome(_))
            || !self.prefs.hides(if login {
                HideSteam::Login
            } else {
                HideSteam::Open
            })
        {
            return Task::none();
        }
        Task::future(tray::at_start(login)).discard()
    }
    pub(crate) fn keep_steam_open(&mut self) {
        self.downloads.exit_watch = None;
        tray::cancel();
        for pending in self.downloads.waiting.values_mut() {
            pending.tray_user = None;
        }
    }

    pub(crate) fn tray_after(&self, user: Option<u64>) -> Task<Msg> {
        if self.prefs.steam_tray
            && !matches!(self.panel, crate::Panel::Welcome(_))
            && !self.local_only()
            && self.local.is_some()
            && self.downloads.waiting.values().all(|p| p.quick)
            && self
                .launch
                .as_ref()
                .is_none_or(|l| l.phase == Phase::Started)
            && let Some(id) = user.filter(|id| *id != 0)
        {
            return Task::future(tray::after_action(id)).discard();
        }
        Task::none()
    }

    pub(crate) fn quick_action(&self, action: Action, index: usize) -> bool {
        self.prefs.quick_storage
            && self.local.as_ref().is_some_and(|local| match action {
                Action::Change | Action::Play => false,
                // Leave volume selection to Steam if there is any ambiguity.
                Action::Install => local.info.folders.len() == 1 && local.info.problems == 0,
                Action::Uninstall => {
                    local.info.active.is_some() && self.db.games[index].paths.len() == 1
                }
            })
    }

    fn permitted(&self, l: &Launch) -> bool {
        if l.action == Action::Change {
            return self.can_switch_to(l.user);
        }
        self.local
            .as_ref()
            .is_some_and(|l| !l.scanning && !l.importing && !l.stale)
            && !self.downloads.busy(l.app)
            && self.db.games.get(l.index).is_some_and(|g| {
                !g.external
                    && g.id == l.app
                    && self.db.visible(l.index)
                    && l.action.allowed(g.installed, || {
                        self.launch_users(l.index).iter().any(|u| u.0 == l.user)
                    })
            })
    }
    fn can_switch_to(&self, user: u64) -> bool {
        !self.local_only()
            && !self.prefs.hidden.contains(&user)
            && user != 0
            && self.local.as_ref().is_some_and(|l| {
                !l.scanning
                    && !l.importing
                    && !l.stale
                    && l.info.found
                    && l.info.profiles.iter().any(|p| p.id == user)
            })
    }
    pub(crate) fn begin_switch(&mut self, user: u64) -> Task<Msg> {
        if self.panel != Panel::Steam || self.launch.is_some() || !self.can_switch_to(user) {
            return Task::none();
        }
        let original = self.local.as_ref().and_then(|l| l.info.active);
        if original == Some(user) {
            return Task::none();
        }
        self.sync.stop_refresh();
        self.keep_steam_open();
        self.panel = Panel::Launch;
        self.launch = Some(Launch {
            action: Action::Change,
            quick: false,
            app: 0,
            index: 0,
            user,
            original,
            phase: Phase::Confirm,
            gate: Arc::new(AtomicU8::new(OPEN)),
        });
        Task::none()
    }
    pub(crate) fn begin_play(&mut self, app: u32, user: u64) -> Task<Msg> {
        self.begin_action(Action::Play, app, user)
    }
    pub(crate) fn begin_install(&mut self, app: u32, user: u64) -> Task<Msg> {
        self.begin_action(Action::Install, app, user)
    }
    pub(crate) fn begin_uninstall(&mut self, app: u32) -> Task<Msg> {
        self.begin_action(Action::Uninstall, app, 0)
    }
    fn begin_action(&mut self, action: Action, app: u32, user: u64) -> Task<Msg> {
        if self.local.is_none() || self.launch.is_some() || app == 0 {
            return Task::none();
        }
        // Bind the click to what was displayed, even if a refresh reordered the library.
        let Some(i) = self.db.games.iter().position(|g| g.id == app) else {
            return Task::none();
        };
        if self.db.games[i].external {
            return Task::none();
        }
        if action != Action::Uninstall && self.selected_user(i) != Some(user) {
            self.panel = Panel::Details(i);
            return Task::none();
        }
        if action != Action::Uninstall {
            self.one_choice = None;
        }
        let original = self.local.as_ref().and_then(|l| l.info.active);
        self.sync.stop_refresh();
        tray::cancel();
        self.panel = Panel::Launch;
        let launch = Launch {
            action,
            quick: self.quick_action(action, i),
            app,
            index: i,
            user,
            original,
            phase: Phase::Confirm,
            gate: Arc::new(AtomicU8::new(OPEN)),
        };
        let permitted = self.permitted(&launch);
        self.launch = Some(launch);
        if !permitted {
            return self.next_phase(Phase::Failed(NO_ACCESS));
        }
        if action.needs_confirmation(original, user) {
            Task::none()
        } else {
            self.next_phase(Phase::Checking)
        }
    }
    pub(crate) fn confirm_play(&mut self) -> Task<Msg> {
        if let Some(l) = self.launch.as_ref()
            && l.phase == Phase::Confirm
        {
            self.next_phase(if l.action == Action::Uninstall {
                Phase::Checking
            } else {
                Phase::Switching
            })
        } else {
            Task::none()
        }
    }
    pub(crate) fn dismiss_started(&mut self, gate: &Arc<AtomicU8>) -> Task<Msg> {
        if self.panel == Panel::Launch
            && self
                .launch
                .as_ref()
                .is_some_and(|l| l.phase == Phase::Started && Arc::ptr_eq(&l.gate, gate))
        {
            let changed = self
                .launch
                .as_ref()
                .is_some_and(|l| l.action == Action::Change);
            let refresh = self.cancel_play();
            if self.window.is_none() {
                self.refresh_tray()
            }
            if changed {
                return refresh;
            }
            return Task::batch([refresh, self.park(crate::desktop::Reason::Game)]);
        }
        Task::none()
    }
    pub(crate) fn cancel_play(&mut self) -> Task<Msg> {
        if let Some(l) = self.launch.as_mut() {
            let claimed = l
                .gate
                .compare_exchange(OPEN, CANCEL, Ordering::SeqCst, Ordering::SeqCst);
            // Don't lose a submitted storage request between spawn and its receipt.
            if claimed == Err(SUBMITTED) && l.action != Action::Play && l.phase == Phase::Checking {
                return Task::none();
            }
            if matches!(l.phase, Phase::Switching | Phase::Cancelling) {
                l.phase = Phase::Cancelling;
                return Task::none();
            }
        }
        let changed = self
            .launch
            .as_ref()
            .is_some_and(|l| l.action == Action::Change);
        self.launch = None;
        self.panel = if changed { Panel::Steam } else { Panel::Closed };
        self.update(Msg::Recheck)
    }
    pub(crate) fn next_phase(&mut self, phase: Phase) -> Task<Msg> {
        let Some(l) = self.launch.as_ref() else {
            return Task::none();
        };
        if l.phase == Phase::Cancelling {
            self.launch = None;
            self.panel = Panel::Closed;
            return self.update(Msg::Recheck);
        }
        let phase = if matches!(phase, Phase::Switching | Phase::Checking) && !self.permitted(l) {
            Phase::Failed(NO_ACCESS)
        } else if phase == Phase::Switching
            && l.original.is_some_and(|id| id != l.user)
            && (!self.downloads.waiting.is_empty() || transfers::active(&self.downloads.items))
        {
            // A submitted storage command can precede its first manifest update.
            Phase::Failed(TRANSFER_BUSY)
        } else {
            phase
        };
        let l = self.launch.as_mut().unwrap();
        // A standalone switch ends as soon as the session is verified. It
        // never enters submit(), no AppID or game installation is required.
        let phase = match (l.action, phase) {
            (Action::Change, Phase::Checking) => Phase::Started,
            (Action::Change, Phase::Sent) => Phase::Failed(NO_ACCESS),
            _ => phase,
        };
        l.phase = phase;
        if phase == Phase::Sent {
            if l.action != Action::Uninstall
                && let Some(local) = self.local.as_mut()
            {
                local.info.active = Some(l.user);
            }
            if l.action != Action::Play {
                // Submission alone is not success. Wait for a manifest change
                // in either mode, even if Steam did not show a dialog.
                let user = if l.action == Action::Uninstall {
                    l.original
                } else {
                    Some(l.user)
                };
                let (app, action, quick) = (l.app, l.action, l.quick);
                self.launch = None;
                self.panel = Panel::Closed;
                self.storage_sent(app, action, quick, user);
                return self.update(Msg::Recheck);
            }
        }
        if phase == Phase::Started {
            if l.action == Action::Change
                && let Some(local) = self.local.as_mut()
            {
                local.info.active = Some(l.user);
                local.notice = None;
            }
            if l.action == Action::Play {
                self.db.record_launch(l.app);
                self.downloads.exit_watch = self
                    .prefs
                    .hides(HideSteam::Exit)
                    .then(|| crate::downloads::ExitWatch::new(l.app, l.user));
            }
            let gate = l.gate.clone();
            let user = l.user;
            // A standalone switch already applied its one-shot tray preference in wait_for_session.
            let hide = l.action == Action::Play && self.prefs.hides(HideSteam::Launch);
            if l.action == Action::Play {
                let id = l.app;
                self.remember_launch(id, Some(user));
            }
            return Task::batch([
                self.tray_after(hide.then_some(user)),
                self.update(Msg::Recheck),
                Task::perform(
                    async {
                        thread::sleep(Duration::from_millis(1500));
                    },
                    move |_| Msg::DismissStarted(gate.clone()),
                ),
            ]);
        }
        if phase.finished() {
            let check = self.update(Msg::Recheck);
            if self.window.is_none() && matches!(phase, Phase::Failed(_)) {
                return Task::batch([
                    check,
                    self.native_event(crate::notification::Event::Restore),
                ]);
            }
            return check;
        }
        let req = Request {
            action: l.action,
            app: l.app,
            tray: self.prefs.hides(l.action.hide_event()),
            switch_tray: self.prefs.hides(HideSteam::Switch),
            quick: l.quick,
            user: l.user,
            original: l.original,
            gate: l.gate.clone(),
        };
        let gate = req.gate.clone();
        Task::perform(
            async move {
                match phase {
                    Phase::Switching => switch(&req),
                    Phase::Waiting => wait_for_session(&req),
                    Phase::Checking => submit(&req),
                    Phase::Sent => verify(&req),
                    _ => Err(CANCELLED),
                }
                .unwrap_or_else(Phase::Failed)
            },
            move |phase| Msg::LaunchPhase(phase, gate.clone()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn request() -> Request {
        Request {
            action: Action::Play,
            original: Some(1),
            user: 2,
            app: 701,
            tray: false,
            switch_tray: false,
            quick: false,
            gate: Arc::new(AtomicU8::new(OPEN)),
        }
    }
    #[test]
    fn silent_flag_respects_settings_and_keeps_interactive_login_visible() {
        let root = Path::new("Steam");
        let args = |cmd: Command| {
            cmd.get_args()
                .map(|a| a.to_string_lossy().to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(args(client_command(root, true, true)), ["-silent"]);
        assert!(args(client_command(root, true, false)).is_empty());
        assert!(args(client_command(root, false, true)).is_empty());
        assert_eq!(
            args(game_command(root, true, 701)),
            ["-silent", "-applaunch", "701"]
        );
        assert_eq!(args(game_command(root, false, 701)), ["-applaunch", "701"]);
    }
    #[test]
    fn switch_requires_consent_for_current_user_and_idle_games() {
        assert_eq!(
            action_before_switch(Some(1), Some(1), 2, true, false),
            Ok(Switch::Restart)
        );
        assert_eq!(
            action_before_switch(Some(1), Some(1), 2, true, true),
            Err(BUSY)
        );
        assert_eq!(
            action_before_switch(Some(1), Some(3), 2, true, false),
            Err(CHANGED)
        );
        assert_eq!(
            action_before_switch(None, None, 2, true, false),
            Ok(Switch::Wait)
        );
        assert_eq!(
            action_before_switch(None, None, 2, false, false),
            Ok(Switch::Start)
        );
        assert_eq!(
            action_before_switch(Some(1), Some(2), 2, true, false),
            Ok(Switch::Wait)
        );
    }
    #[test]
    fn wrong_missing_or_cancelled_user_never_gets_a_launch() {
        let req = request();
        for other in [None, Some(1), Some(3)] {
            assert_eq!(dispatch(&req, other, |_| panic!()), Err(CHANGED));
        }
        req.gate.store(CANCEL, Ordering::SeqCst);
        assert_eq!(dispatch(&req, Some(2), |_| panic!()), Err(CANCELLED));
    }
    #[test]
    fn exact_user_receives_only_one_app_request() {
        let req = request();
        assert_eq!(
            dispatch(&req, Some(2), |app| {
                assert_eq!(app, 701);
                Ok(())
            }),
            Ok(Phase::Sent)
        );
        assert!(dispatch(&req, Some(2), |_| panic!()).is_err());
    }

    #[test]
    fn storage_commands_only_pass_the_numeric_id_and_keep_dialogs_visible() {
        let root = Path::new("Steam");
        for (action, uri) in [
            (Action::Install, "steam://install/701"),
            (Action::Uninstall, "steam://uninstall/701"),
        ] {
            for tray in [false, true] {
                let cmd = action_command(root, action, tray, false, 701);
                assert_eq!(Path::new(cmd.get_program()), root.join("steam.exe"));
                assert_eq!(cmd.get_args().collect::<Vec<_>>(), [uri]);
            }
        }
    }

    #[test]
    fn fast_storage_sends_no_uri_no_shell_and_no_complete_flag() {
        for (action, verb) in [
            (Action::Install, "+app_install"),
            (Action::Uninstall, "+app_uninstall"),
        ] {
            let cmd = action_command(Path::new("Steam"), action, true, true, 322170);
            assert_eq!(
                cmd.get_args().collect::<Vec<_>>(),
                ["-silent", verb, "322170"]
            );
            let cmd = action_command(Path::new("Steam"), action, false, true, 322170);
            assert_eq!(cmd.get_args().collect::<Vec<_>>(), [verb, "322170"]);
        }
    }
    #[test]
    fn direct_removal_requires_the_confirmed_session_and_cannot_repeat() {
        let mut req = request();
        req.action = Action::Uninstall;
        req.quick = true;
        req.user = 0;
        assert_eq!(dispatch(&req, None, |_| panic!()), Err(CHANGED));
        assert_eq!(dispatch(&req, Some(3), |_| panic!()), Err(CHANGED));
        assert_eq!(dispatch(&req, Some(1), |_| Ok(())), Ok(Phase::Sent));
        assert!(dispatch(&req, Some(1), |_| panic!()).is_err());
    }
    #[test]
    fn storage_dialog_depends_on_library_and_client() {
        let mut app = fixture();
        app.db.games[0].paths = vec![PathBuf::from("sample")];
        app.local.as_mut().unwrap().info.folders.push("A".into());
        assert!(app.quick_action(Action::Install, 0));
        assert!(app.quick_action(Action::Uninstall, 0));
        let _ = app.begin_uninstall(app.db.games[0].id);
        let l = app.launch.as_ref().unwrap();
        assert!(l.quick);
        assert_eq!(l.phase, Phase::Confirm);
        let _ = app.cancel_play();
        assert!(app.downloads.waiting.is_empty());
        app.local.as_mut().unwrap().info.folders.push("B".into());
        assert!(!app.quick_action(Action::Install, 0));
        assert!(app.quick_action(Action::Uninstall, 0));
        app.local.as_mut().unwrap().info.active = None;
        assert!(!app.quick_action(Action::Uninstall, 0));
        app.prefs.quick_storage = false;
        app.local.as_mut().unwrap().info.folders.pop();
        assert!(!app.quick_action(Action::Install, 0));
    }
    #[test]
    fn installation_requires_access_and_the_chosen_account() {
        assert!(Action::Install.allowed(false, || true));
        assert!(!Action::Install.allowed(false, || false));
        assert!(!Action::Install.allowed(true, || true));
        let mut req = request();
        req.action = Action::Install;
        for other in [Some(3), None] {
            assert!(req.action.needs_confirmation(other, req.user));
            assert_eq!(dispatch(&req, other, |_| panic!()), Err(CHANGED));
        }
        assert!(!req.action.needs_confirmation(Some(2), req.user));
        assert_eq!(dispatch(&req, Some(2), |_| Ok(())), Ok(Phase::Sent));
        assert!(dispatch(&req, Some(2), |_| panic!()).is_err());
    }

    // Drop all returned tasks. No command, registry write or timer runs here.
    fn fixture() -> App {
        let mut app = App::default();
        app.db.games[0].installed = true;
        app.db.games[0].access = vec![(
            0,
            crate::licenses::Access {
                family: 1,
                ..Default::default()
            },
        )];
        let mut local = crate::Local::default();
        local.info.active = Some(2);
        local.info.profiles.push(steam::Profile {
            id: 2,
            name: "Игрок".into(),
        });
        app.local = Some(local);
        app
    }

    #[test]
    fn launch_history_requires_confirmed_play_and_follows_profile_privacy() {
        let mut app = fixture();
        let id = app.db.games[0].id;
        let _ = app.begin_play(id, 2);
        let _ = app.next_phase(Phase::Sent);
        assert!(app.prefs.history.is_empty());
        let _ = app.next_phase(Phase::Failed(NO_ACCESS));
        assert!(app.prefs.history.is_empty());
        let mut app = fixture();
        let _ = app.begin_play(id, 2);
        let _ = app.next_phase(Phase::Started);
        assert_eq!(app.prefs.history.len(), 1);
        let entry = &app.prefs.history[0];
        assert_eq!((entry.game, entry.user), (id, Some(2)));
        assert!(entry.when > 0);
        assert!(app.history_game(entry).is_some());
        app.prefs.hidden.insert(2);
        assert!(app.history_game(&app.prefs.history[0]).is_none());
        assert!(app.prefs.forget(2));
        assert!(app.prefs.history.is_empty());
    }
    #[test]
    fn quit_waits_for_the_matching_switch_worker_and_cancels_the_game() {
        for exit in [
            Msg::Quit,
            Msg::Notification(crate::notification::Event::Exit),
        ] {
            let mut app = fixture();
            app.local.as_mut().unwrap().info.active = Some(3);
            let _ = app.begin_play(app.db.games[0].id, 2);
            let _ = app.confirm_play();
            let gate = app.launch.as_ref().unwrap().gate.clone();
            assert_eq!(app.launch.as_ref().unwrap().phase, Phase::Switching);
            let _ = app.update(exit);
            assert!(app.quit_after_switch);
            assert_eq!(gate.load(Ordering::SeqCst), CANCEL);
            assert_eq!(app.launch.as_ref().unwrap().phase, Phase::Cancelling);
            let _ = app.update(Msg::LaunchPhase(Phase::Waiting, request().gate));
            assert!(app.launch.is_some());
            let _ = app.update(Msg::LaunchPhase(Phase::Waiting, gate));
            assert!(app.launch.is_none());
        }
    }

    #[test]
    fn another_game_transfer_blocks_restart_but_not_current_user_play() {
        let mut app = fixture();
        let id = app.db.games[0].id;
        app.storage_sent(app.db.games[1].id, Action::Install, true, Some(2));
        let _ = app.begin_play(id, 2);
        assert_eq!(app.launch.as_ref().unwrap().phase, Phase::Checking);
        let _ = app.cancel_play();

        app.local.as_mut().unwrap().info.active = Some(3);
        let check_blocked = |app: &mut App| {
            let _ = app.begin_play(id, 2);
            assert_eq!(app.launch.as_ref().unwrap().phase, Phase::Confirm);
            let _ = app.confirm_play();
            assert_eq!(
                app.launch.as_ref().unwrap().phase,
                Phase::Failed(TRANSFER_BUSY)
            );
            let _ = app.cancel_play();
        };
        check_blocked(&mut app);
        app.downloads.waiting.clear();
        app.downloads.demo();
        check_blocked(&mut app);
        app.downloads.items.clear();
        let _ = app.begin_play(id, 2);
        let _ = app.confirm_play();
        assert_eq!(app.launch.as_ref().unwrap().phase, Phase::Switching);
    }

    #[test]
    fn restart_rechecks_external_steam_work_and_incomplete_reads() {
        let root = std::env::temp_dir().join(format!("gj-restart-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let apps = root.join("steamapps");
        let manifest = apps.join("appmanifest_702.acf");
        assert_eq!(check_transfers(&root), Err(TRANSFER_UNKNOWN));
        std::fs::create_dir(&apps).unwrap();
        assert_eq!(check_transfers(&root), Ok(()));
        let write = |flags: u32| {
            std::fs::write(
                &manifest,
                format!(r#""AppState" {{ "appid" "702" "StateFlags" "{flags}" }}"#),
            )
            .unwrap();
        };
        for flags in [1 << 20, 1 << 17, 1 << 19, 1 << 21, 2048] {
            write(flags);
            assert_eq!(check_transfers(&root), Err(TRANSFER_BUSY));
        }
        for flags in [512, 8, 1] {
            write(flags);
            assert_eq!(check_transfers(&root), Ok(()));
        }
        std::fs::write(&manifest, "incomplete").unwrap();
        assert_eq!(check_transfers(&root), Err(TRANSFER_UNKNOWN));
        std::fs::remove_file(manifest).unwrap();
        std::fs::remove_dir(apps).unwrap();
        std::fs::remove_dir(root).unwrap();
    }

    #[test]
    fn uninstall_is_always_confirmed_and_never_switches_accounts() {
        let mut app = fixture();
        let id = app.db.games[0].id;
        app.db.games[0].access.clear();
        for active in [Some(2), None] {
            app.local.as_mut().unwrap().info.active = active;
            let _ = app.begin_uninstall(id);
            assert_eq!(app.launch.as_ref().unwrap().phase, Phase::Confirm);
            let _ = app.cancel_play();
            assert!(app.launch.is_none());
            let _ = app.begin_uninstall(id);
            let _ = app.confirm_play();
            assert_eq!(app.launch.as_ref().unwrap().phase, Phase::Checking);
            let _ = app.cancel_play();
            let mut req = request();
            req.action = Action::Uninstall;
            req.user = 0;
            assert_eq!(dispatch(&req, active, |_| Ok(())), Ok(Phase::Sent));
        }
        app.db.games[0].installed = false;
        let _ = app.begin_uninstall(id);
        assert_eq!(app.launch.as_ref().unwrap().phase, Phase::Failed(NO_ACCESS));
    }

    #[test]
    fn family_install_checks_the_same_game_after_confirmation() {
        let mut app = fixture();
        let id = app.db.games[0].id;
        app.db.games[0].installed = false;
        app.local.as_mut().unwrap().info.active = Some(3);
        let _ = app.begin_install(id, 2);
        assert_eq!(app.launch.as_ref().unwrap().phase, Phase::Confirm);
        app.db.games[0].installed = true;
        let _ = app.confirm_play();
        assert_eq!(app.launch.as_ref().unwrap().phase, Phase::Failed(NO_ACCESS));
        let _ = app.cancel_play();
        app.db.games[0].installed = false;
        let _ = app.begin_install(id, 2);
        let _ = app.confirm_play();
        assert_eq!(app.launch.as_ref().unwrap().phase, Phase::Switching);
        app.db.games.swap(0, 1);
        let _ = app.next_phase(Phase::Checking);
        assert_eq!(app.launch.as_ref().unwrap().phase, Phase::Failed(NO_ACCESS));
    }

    #[test]
    fn only_a_confirmed_play_reorders_a_library_without_restarting() {
        let mut app = fixture();
        let id = app.db.games[0].id;
        app.db.games[1].played = 100;
        let _ = app.begin_play(id, 2);
        let gate = app.launch.as_ref().unwrap().gate.clone();
        let _ = app.update(Msg::LaunchPhase(Phase::Sent, gate.clone()));
        assert_eq!(app.db.games[0].played, 0);
        let other = Arc::new(AtomicU8::new(OPEN));
        let _ = app.update(Msg::LaunchPhase(Phase::Started, other));
        assert_eq!(app.db.games[0].played, 0);
        let _ = app.update(Msg::LaunchPhase(Phase::Started, gate));
        assert!(app.db.games[0].played > 100);
        assert_eq!(app.db.ids("")[0], 0);
    }

    #[test]
    fn delayed_dismissal_belongs_only_to_the_successful_launch() {
        let mut app = fixture();
        let id = app.db.games[0].id;
        let _ = app.begin_play(id, 2);
        let old = app.launch.as_ref().unwrap().gate.clone();
        let _ = app.next_phase(Phase::Failed(NO_ACCESS));
        let _ = app.dismiss_started(&old);
        assert_eq!(app.launch.as_ref().unwrap().phase, Phase::Failed(NO_ACCESS));
        let _ = app.cancel_play();
        let _ = app.begin_play(id, 2);
        let gate = app.launch.as_ref().unwrap().gate.clone();
        let _ = app.next_phase(Phase::Started);
        let _ = app.dismiss_started(&old);
        assert_eq!(app.launch.as_ref().unwrap().phase, Phase::Started);
        let _ = app.dismiss_started(&gate);
        assert!(app.launch.is_none());
        assert_eq!(app.panel, Panel::Closed);
    }

    #[test]
    fn submitted_dialog_goes_to_waiting_without_marking_the_game_installed() {
        let mut app = fixture();
        let id = app.db.games[0].id;
        app.db.games[0].installed = false;
        let _ = app.begin_install(id, 2);
        let launch = app.launch.as_ref().unwrap();
        assert_eq!(launch.phase, Phase::Checking);
        launch.gate.store(SUBMITTED, Ordering::SeqCst);
        let _ = app.cancel_play();
        let _ = app.next_phase(Phase::Sent);
        assert!(app.launch.is_none());
        assert_eq!(app.panel, Panel::Closed);
        assert!(app.downloads.busy(id));
        assert!(!app.db.games[0].installed);
        let _ = app.begin_install(id, 2);
        assert_eq!(app.launch.as_ref().unwrap().phase, Phase::Failed(NO_ACCESS));
    }
}
