#![windows_subsystem = "windows"]
mod i18n;
mod releases;
mod updates;
use i18n::Language;
mod activity;
mod art;
mod catalog;
mod desktop;
mod downloads;
mod frame;
mod icons;
mod launch;
mod notification;
mod selection;
mod transfers;
use keyboard::key::Named;
use settings::{Appearance, CoverSize, Density, Typeface};
mod library;
mod licenses;
mod motion;
mod organization;
mod privacy;
mod settings;
mod steam;
mod storage;
mod ui;
use iced::{
    Size, Subscription, Task, Theme,
    advanced::widget::{operate, operation::focusable::unfocus},
    keyboard,
    widget::operation,
    window,
};
use library::{Filter, Library, Sort};
use std::sync::Arc;

const INITIAL_SIZE: Size = Size::new(1280., 800.);

// Inverse of steam_id for individual, public, desktop Steam profiles.
// Validate the full prefix before using the 32-bit account number.
fn friend_code(id: u64) -> Option<u32> {
    let account = id.checked_sub(76_561_197_960_265_728)?;
    u32::try_from(account).ok().filter(|&value| value != 0)
}

fn render(app: &App, _: window::Id) -> iced::Element<'_, Msg> {
    // Only clicks that refer to positions in the library need a snapshot check.
    let revision = app.library_revision;
    app.view().map(move |msg| msg.bind_revision(revision))
}

static LOCAL_RENDERER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn client_process(exe: &std::path::Path) -> std::process::Command {
    let mut command = std::process::Command::new(exe);
    if LOCAL_RENDERER.load(std::sync::atomic::Ordering::Relaxed) {
        command.env_remove("WGPU_BACKEND");
    }
    command
}
#[test]
fn leave_other_backends_available_when_dx12_is_missing_or_overridden() {
    assert_eq!(renderer_override(None, None, || true), Some("dx12"));
    assert_eq!(renderer_override(None, None, || false), None);
    assert_eq!(
        renderer_override(Some("vulkan".as_ref()), None, || panic!()),
        None
    );
    assert_eq!(
        renderer_override(None, Some("tiny-skia".as_ref()), || panic!()),
        None
    );
}
fn renderer_override(
    wgpu: Option<&std::ffi::OsStr>,
    iced: Option<&std::ffi::OsStr>,
    available: impl FnOnce() -> bool,
) -> Option<&'static str> {
    (wgpu.is_none() && iced.is_none() && available()).then_some("dx12")
}

fn dx12_available() -> bool {
    use windows::Win32::Graphics::{
        Direct3D::D3D_FEATURE_LEVEL_11_0,
        Direct3D12::{D3D12CreateDevice, ID3D12Device},
    };
    // SAFETY: a null output pointer checks support on the default adapter
    // without creating a device. S_FALSE is a successful capability check.
    unsafe {
        D3D12CreateDevice::<_, ID3D12Device>(None, D3D_FEATURE_LEVEL_11_0, std::ptr::null_mut())
            .is_ok()
    }
}

fn main() -> iced::Result {
    // When the adapter fails the DX12 probe let wgpu try its other drivers.
    if let Some(renderer) = renderer_override(
        std::env::var_os("WGPU_BACKEND").as_deref(),
        std::env::var_os("ICED_BACKEND").as_deref(),
        dx12_available,
    ) {
        // SAFETY: setting an environment variable is safe on Windows only.
        unsafe {
            std::env::set_var("WGPU_BACKEND", renderer);
            LOCAL_RENDERER.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }
    iced::daemon(App::boot, App::update, render)
        .title(|app: &App, _| {
            if app.local.is_some() {
                "GameJetty".into()
            } else {
                tr!("GameJetty · Демо", "GameJetty · Demo").into()
            }
        })
        .theme(Theme::Dark)
        .font(include_bytes!("../assets/inter-400.ttf").as_slice())
        .font(include_bytes!("../assets/inter-600.ttf").as_slice())
        .font(include_bytes!("../assets/inter-700.ttf").as_slice())
        .font(include_bytes!("../assets/geist-400.ttf").as_slice())
        .font(include_bytes!("../assets/geist-500.ttf").as_slice())
        .font(include_bytes!("../assets/geist-600.ttf").as_slice())
        .font(include_bytes!("../assets/geist-700.ttf").as_slice())
        .default_font(iced::Font::with_name("Geist"))
        .subscription(|_| {
            Subscription::batch([
                window::resize_events().map(|(_, size)| Msg::Resize(size)),
                iced::event::listen_with(|e, _, id| match e {
                    iced::Event::Window(window::Event::Focused) => Some(Msg::Recheck),
                    iced::Event::Window(window::Event::Opened { size, position }) => {
                        Some(Msg::Opened(id, size, position))
                    }
                    iced::Event::Window(window::Event::Moved(position)) => {
                        Some(Msg::Moved(id, position))
                    }
                    iced::Event::Window(window::Event::CloseRequested) => Some(Msg::Quit),
                    iced::Event::Window(window::Event::Unfocused) => Some(Msg::Dismiss),
                    _ => None,
                }),
                keyboard::listen().filter_map(|event| {
                    if let keyboard::Event::KeyPressed { key, modifiers, .. } = event {
                        match key.as_ref() {
                            keyboard::Key::Named(Named::F10) => Some(Msg::ToggleMenu),
                            keyboard::Key::Named(Named::F5) => Some(Msg::ShortcutRefresh),
                            keyboard::Key::Named(
                                key @ (Named::ArrowLeft
                                | Named::ArrowRight
                                | Named::ArrowUp
                                | Named::ArrowDown
                                | Named::Enter),
                            ) => Some(Msg::MenuKey(key)),
                            keyboard::Key::Named(Named::Escape) => Some(Msg::Escape),
                            keyboard::Key::Character("k" | "K" | "л" | "Л")
                                if modifiers.control() =>
                            {
                                Some(Msg::Focus)
                            }
                            _ => None,
                        }
                    } else {
                        None
                    }
                }),
            ])
        })
        .run()
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Panel {
    Welcome(Step),
    Closed,
    Launch,
    Downloads,
    Options,
    Appearance,
    Privacy,
    Erase(storage::Scope),
    Archive(u64, usize),
    Library,
    Rename(u64),
    Filters,
    Order,
    Pick(usize),
    Details(usize),
    Groups(usize),
    New(Option<usize>),
    EditCollection(usize),
    DeleteCollection(usize),
    Members(usize),
    Demo(usize),
    About,
    Keys,
    Navigation,
    Steam,
}
impl Panel {
    fn is_settings(self) -> bool {
        matches!(
            self,
            Self::Options
                | Self::Appearance
                | Self::Library
                | Self::Steam
                | Self::About
                | Self::Privacy
                | Self::Erase(_)
                | Self::Archive(..)
        )
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Welcome,
    Profiles,
    Library,
}

#[derive(Clone)]
enum Msg {
    Language(Language),
    CheckUpdates,
    AutoUpdates(bool),
    Checked(Result<Option<String>, updates::Error>),
    ReleasePage,
    DismissUpdate,
    Erase(storage::Scope),
    LocalOnly(bool),
    RequestArt(art::Key),
    ReceivedArt(art::Key, Option<iced::widget::image::Handle>),
    Opened(window::Id, Size, Option<iced::Point>),
    Moved(window::Id, iced::Point),
    FrameReady(window::Id, bool),
    Notification(notification::Event),
    Park(desktop::Reason),
    ParkReady(window::Id, f32),
    CloseTray(bool),
    MinimizeAfterGame(bool),
    Maximize,
    Maximized(bool),
    Quit,
    Dropdown(usize),
    Menu(usize),
    MenuHover(usize),
    MenuItem(usize, usize),
    MenuKey(Named),
    ToggleMenu,
    Dismiss,
    ShortcutRefresh,
    CoverSize(CoverSize),
    Appearance(Appearance),
    Typeface(Typeface),
    Density(Density),
    Sidebar(bool),
    SteamTray(bool),
    QuickStorage(bool),

    Refresh,
    Import(u64),
    Imported(u64, Result<usize, licenses::ImportError>),
    Scanned(Arc<steam::Snapshot>),
    CopyFriendCode(u64),
    Hide(u64),
    SaveAlias(u64),
    Recheck,
    Active(Option<u64>),
    Resize(Size),
    Show(Panel),
    Escape,
    Focus,
    Search(String),
    Browse(f32),
    Layout(bool),
    Resume(usize),
    Toggle(usize),
    Fold(usize),
    Filter(Filter),
    Order(Sort),
    Choose(usize, u64),
    Play(u32, u64),
    Install(u32, u64),
    Uninstall(u32),
    DismissStarted(Arc<std::sync::atomic::AtomicU8>),
    Transfers(Arc<transfers::Monitor>, Option<(u32, u64)>),
    ForgetWaiting(u32),
    OpenDownloads,
    OpenedDownloads(Result<(), &'static str>),
    ConfirmPlay,
    LaunchPhase(launch::Phase, Arc<std::sync::atomic::AtomicU8>),
    CancelPlay,
    LibraryAction(u64, Box<Msg>),
    Select(usize),
    Star(u32),
    Owner(usize, usize),
    Assign(u32, usize),
    RenameCollection(usize),
    RemoveCollection(usize),
    Draft(String),
    Create(Option<usize>),
}
impl Msg {
    fn game_index(&self) -> Option<usize> {
        match *self {
            Self::Select(i)
            | Self::Owner(i, _)
            | Self::Choose(i, _)
            | Self::Create(Some(i))
            | Self::Show(
                Panel::Details(i)
                | Panel::Groups(i)
                | Panel::Pick(i)
                | Panel::New(Some(i))
                | Panel::Demo(i),
            ) => Some(i),
            _ => None,
        }
    }

    fn bind_revision(self, revision: u64) -> Self {
        if self.game_index().is_some() || matches!(self, Self::Filter(Filter::Account(_))) {
            Self::LibraryAction(revision, Box::new(self))
        } else {
            self
        }
    }
}
// iced debug events may include typed text, file paths and profile identifiers.
impl std::fmt::Debug for Msg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Msg")
            .field(&std::mem::discriminant(self))
            .finish()
    }
}
#[derive(Default)]
struct Local {
    inspect: bool,
    info: steam::Info,
    scanning: bool,
    stale: bool,
    importing: bool,
    notice: Option<Result<usize, licenses::ImportError>>,
}

impl Local {
    fn import_notice(&self) -> Option<String> {
        use licenses::ImportError;
        if self.importing {
            return Some(tr!("Получаем список из Steam…", "Fetching games from Steam…").into());
        }
        Some(match self.notice? {
            Ok(n) => tr_format!(
                "Получено из Steam · {n} до фильтрации",
                "Received from Steam · {n} before filtering"
            ),
            Err(ImportError::Incomplete) => tr!(
                "Steam не вернул полный ответ. Прошлый список сохранён.",
                "Steam returned an incomplete response. Your previous list was kept."
            )
            .into(),
            Err(ImportError::AccountChanged) => tr!(
                "Аккаунт Steam изменился. Откройте нужный профиль и повторите.",
                "The Steam account changed. Switch back to the intended account and try again."
            )
            .into(),
            Err(ImportError::Save) => tr!(
                "Не удалось сохранить список на этом ПК.",
                "Couldn’t save the list on this PC."
            )
            .into(),
        })
    }
}
struct App {
    releases: releases::Releases,
    art: art::Cache,
    motion: motion::Feed,
    desktop: desktop::Desktop,
    window: Option<window::Id>,
    maximized: bool,
    menu: Option<usize>,
    dropdown: Option<usize>,
    cursor: Option<usize>,

    size: Size,
    db: Library,
    local: Option<Local>,
    panel: Panel,
    query: String,
    draft: String,
    selected: usize,
    copied_friend: Option<u64>,
    launch: Option<launch::Launch>,
    quit_after_switch: bool,
    library_revision: u64,
    downloads: downloads::Downloads,
    prefs: settings::Settings,
    file: Option<std::path::PathBuf>,
    save_error: bool,
    library_file: Option<std::path::PathBuf>,
    library_error: bool,
    privacy_note: Option<&'static str>,
}
impl Default for App {
    fn default() -> Self {
        Self::with_library(Library::default())
    }
}
impl App {
    fn start() -> (Self, Task<Msg>) {
        let guide = std::env::args_os().any(|a| a == "--welcome");
        if std::env::args_os().any(|a| a == "--demo") {
            let size = std::env::args_os().find_map(|value| match value.to_str()? {
                "--games=300" => Some(300),
                "--games=1000" => Some(1000),
                _ => None,
            });
            let language = Language::system();
            i18n::select(language);
            let mut app = size.map_or_else(Self::default, |count| {
                Self::with_library(Library::sample(count))
            });
            app.prefs.language = language;
            if std::env::args_os().any(|a| a == "--downloads") {
                app.downloads.demo();
                app.panel = Panel::Downloads;
            }
            if guide {
                app.panel = Panel::Welcome(Step::Welcome);
            }
            return (app, Task::none());
        }
        let mut app = Self::local_at(settings::location());
        if std::env::args_os().any(|a| a == "--inspect-library") {
            app.inspect();
        }
        i18n::select(app.prefs.language);
        app.open_guide_if_needed(guide);
        let task = app.update(Msg::Refresh);
        let release = app.check_updates(true);
        (app, Task::batch([task, release]))
    }
    fn open_guide_if_needed(&mut self, requested: bool) {
        if requested || (self.file.is_some() && !self.prefs.welcome_done) {
            self.panel = Panel::Welcome(Step::Welcome);
        }
    }

    fn local_at(file: Option<std::path::PathBuf>) -> Self {
        let mut app = Self::with_library(Library::empty());
        app.local = Some(Local::default());
        if let Some(library) = file.as_ref().map(|p| p.with_file_name("library.json"))
            && let Ok(org) = organization::Organization::load(&library)
        {
            app.db.org = org;
            app.library_file = Some(library);
        } else {
            // Keep a corrupted or newer library intact. Changes are session-only.
            app.library_error = true;
        }
        if let Some(path) = file
            && let Ok(prefs) = settings::Settings::load(&path)
        {
            app.db.sort = if prefs.alphabetical {
                Sort::Name
            } else {
                Sort::Recent
            };
            app.prefs = prefs;
            app.file = Some(path);
        } else {
            // Visibility settings are unavailable. Don't reveal hidden libraries or control Steam.
            app.prefs.local_only = true;
            app.save_error = true
        }
        app
    }
    fn with_library(db: Library) -> Self {
        Self {
            releases: releases::Releases::default(),
            motion: motion::Feed::default(),
            desktop: desktop::Desktop::default(),
            window: None,
            art: art::Cache::default(),
            maximized: false,
            menu: None,
            dropdown: None,
            cursor: None,
            size: INITIAL_SIZE,
            db,
            panel: Panel::Closed,
            query: String::new(),
            draft: String::new(),
            selected: 0,
            copied_friend: None,
            launch: None,
            quit_after_switch: false,
            library_revision: 0,
            downloads: downloads::Downloads::default(),
            prefs: settings::Settings::default(),
            file: None,
            save_error: false,
            library_file: None,
            library_error: false,
            privacy_note: None,
            local: None,
        }
    }
}
impl App {
    fn quit(&mut self) -> Task<Msg> {
        // The switching worker may have already requested a normal Steam shutdown.
        // Keep it alive until it has either stopped safely or restarted the client.
        if self.launch.as_ref().is_some_and(|l| {
            matches!(
                l.phase,
                launch::Phase::Switching | launch::Phase::Cancelling
            )
        }) {
            self.quit_after_switch = true;
            return self.cancel_play();
        }
        iced::exit()
    }

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        if let Msg::LibraryAction(revision, action) = msg {
            return if revision == self.library_revision {
                self.update(*action)
            } else {
                Task::none()
            };
        }
        if let Some(i) = msg.game_index()
            && (i >= self.db.games.len() || !self.db.visible(i))
        {
            return Task::none();
        }
        if self.local_only()
            && matches!(
                msg,
                Msg::Import(_)
                    | Msg::OpenDownloads
                    | Msg::Play(..)
                    | Msg::Install(..)
                    | Msg::Uninstall(_)
            )
        {
            return self.update(Msg::Show(Panel::Privacy));
        }
        // Background notifications must never close menus or interrupt a dialog.
        match &msg {
            Msg::Checked(result) => {
                self.receive_update(result.clone());
                return Task::none();
            }
            Msg::RequestArt(path) => {
                if self.window.is_some() && self.art.request(path) {
                    let path = path.clone();
                    return Task::perform(
                        async move {
                            let handle = art::read(&path);
                            (path, handle)
                        },
                        |(key, image)| Msg::ReceivedArt(key, image),
                    );
                }
                return Task::none();
            }
            Msg::ReceivedArt(key, handle) => {
                self.art.received(key, handle.clone());
                return Task::none();
            }
            Msg::Browse(y) => {
                self.motion.anchor = *y;
                return Task::none();
            }
            Msg::Transfers(m, launch) => return self.update_downloads(m, *launch),
            Msg::OpenedDownloads(result) => {
                self.downloads.error = result.err();
                return Task::none();
            }
            Msg::DismissStarted(gate) => return self.dismiss_started(gate),
            _ => (),
        }
        if matches!(
            msg,
            Msg::Show(_) | Msg::Escape | Msg::Dismiss | Msg::Hide(_) | Msg::Scanned(_)
        ) {
            self.copied_friend = None;
        }
        if self.launch.is_some()
            && matches!(
                msg,
                Msg::Escape | Msg::Show(Panel::Closed) | Msg::CancelPlay
            )
        {
            return self.cancel_play();
        }
        // While Steam is switching, the launch owns the selected game and modal.
        if self.launch.is_some()
            && !matches!(
                msg,
                Msg::LaunchPhase(..)
                    | Msg::DismissStarted(_)
                    | Msg::ConfirmPlay
                    | Msg::Active(_)
                    | Msg::Recheck
                    | Msg::Scanned(_)
                    | Msg::Imported(..)
                    | Msg::Resize(_)
                    | Msg::Maximized(_)
                    | Msg::Maximize
                    | Msg::Park(_)
                    | Msg::Notification(_)
                    | Msg::Moved(..)
                    | Msg::FrameReady(..)
                    | Msg::Opened(..)
                    | Msg::ParkReady(..)
                    | Msg::Dismiss
                    | Msg::Quit
            )
        {
            return Task::none();
        }
        if let Some(index) = self.dropdown {
            match msg {
                Msg::MenuKey(key) => return self.dropdown_key(index, key),
                Msg::Escape | Msg::Show(Panel::Closed) => {
                    self.dropdown = None;
                    self.cursor = None;
                    return Task::none();
                }
                Msg::Active(_) | Msg::Scanned(_) | Msg::Recheck | Msg::Maximized(_) => (),
                _ => {
                    self.dropdown = None;
                    self.cursor = None;
                }
            }
        }
        if self.menu.is_some() {
            if matches!(msg, Msg::Escape) {
                self.menu = None;
                return Task::none();
            }
            if matches!(
                msg,
                Msg::Show(_)
                    | Msg::Refresh
                    | Msg::Layout(_)
                    | Msg::CoverSize(_)
                    | Msg::Sidebar(_)
                    | Msg::Resume(_)
                    | Msg::Focus
                    | Msg::Filter(_)
            ) {
                self.menu = None
            }
        }
        let mut reset = false;
        let organize = matches!(
            msg,
            Msg::Star(_)
                | Msg::Assign(..)
                | Msg::Create(_)
                | Msg::RenameCollection(_)
                | Msg::RemoveCollection(_)
        );
        let finish_guide = matches!(self.panel, Panel::Welcome(_))
            && matches!(msg, Msg::Escape | Msg::Show(Panel::Closed));
        if finish_guide {
            self.prefs.welcome_done = true;
        }
        let persist = finish_guide
            || matches!(
                &msg,
                Msg::CoverSize(_)
                    | Msg::Language(_)
                    | Msg::AutoUpdates(_)
                    | Msg::Appearance(_)
                    | Msg::Typeface(_)
                    | Msg::Density(_)
                    | Msg::Sidebar(_)
                    | Msg::SteamTray(_)
                    | Msg::LocalOnly(_)
                    | Msg::MinimizeAfterGame(_)
                    | Msg::CloseTray(_)
                    | Msg::QuickStorage(_)
                    | Msg::Layout(_)
                    | Msg::Resume(_)
                    | Msg::Fold(_)
                    | Msg::Toggle(_)
                    | Msg::Order(_)
                    | Msg::Choose(..)
                    | Msg::Hide(_)
                    | Msg::SaveAlias(_)
                    | Msg::Create(_)
            );
        match msg {
            Msg::Opened(id, size, position) => return self.opened(id, size, position),
            Msg::Moved(id, position) => {
                if self.window == Some(id)
                    && !self.maximized
                    && position.x > -30000.
                    && position.y > -30000.
                {
                    self.desktop.position = Some(position);
                }
                return self.update(Msg::Dismiss);
            }
            Msg::FrameReady(id, ready) => return self.window_ready(id, ready),
            Msg::Notification(event) => return self.native_event(event),
            Msg::Park(reason) => return self.park(reason),
            Msg::ParkReady(id, scroll) => return self.finish_park(id, scroll),
            Msg::Maximize => {
                if let Some(id) = self.window {
                    self.menu = None;
                    return window::toggle_maximize(id);
                }
            }
            Msg::Maximized(value) => self.maximized = value,
            Msg::Quit => return self.quit(),
            Msg::Menu(tab) => {
                if self.panel != Panel::Closed {
                    return self.update(Msg::Escape);
                }
                self.menu = (self.menu != Some(tab)).then_some(tab);
                self.cursor = None;
            }
            Msg::Dropdown(i) => {
                self.dropdown = Some(i);
                self.cursor = None;
            }
            Msg::Dismiss => self.menu = None,
            Msg::MenuItem(tab, index) => {
                if self.menu == Some(tab) {
                    self.cursor = Some(index);
                }
            }
            Msg::MenuHover(tab) => {
                if self.menu.is_some() && self.menu != Some(tab) {
                    self.menu = Some(tab);
                    self.cursor = None
                }
            }
            Msg::ToggleMenu => {
                if self.panel == Panel::Closed {
                    self.menu = self.menu.is_none().then_some(0);
                    self.cursor = Some(0)
                }
            }
            Msg::ShortcutRefresh => {
                if matches!(self.panel, Panel::Closed | Panel::Welcome(Step::Profiles)) {
                    return self.update(Msg::Refresh);
                }
            }
            Msg::MenuKey(key) => {
                if let Panel::Welcome(step) = self.panel {
                    return match (step, key) {
                        (Step::Welcome, Named::Enter | Named::ArrowRight)
                        | (Step::Library, Named::ArrowLeft) => {
                            self.update(Msg::Show(Panel::Welcome(Step::Profiles)))
                        }
                        (Step::Profiles, Named::Enter | Named::ArrowRight) => {
                            self.update(Msg::Show(Panel::Welcome(Step::Library)))
                        }
                        (Step::Profiles, Named::ArrowLeft) => {
                            self.update(Msg::Show(Panel::Welcome(Step::Welcome)))
                        }
                        (Step::Library, Named::Enter) => self.update(Msg::Show(Panel::Closed)),
                        _ => Task::none(),
                    };
                }
                if let Some(tab) = self.menu {
                    let items = self.commands(tab);
                    let n = items.len();
                    match key {
                        Named::ArrowLeft | Named::ArrowRight => {
                            let count = frame::MENUS.len();
                            self.menu = Some(
                                (tab + if key == Named::ArrowLeft {
                                    count - 1
                                } else {
                                    1
                                }) % count,
                            );
                            self.cursor = Some(0);
                        }
                        Named::ArrowUp => {
                            self.cursor = Some((self.cursor.unwrap_or(0) + n - 1) % n)
                        }
                        Named::ArrowDown => {
                            self.cursor = Some(self.cursor.map_or(0, |i| (i + 1) % n))
                        }
                        Named::Enter => {
                            return self.update(items[self.cursor.unwrap_or(0)].action.clone());
                        }
                        _ => (),
                    }
                }
            }
            Msg::Language(language) => {
                self.prefs.language = language;
                i18n::select(language);
                self.relocalize_library();
                self.privacy_note = None;
            }
            Msg::AutoUpdates(enabled) => {
                if !enabled || self.can_check_updates() {
                    self.prefs.auto_updates = enabled;
                }
                if !enabled {
                    self.releases.show_notice = false;
                }
            }
            Msg::CheckUpdates => return self.check_updates(false),
            Msg::Checked(_) => unreachable!(),
            Msg::DismissUpdate => self.releases.show_notice = false,
            Msg::ReleasePage => {
                if self.can_check_updates() && self.releases.version().is_some() {
                    self.releases.show_notice = false;
                    if let Err(e) = updates::open_releases() {
                        self.releases.status = releases::Status::Failed(e);
                    }
                }
            }
            Msg::Appearance(theme) => self.prefs.appearance = theme,
            Msg::Typeface(font) => self.prefs.typeface = font,
            Msg::Density(density) => self.prefs.density = density,
            Msg::Sidebar(visible) => self.prefs.sidebar = visible,
            Msg::Erase(which) => return self.erase_local(which),
            Msg::LocalOnly(enabled) => {
                if (self.save_error && self.file.is_none())
                    || self
                        .local
                        .as_ref()
                        .is_some_and(|l| l.importing || l.inspect)
                {
                    return Task::none();
                }
                self.prefs.local_only = enabled;
                if enabled {
                    self.keep_steam_open();
                    self.releases = releases::Releases::default();
                }
            }
            Msg::SteamTray(enabled) => {
                self.prefs.steam_tray = enabled;
                if !enabled {
                    self.keep_steam_open();
                }
            }
            Msg::CloseTray(enabled) => self.prefs.close_to_tray = enabled,
            Msg::MinimizeAfterGame(enabled) => self.prefs.minimize_after_game = enabled,
            Msg::QuickStorage(enabled) => self.prefs.quick_storage = enabled,
            Msg::CoverSize(size) => {
                self.prefs.cover_size = size;
                self.prefs.list = false;
                reset = true;
            }
            Msg::Import(id) => {
                if let Some(local) = &mut self.local
                    && !local.scanning
                    && !local.importing
                    && local.info.active == Some(id)
                    && !self.prefs.hidden.contains(&id)
                    && local.info.profiles.iter().any(|p| p.id == id)
                {
                    local.importing = true;
                    local.notice = None;
                    return Task::perform(async move { licenses::sync(id) }, move |r| {
                        Msg::Imported(id, r)
                    });
                }
            }
            Msg::Imported(id, result) => {
                if let Some(local) = &mut self.local {
                    local.importing = false;
                    local.notice = Some(result);
                    if result.is_ok() {
                        return Task::batch([self.tray_after(Some(id)), self.update(Msg::Refresh)]);
                    }
                }
            }
            Msg::Refresh => {
                if self.save_error && self.file.is_none() {
                    return Task::none();
                }
                if let Some(local) = &mut self.local
                    && !local.scanning
                    && !local.importing
                {
                    local.scanning = true;
                    return Task::perform(async { Arc::new(steam::discover()) }, Msg::Scanned);
                }
            }
            Msg::Recheck => {
                if self.local.is_some() {
                    return Task::batch([
                        Task::perform(async { steam::active_user() }, Msg::Active),
                        self.wake_downloads(),
                    ]);
                }
            }
            Msg::Active(active) => {
                if let Some(local) = &mut self.local {
                    if local.info.active != active && !local.importing {
                        local.notice = None;
                    }
                    local.info.active = active;
                    if matches!(self.panel, Panel::Welcome(Step::Profiles))
                        && active.is_some_and(|id| !local.info.profiles.iter().any(|p| p.id == id))
                    {
                        return self.update(Msg::Refresh);
                    }
                }
            }
            Msg::CopyFriendCode(id) => {
                if self.panel == Panel::Steam
                    && !self.prefs.hidden.contains(&id)
                    && self.profile(id).is_some()
                    && let Some(code) = friend_code(id)
                {
                    self.copied_friend = Some(id);
                    return iced::clipboard::write(code.to_string());
                }
            }
            Msg::Hide(id) => {
                if self.profile(id).is_some() {
                    self.prefs.toggle(id);
                    self.apply_visibility();
                    reset = true;
                }
            }
            Msg::SaveAlias(id) => {
                if let Some(p) = self.profile(id).cloned() {
                    self.prefs.rename(&p, &self.draft)
                }
                self.panel = Panel::Steam;
            }
            Msg::Scanned(data) => {
                let background = std::mem::take(&mut self.downloads.refreshing);
                if background && !self.can_refresh_downloads() {
                    if let Some(local) = &mut self.local {
                        local.scanning = false;
                    }
                    self.downloads.refresh_due = true;
                    return self.wake_downloads();
                }
                if let Some(local) = &mut self.local {
                    local.scanning = false;
                    local.stale = local.info.found && data.is_incomplete_for(&self.db.games);
                    if !local.stale {
                        self.art.clear();
                        let account = if let Filter::Account(a) = self.db.filter {
                            local.info.profiles.get(a).map(|p| p.id)
                        } else {
                            None
                        };
                        let startup = (!local.info.found && data.info.found)
                            .then_some(data.info.active)
                            .flatten()
                            .filter(|&id| data.info.profiles.iter().any(|p| p.id == id));
                        local.info = data.info.clone();
                        if let Some(id) = account {
                            self.db.filter = local
                                .info
                                .profiles
                                .iter()
                                .position(|p| p.id == id)
                                .map_or(Filter::All, Filter::Account);
                        }
                        if let Panel::Rename(id) = self.panel
                            && !local.info.profiles.iter().any(|p| p.id == id)
                        {
                            self.panel = Panel::Steam;
                        }
                        let selected = self.db.games.get(self.selected).map(|g| g.id);
                        let opened = match self.panel {
                            Panel::Details(i) => self.db.games.get(i).map(|g| g.id),
                            _ => None,
                        };
                        self.library_revision = self.library_revision.wrapping_add(1);
                        self.db.refresh(data.games.clone());
                        self.relocalize_library();
                        self.apply_visibility();
                        self.selected = self
                            .db
                            .games
                            .iter()
                            .position(|g| Some(g.id) == selected)
                            .unwrap_or(0);
                        if !self.panel.is_settings()
                            && !matches!(
                                self.panel,
                                Panel::Rename(_)
                                    | Panel::Welcome(_)
                                    | Panel::Closed
                                    | Panel::Downloads
                                    | Panel::Members(_)
                                    | Panel::EditCollection(_)
                                    | Panel::DeleteCollection(_)
                                    | Panel::New(None)
                            )
                        {
                            self.launch = None;
                            self.panel = opened
                                .and_then(|id| self.db.games.iter().position(|g| g.id == id))
                                .filter(|&i| self.db.visible(i))
                                .map_or(Panel::Closed, Panel::Details);
                        }
                        if background {
                            return self.wake_downloads();
                        }
                        self.motion.reset();
                        return Task::batch([
                            self.wake_downloads(),
                            self.tray_after(startup),
                            operation::snap_to("games", operation::RelativeOffset::START),
                        ]);
                    }
                }
            }
            Msg::Resize(size) => {
                if size.width > 0. && size.height > 0. {
                    self.size = size;
                    self.menu = None;
                    if let Some(id) = self.window {
                        return window::is_maximized(id).map(Msg::Maximized);
                    }
                }
            }
            Msg::Show(panel) => {
                if panel != Panel::Privacy {
                    self.privacy_note = None;
                }
                let changed = self.panel != panel;
                let was_downloads = self.panel == Panel::Downloads;
                self.panel = panel;
                if let Panel::Welcome(step) = panel {
                    let refresh = if step == Step::Profiles && self.local.is_some() {
                        self.update(Msg::Refresh)
                    } else {
                        Task::none()
                    };
                    return Task::batch([
                        operate(unfocus()),
                        operation::snap_to("welcome", operation::RelativeOffset::START),
                        refresh,
                    ]);
                }
                if panel == Panel::Downloads || was_downloads {
                    return Task::batch([operate(unfocus()), self.wake_downloads()]);
                }
                if let Panel::Rename(id) = panel {
                    self.draft = self.prefs.aliases.get(&id).cloned().unwrap_or_default();
                    return operation::focus("alias");
                }
                if let Panel::EditCollection(index) = panel {
                    let Some(group) = self.db.org.collections.get(index) else {
                        self.panel = Panel::Closed;
                        return Task::none();
                    };
                    self.draft = group.name.clone();
                    return operation::focus("new");
                }
                if let Panel::Members(_) = panel {
                    self.draft.clear();
                    return Task::batch([
                        operation::focus("members"),
                        operation::snap_to("candidates", operation::RelativeOffset::START),
                    ]);
                }
                if let Panel::New(_) = panel {
                    self.draft.clear();
                    return operation::focus("new");
                }
                if changed && panel.is_settings() {
                    let recheck = if panel == Panel::Steam {
                        self.update(Msg::Recheck)
                    } else {
                        Task::none()
                    };
                    return Task::batch([
                        operate(unfocus()),
                        operation::snap_to("settings", operation::RelativeOffset::START),
                        recheck,
                    ]);
                }
                if panel != Panel::Closed {
                    return operate(unfocus());
                }
            }
            Msg::Escape => {
                if matches!(self.panel, Panel::Archive(..) | Panel::Erase(_)) {
                    return self.update(Msg::Show(Panel::Privacy));
                }
                if self.panel == Panel::Downloads {
                    return self.update(Msg::Show(Panel::Closed));
                }
                if matches!(self.panel, Panel::Rename(_)) {
                    self.panel = Panel::Steam
                } else if self.panel != Panel::Closed {
                    self.panel = Panel::Closed
                } else if !self.query.is_empty() {
                    return self.update(Msg::Search(String::new()));
                }
            }
            Msg::Focus if self.panel == Panel::Closed => return operation::focus("search"),
            Msg::Focus => (),
            Msg::Search(_) if self.panel != Panel::Closed => (),
            Msg::Search(q) => {
                self.query = q;
                reset = true;
            }
            Msg::Filter(f) => {
                if matches!(f,Filter::Collection(c) if c>=self.db.org.collections.len()) {
                    return Task::none();
                }
                self.db.filter = f;
                self.query.clear();
                self.panel = Panel::Closed;
                reset = true;
            }
            Msg::Order(s) => {
                self.db.sort = s;
                self.prefs.alphabetical = s == Sort::Name;
                if self.panel == Panel::Order {
                    self.panel = Panel::Closed;
                }
                reset = true;
            }
            Msg::Layout(list) => {
                self.prefs.list = list;
                reset = true;
            }
            Msg::Resume(v) => {
                self.prefs.resume = v;
                reset = true;
            }
            Msg::Fold(a) => self.prefs.folded[a] = !self.prefs.folded[a],
            Msg::Toggle(a) => self.prefs.enabled[a] = !self.prefs.enabled[a],
            Msg::Choose(i, id) => {
                if !self.choose_user(i, id) {
                    return Task::none();
                }
                if self.panel == Panel::Pick(i) {
                    self.panel = Panel::Closed;
                }
            }
            Msg::RequestArt(_)
            | Msg::ReceivedArt(_, _)
            | Msg::Browse(_)
            | Msg::Transfers(..)
            | Msg::OpenedDownloads(_)
            | Msg::LibraryAction(..)
            | Msg::DismissStarted(_) => unreachable!(),
            Msg::ForgetWaiting(id) => {
                self.downloads.waiting.remove(&id);
                return self.wake_downloads();
            }
            Msg::OpenDownloads if self.local.is_some() => {
                self.keep_steam_open();
                return Task::perform(async { launch::open_downloads() }, Msg::OpenedDownloads);
            }
            Msg::OpenDownloads => (),
            Msg::Play(app, _) | Msg::Install(app, _) | Msg::Uninstall(app)
                if self.downloads.busy(app) =>
            {
                return self.update(Msg::Show(Panel::Downloads));
            }
            Msg::Install(app, user) => return self.begin_install(app, user),
            Msg::Uninstall(app) => return self.begin_uninstall(app),
            Msg::Play(app, user) => return self.begin_play(app, user),
            Msg::ConfirmPlay => return self.confirm_play(),
            Msg::LaunchPhase(phase, gate) => {
                if self
                    .launch
                    .as_ref()
                    .is_some_and(|l| Arc::ptr_eq(&l.gate, &gate))
                {
                    if self.quit_after_switch {
                        self.launch = None;
                        return iced::exit();
                    }
                    return self.next_phase(phase);
                }
            }
            Msg::CancelPlay => (),
            Msg::Select(i) => {
                self.selected = i;
                if !self.prefs.list {
                    self.panel = Panel::Details(i);
                    return operate(unfocus());
                }
            }
            Msg::Star(id) => {
                if !self.db.games.iter().any(|g| g.id == id) {
                    return Task::none();
                }
                organization::toggle(&mut self.db.org.favorites, id);
            }
            Msg::Owner(i, a) => {
                if !self.db.games[i].profiles.contains(&a) {
                    return Task::none();
                }
                self.db.games[i].default = Some(a);
                if let Filter::Account(active) = self.db.filter
                    && active != a
                {
                    self.db.filter = Filter::All;
                    reset = true;
                }
                self.selected = i;
                if let Panel::Pick(_) = self.panel {
                    self.panel = Panel::Closed;
                }
            }
            Msg::Assign(id, c) => {
                if !self.db.games.iter().any(|g| g.id == id) {
                    return Task::none();
                }
                let Some(group) = self.db.org.collections.get_mut(c) else {
                    return Task::none();
                };
                organization::toggle(&mut group.games, id);
            }
            Msg::Draft(s) if matches!(self.panel, Panel::Members(_)) => {
                self.draft = s.chars().take(128).collect();
                return operation::snap_to("candidates", operation::RelativeOffset::START);
            }
            Msg::Draft(s) => {
                self.draft = s.chars().filter(|ch| !ch.is_control()).take(32).collect()
            }
            Msg::Create(game) => {
                if !self.valid_name() || game.is_some_and(|i| i >= self.db.games.len()) {
                    return Task::none();
                }
                let index = self.db.org.collections.len();
                let app = game.map(|i| self.db.games[i].id);
                self.db
                    .org
                    .collections
                    .push(organization::Collection::new(&self.draft, app));
                self.prefs.enabled[1] = true;
                self.prefs.folded[1] = false;
                if let Some(i) = game {
                    self.panel = Panel::Groups(i);
                } else {
                    self.panel = Panel::Closed;
                    self.db.filter = Filter::Collection(index);
                    self.query.clear();
                    reset = true;
                }
            }
            Msg::RenameCollection(index) => {
                if self.panel != Panel::EditCollection(index) || !self.valid_name() {
                    return Task::none();
                }
                let Some(group) = self.db.org.collections.get_mut(index) else {
                    return Task::none();
                };
                group.name = self.draft.trim().into();
                self.panel = Panel::Closed;
            }
            Msg::RemoveCollection(index) => {
                if self.panel != Panel::DeleteCollection(index)
                    || index >= self.db.org.collections.len()
                {
                    return Task::none();
                }
                self.db.org.collections.remove(index);
                if let Filter::Collection(cur) = self.db.filter {
                    if cur == index {
                        self.db.filter = Filter::All;
                        self.query.clear();
                        reset = true;
                    } else if cur > index {
                        self.db.filter = Filter::Collection(cur - 1);
                    }
                }
                self.panel = Panel::Closed;
            }
        }
        if organize && let Some(file) = &self.library_file {
            self.library_error = self.db.org.save(file).is_err();
        }
        if persist && let Some(file) = &self.file {
            self.save_error = self.prefs.save(file).is_err();
        }
        if reset {
            self.motion.reset();
            operation::snap_to("games", operation::RelativeOffset::START)
        } else {
            Task::none()
        }
    }
    fn apply_visibility(&mut self) {
        if let Some(local) = &self.local {
            self.db.hidden = local
                .info
                .profiles
                .iter()
                .enumerate()
                .filter_map(|(i, p)| self.prefs.hidden.contains(&p.id).then_some(i))
                .collect();
            if matches!(self.db.filter,Filter::Account(a) if self.db.hidden.contains(&a)) {
                self.db.filter = Filter::All
            }
            if matches!(self.panel,Panel::Details(i)|Panel::Groups(i)|Panel::New(Some(i)) if i>=self.db.games.len() || !self.db.visible(i))
            {
                self.panel = Panel::Closed
            }
        }
    }
    fn profile(&self, id: u64) -> Option<&steam::Profile> {
        self.local
            .as_ref()?
            .info
            .profiles
            .iter()
            .find(|p| p.id == id)
    }
    fn valid_name(&self) -> bool {
        let editing = match self.panel {
            Panel::EditCollection(c) => Some(c),
            _ => None,
        };
        self.db.org.can_name(&self.draft, editing)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tour_survives_scans_and_remembers_completion_or_skip() {
        let folder = std::env::temp_dir().join(format!("gj-tour-{}", std::process::id()));
        std::fs::create_dir(&folder).unwrap();
        let path = folder.join("settings.json");
        let mut app = App::local_at(Some(path.clone()));
        app.open_guide_if_needed(false);
        assert_eq!(app.panel, Panel::Welcome(Step::Welcome));
        let _ = app.update(Msg::Language(Language::English));
        let _ = app.update(Msg::Appearance(Appearance::Oled));
        assert!(!settings::Settings::load(&path).unwrap().welcome_done);
        let _ = app.update(Msg::MenuKey(Named::Enter));
        let _ = app.update(Msg::Scanned(Arc::new(steam::Snapshot::default())));
        assert_eq!(app.panel, Panel::Welcome(Step::Profiles));
        let _ = app.update(Msg::MenuKey(Named::ArrowRight));
        assert_eq!(app.panel, Panel::Welcome(Step::Library));
        let _ = app.update(Msg::MenuKey(Named::ArrowLeft));
        assert_eq!(app.panel, Panel::Welcome(Step::Profiles));
        let _ = app.update(Msg::MenuKey(Named::ArrowRight));
        let _ = app.update(Msg::MenuKey(Named::Enter));
        assert_eq!(app.panel, Panel::Closed);
        let mut again = App::local_at(Some(path.clone()));
        again.open_guide_if_needed(false);
        assert_eq!(again.panel, Panel::Closed);
        assert_eq!(again.prefs.appearance, Appearance::Oled);
        assert_eq!(again.prefs.language, Language::English);
        again.open_guide_if_needed(true);
        assert_eq!(again.panel, Panel::Welcome(Step::Welcome));
        let _ = again.update(Msg::Escape);
        assert!(settings::Settings::load(&path).unwrap().welcome_done);
        let mut inspect = App::local_at(Some(path.clone()));
        inspect.inspect();
        inspect.prefs.welcome_done = false;
        inspect.open_guide_if_needed(false);
        assert_eq!(inspect.panel, Panel::Closed);
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(folder).unwrap();
    }

    #[test]
    fn switching_languages_preserves_user_input_and_reformats_game_info() {
        let mut app = App::default();
        let _ = app.update(Msg::Search("North".into()));
        let _ = app.update(Msg::Star(app.db.games[0].id));
        let old = app.db.ids(&app.query);
        let saved_favorites = app.db.org.favorites.clone();
        let _ = app.update(Msg::Language(Language::English));
        assert_eq!(app.query, "North");
        assert_eq!(app.db.ids(&app.query), old);
        assert_eq!(app.db.games[0].size, "75 GB");
        assert_eq!(app.db.games[16].size, "0.5 GB");
        assert_eq!(app.db.games[0].last, "Today");
        assert_eq!(app.db.org.collections[0].name, "Play later");
        assert_eq!(steam::disk_size(1_500_000_000), "1.5 GB");
        app.db.org.collections[0].name = "На выходные".into();
        let _ = app.update(Msg::Language(Language::Russian));
        assert_eq!(app.db.games[0].last, "Сегодня");
        assert_eq!(app.db.org.collections[0].name, "На выходные");
        assert_eq!(app.db.org.favorites, saved_favorites);
    }

    #[test]
    fn inactive_and_hidden_profiles_cannot_import_from_guide() {
        let mut app = App::with_library(Library::empty());
        let mut local = Local::default();
        local.info.active = Some(1);
        for id in [1, 2] {
            local.info.profiles.push(steam::Profile {
                id,
                name: format!("P{id}"),
            });
        }
        app.local = Some(local);
        app.panel = Panel::Welcome(Step::Profiles);
        app.prefs.hidden.insert(1);
        for id in [1, 2] {
            let _ = app.update(Msg::Import(id));
            assert!(!app.local.as_ref().unwrap().importing);
        }
        app.prefs.hidden.clear();
        // Tasks are not executed in this unit test.
        let _ = app.update(Msg::Import(1));
        assert!(app.local.as_ref().unwrap().importing);
        let _ = app.update(Msg::Language(Language::English));
        assert_eq!(
            app.local.as_ref().unwrap().import_notice().as_deref(),
            Some("Fetching games from Steam…")
        );
        let _ = app.update(Msg::Imported(1, Err(licenses::ImportError::Save)));
        assert_eq!(app.panel, Panel::Welcome(Step::Profiles));
        assert_eq!(
            app.local.as_ref().unwrap().import_notice().as_deref(),
            Some("Couldn’t save the list on this PC.")
        );
        let _ = app.update(Msg::Escape);
        assert_eq!(app.panel, Panel::Closed);
    }

    #[test]
    fn friend_codes_are_account_numbers_for_public_individual_users_only() {
        const BASE: u64 = 76_561_197_960_265_728;
        assert_eq!(friend_code(76_561_198_000_000_001), Some(39_734_273));
        assert_eq!(friend_code(BASE + 1), Some(1));
        assert_eq!(friend_code(BASE + u64::from(u32::MAX)), Some(u32::MAX));
        for id in [0, BASE - 1, BASE, BASE + (1 << 32), u64::MAX] {
            assert_eq!(friend_code(id), None);
        }
    }

    #[test]
    fn copying_requires_an_explicit_visible_account_and_resets_on_exit() {
        let a = 76_561_198_000_000_001;
        let b = a + 1;
        let mut app = App::default();
        let _ = app.update(Msg::Show(Panel::Steam));
        assert_eq!(app.update(Msg::CopyFriendCode(a)).units(), 0);
        let mut local = Local::default();
        local.info.profiles = [a, b, 0]
            .into_iter()
            .map(|id| steam::Profile {
                id,
                name: "Игрок".into(),
            })
            .collect();
        local.info.active = Some(a);
        app.local = Some(local);
        for id in [0, b + 1] {
            assert_eq!(app.update(Msg::CopyFriendCode(id)).units(), 0);
        }
        // Inspect and drop the commands without touching the actual clipboard.
        for id in [a, b] {
            assert_eq!(app.update(Msg::CopyFriendCode(id)).units(), 1);
            assert_eq!(app.copied_friend, Some(id));
        }
        let _ = app.update(Msg::Hide(b));
        assert_eq!(app.copied_friend, None);
        assert_eq!(app.update(Msg::CopyFriendCode(b)).units(), 0);
        let _ = app.update(Msg::CopyFriendCode(a));
        let _ = app.update(Msg::Escape);
        assert_eq!(app.copied_friend, None);
        assert_eq!(app.update(Msg::CopyFriendCode(a)).units(), 0);
    }

    #[test]
    fn appearance_changes_preserve_search_and_filter() {
        let mut app = App::default();
        for msg in [
            Msg::Filter(Filter::Installed),
            Msg::Search("ridgeway".into()),
            Msg::Menu(1),
            Msg::Sidebar(false),
            Msg::Show(Panel::Appearance),
            Msg::Appearance(Appearance::Oled),
            Msg::Typeface(Typeface::Inter),
            Msg::Density(Density::Standard),
            Msg::Search("hidden input".into()),
        ] {
            let _ = app.update(msg);
        }
        assert!(app.menu.is_none());
        assert!(!app.prefs.sidebar);
        assert_eq!(app.prefs.appearance, Appearance::Oled);
        assert_eq!(app.prefs.typeface, Typeface::Inter);
        assert_eq!(app.prefs.density, Density::Standard);
        assert_eq!(app.panel, Panel::Appearance);
        assert_eq!(app.db.filter, Filter::Installed);
        assert_eq!(app.query, "ridgeway");
    }

    #[test]
    fn background_refresh_keeps_the_selected_settings_page() {
        let mut app = App {
            local: Some(Local::default()),
            ..App::default()
        };
        for page in [
            Panel::Options,
            Panel::Appearance,
            Panel::Library,
            Panel::Steam,
            Panel::About,
        ] {
            let _ = app.update(Msg::Show(page));
            let _ = app.update(Msg::Scanned(Arc::new(steam::Snapshot::default())));
            assert_eq!(app.panel, page);
        }
    }

    #[test]
    fn menu_shortcuts_do_not_reset_the_library() {
        let mut app = App::default();
        for msg in [
            Msg::Filter(Filter::Installed),
            Msg::Search("demo".into()),
            Msg::ToggleMenu,
            Msg::MenuKey(Named::ArrowRight),
            Msg::MenuKey(Named::ArrowDown),
            Msg::MenuKey(Named::Enter),
        ] {
            let _ = app.update(msg);
        }
        assert!(app.prefs.list);
        assert!(app.menu.is_none());
        assert_eq!(app.db.filter, Filter::Installed);
        assert_eq!(app.query, "demo");
        let _ = app.update(Msg::Menu(2));
        let _ = app.update(Msg::MenuHover(3));
        assert_eq!(app.menu, Some(3));
        let _ = app.update(Msg::Escape);
        assert!(app.menu.is_none());
        assert_eq!(app.query, "demo");
        let _ = app.update(Msg::CoverSize(CoverSize::Small));
        assert!(!app.prefs.list);
        let _ = app.update(Msg::Menu(0));
        let _ = app.update(Msg::MenuKey(Named::Enter));
        assert_eq!(app.panel, Panel::Options);
        assert!(app.menu.is_none());
    }
    #[test]
    fn old_click_cannot_select_another_game_after_a_reorder() {
        let mut app = App::default();
        let click = Msg::Select(1).bind_revision(app.library_revision);
        app.db.games.swap(1, 2);
        app.library_revision += 1;
        let _ = app.update(click);
        assert_eq!(app.panel, Panel::Closed);
        let _ = app.update(Msg::Select(1).bind_revision(app.library_revision));
        assert_eq!(app.panel, Panel::Details(1));
    }

    #[test]
    fn stale_card_clicks_cannot_reopen_removed_games() {
        let mut app = App::default();
        let i = app.db.games.len() - 1;
        app.db.games.pop();
        for msg in [
            Msg::Select(i),
            Msg::Show(Panel::Details(i)),
            Msg::Show(Panel::Pick(i)),
            Msg::Show(Panel::Groups(i)),
            Msg::Show(Panel::Demo(i)),
            Msg::Show(Panel::New(Some(i))),
            Msg::Owner(i, 1),
            Msg::Choose(i, 2),
        ] {
            let _ = app.update(msg);
            assert_eq!(app.panel, Panel::Closed);
            let _ = app.view();
        }
    }
    #[test]
    fn change_owner_and_return_to_library() {
        let mut app = App::default();
        for msg in [
            Msg::Filter(Filter::Account(1)),
            Msg::Select(0),
            Msg::Owner(0, 2),
        ] {
            let _ = app.update(msg);
        }
        assert_eq!(app.db.owner(0), Some(2));
        assert_eq!(app.panel, Panel::Details(0));
        let _ = app.update(Msg::Escape);
        assert_eq!(app.panel, Panel::Closed);
        let _ = app.update(Msg::Layout(true));
        let _ = app.update(Msg::Select(2));
        assert!(app.prefs.list);
        assert_eq!(app.selected, 2);
        assert_eq!(app.panel, Panel::Closed);
    }
    #[test]
    fn collection_and_favorites() {
        let mut app = App::default();
        for msg in [
            Msg::Show(Panel::New(Some(2))),
            Msg::Draft("  Вечер ".into()),
            Msg::Create(Some(2)),
            Msg::Star(app.db.games[2].id),
        ] {
            let _ = app.update(msg);
        }
        assert_eq!(
            app.db.org.collections[3],
            organization::Collection::new("Вечер", [app.db.games[2].id])
        );
        assert!(!app.db.starred(2));
        let _ = app.update(Msg::Assign(app.db.games[2].id, 3));
        assert!(app.db.org.collections[3].games.is_empty());
        for name in ["вечер", "   "] {
            let _ = app.update(Msg::Draft(name.into()));
            let _ = app.update(Msg::Create(None));
        }
        assert_eq!(app.db.org.collections.len(), 4);
    }
    #[test]
    fn tray_routing_is_explicit_and_unavailable_tray_falls_back() {
        use desktop::{Destination::*, Reason::*};
        let mut a = App::default();
        for available in [true, false] {
            assert_eq!(a.destination(Minimize, available), Taskbar);
            assert_eq!(a.destination(Game, available), Taskbar);
        }
        assert_eq!(a.destination(Close, true), Tray);
        assert_eq!(a.destination(Close, false), Taskbar);
        a.local = Some(Local {
            importing: true,
            ..Default::default()
        });
        assert_eq!(a.destination(Close, true), Tray);
        assert_eq!(a.destination(ToTray, true), Tray);
        a.prefs.close_to_tray = false;
        assert_eq!(a.destination(ToTray, true), Tray);
        assert_eq!(a.destination(ToTray, false), Taskbar);
        a.prefs.minimize_after_game = false;
        assert_eq!(a.destination(Game, true), Keep);
        assert_eq!(a.destination(Close, true), Exit);
        assert_eq!(a.destination(Minimize, true), Taskbar);
    }
    #[test]
    fn old_tray_preferences_do_not_change_the_new_title_bar() {
        use desktop::{Destination::*, Reason::*};
        for value in [true, false] {
            let mut a = App::default();
            let json = format!(
                r#"{{"minimize_tray":{value},"game_tray":{value},"appearance":"Oled","steam_tray":false}}"#
            );
            a.prefs = serde_json::from_str(&json).unwrap();
            assert_eq!(a.destination(Minimize, true), Taskbar);
            assert_eq!(a.destination(Close, true), Tray);
            assert_eq!(
                a.destination(Game, true),
                if value { Taskbar } else { Keep }
            );
            assert_eq!(a.prefs.appearance, Appearance::Oled);
            assert!(!a.prefs.steam_tray);
            let saved = serde_json::to_string(&a.prefs).unwrap();
            assert!(!saved.contains("minimize_tray"));
            assert!(!saved.contains("game_tray"));
            assert_eq!(
                serde_json::from_str::<settings::Settings>(&saved)
                    .unwrap()
                    .minimize_after_game,
                value
            );
        }
    }
    #[test]
    fn reset_query_preserves_layout() {
        let mut app = App::default();
        for msg in [
            Msg::Fold(2),
            Msg::Toggle(1),
            Msg::Resume(0),
            Msg::Search("ridgeway".into()),
        ] {
            let _ = app.update(msg);
        }
        assert_eq!(app.db.ids(&app.query), [22]);
        let _ = app.update(Msg::Escape);
        assert_eq!(app.db.ids(&app.query).len(), 24);
        assert!(app.prefs.folded[2]);
        assert!(!app.prefs.enabled[1]);
        assert_eq!(app.prefs.resume, 0);
    }
}
