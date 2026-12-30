//! Window lifetime for the launcher. Closing the last iced window frees its
//! graphics compositor. The Rust library, selection and pending transfers remain.
use crate::{App, INITIAL_SIZE, Msg, frame, notification};
use iced::{
    Point, Rectangle, Size, Task, Vector,
    advanced::widget::{Id, Operation, operate, operation},
    widget::operation as widgets,
    window,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Close,
    ToTray,
    Minimize,
    Game,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Destination {
    Tray,
    Taskbar,
    Keep,
    Exit,
}
#[derive(Default)]
pub struct Desktop {
    pub bridge: Option<notification::Bridge>,
    pub position: Option<Point>,
    pub restoring: bool,
    pending: bool,
    scroll: f32,
    pub measuring: bool,
    pub at_login: bool,
    pub start_in_tray: bool,
    pub startup: crate::startup::Mode,
    pub startup_error: bool,
}

fn measure_commands() -> Task<Msg> {
    use iced::futures::channel::mpsc;
    use std::io::BufRead;
    let (send, input) = mpsc::unbounded();
    std::thread::spawn(move || {
        for command in std::io::stdin().lock().lines().map_while(Result::ok) {
            let message = match command.trim() {
                "tray" => Msg::Park(Reason::Close),
                "minimize" => Msg::Park(Reason::Minimize),
                "game" => Msg::Park(Reason::Game),
                "restore" => Msg::Notification(notification::Event::Restore),
                "exit" => break,
                _ => continue,
            };
            if send.unbounded_send(message).is_err() {
                return;
            }
        }
        let _ = send.unbounded_send(Msg::Quit);
    });
    Task::run(input, |message| message)
}

// Read the position once before parking. An on_scroll subscription would cause
// a costly rerender of the whole library on each animation frame.
struct Scroll(f32);
impl Operation<f32> for Scroll {
    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation<f32>)) {
        visit(self);
    }
    fn scrollable(
        &mut self,
        id: Option<&Id>,
        _: Rectangle,
        _: Rectangle,
        translation: Vector,
        _: &mut dyn operation::Scrollable,
    ) {
        if id == Some(&Id::new("games")) {
            self.0 = translation.y.max(0.);
        }
    }
    fn finish(&self) -> operation::Outcome<f32> {
        operation::Outcome::Some(self.0)
    }
}
impl App {
    pub fn boot() -> (Self, Task<Msg>) {
        let bridge = notification::connect();
        if matches!(bridge, notification::Instance::Activated) {
            return (Self::default(), iced::exit());
        }
        let (mut app, initial) = Self::start();
        let receiver = match bridge {
            notification::Instance::Primary(active, events) => {
                active.steam_enabled(app.local.is_some() && !app.local_only());
                app.desktop.bridge = Some(active);
                Task::run(events, Msg::Notification)
            }
            _ => Task::none(),
        };
        // Timing controls read only redirected input for generated demo libraries.
        app.desktop.measuring = app.local.is_none()
            && matches!(app.db.games.len(), 300 | 1000)
            && std::env::args_os().any(|a| a == "--measure");
        let probe = if app.desktop.measuring {
            measure_commands()
        } else {
            Task::none()
        };
        let parked = app.desktop.start_in_tray
            && app.panel == crate::Panel::Closed
            && !app.save_error
            && app.desktop.bridge.as_ref().is_some_and(|b| b.place());
        let window = if parked {
            Task::none()
        } else {
            app.show_library()
        };
        (app, Task::batch([window, initial, receiver, probe]))
    }

    fn show_library(&mut self) -> Task<Msg> {
        if let Some(id) = self.window {
            self.desktop.pending = false;
            if self.desktop.measuring {
                println!("visible");
            }
            return Task::batch([window::minimize(id, false), window::gain_focus(id)]);
        }
        let icon = ::image::load_from_memory(include_bytes!("../assets/icon.png"))
            .ok()
            .and_then(|image| {
                window::icon::from_rgba(image.to_rgba8().into_raw(), image.width(), image.height())
                    .ok()
            });
        let (id, task) = window::open(window::Settings {
            decorations: false,
            exit_on_close_request: false,
            platform_specific: window::settings::PlatformSpecific {
                corner_preference: window::settings::platform::CornerPreference::Round,
                ..Default::default()
            },
            size: if self.maximized {
                INITIAL_SIZE
            } else {
                self.size
            },
            maximized: self.maximized,
            position: self
                .desktop
                .position
                .map_or(window::Position::Centered, window::Position::Specific),
            min_size: Some(Size::new(820., 560.)),
            icon,
            ..Default::default()
        });
        self.window = Some(id);
        task.discard()
    }
    pub fn native_event(&mut self, event: notification::Event) -> Task<Msg> {
        use crate::{Filter, Panel, notification::Event};
        if event == Event::Exit {
            return self.quit();
        }
        if event == Event::Steam
            && self.local.is_some()
            && !self.local_only()
            && self.launch.is_none()
        {
            self.keep_steam_open();
            return Task::perform(async { crate::launch::open_client() }, Msg::SteamOpened);
        }
        if self.can_run_parked(event) {
            let task = self.tray_dispatch(event);
            self.refresh_tray();
            return task;
        }
        if self.window.is_none() {
            self.desktop.restoring = true;
        }
        let show = self.show_library();
        // Keep ongoing actions and unsaved dialogs intact.
        if self.launch.is_some()
            || !matches!(
                self.panel,
                Panel::Closed | Panel::Downloads | Panel::Details(_)
            )
        {
            return show;
        }
        let action = match event {
            Event::Settings => self.update(Msg::Show(Panel::Options)),
            Event::Game(..) | Event::Profile(_) => self.tray_dispatch(event),
            Event::Recent => {
                let Some(i) = self.db.recent(self.local.is_some()) else {
                    return Task::batch([show, self.update(Msg::Filter(Filter::All))]);
                };
                Task::batch([
                    self.update(Msg::Filter(Filter::All)),
                    self.update(Msg::Show(Panel::Details(i))),
                ])
            }
            Event::Accounts if self.local.is_some() => self.update(Msg::Show(Panel::Steam)),
            Event::Accounts => self.update(Msg::Show(Panel::Navigation)),
            Event::Favorites => self.update(Msg::Filter(Filter::Starred)),
            Event::Downloads => self.update(Msg::Show(Panel::Downloads)),
            _ => Task::none(),
        };
        Task::batch([show, action])
    }
    pub fn opened(&mut self, id: window::Id, size: Size, position: Option<Point>) -> Task<Msg> {
        if self.window != Some(id) {
            return Task::none();
        }
        self.size = size;
        if !self.maximized {
            self.desktop.position = position;
        }
        window::run(id, frame::install).map(move |ready| Msg::FrameReady(id, ready))
    }
    pub fn window_ready(&mut self, id: window::Id, installed: bool) -> Task<Msg> {
        if self.window != Some(id) {
            return Task::none();
        }
        let fallback = if installed {
            Task::none()
        } else {
            window::toggle_decorations(id)
        };
        if self.desktop.measuring {
            println!("visible");
        }
        if !self.desktop.restoring {
            return fallback;
        }
        self.desktop.restoring = false;
        if let Some(icon) = &self.desktop.bridge {
            icon.remove();
        }
        let scroll = widgets::scroll_to(
            "games",
            widgets::AbsoluteOffset {
                x: 0.,
                y: self.desktop.scroll,
            },
        );
        Task::batch([
            fallback,
            scroll,
            window::gain_focus(id),
            self.update(Msg::Recheck),
        ])
    }
    pub fn destination(&self, reason: Reason, available: bool) -> Destination {
        match reason {
            Reason::Minimize => Destination::Taskbar,
            Reason::Game if self.prefs.minimize_after_game => Destination::Taskbar,
            Reason::Game => Destination::Keep,
            Reason::Close if !self.prefs.close_to_tray => Destination::Exit,
            Reason::Close | Reason::ToTray if available => Destination::Tray,
            Reason::Close | Reason::ToTray => Destination::Taskbar,
        }
    }

    pub fn park(&mut self, reason: Reason) -> Task<Msg> {
        if self.desktop.measuring
            && reason == Reason::Game
            && let Some(game) = self.db.games.get(1)
        {
            self.db.record_launch(game.id);
        }
        let Some(id) = self.window else {
            return Task::none();
        };
        if self.desktop.pending || self.desktop.restoring {
            return Task::none();
        }
        self.menu = None;
        self.dropdown = None;
        self.cursor = None;
        match self.destination(reason, self.desktop.bridge.is_some()) {
            Destination::Exit => self.quit(),
            Destination::Keep => Task::none(),
            Destination::Taskbar => {
                if self.desktop.measuring {
                    println!("minimized");
                }
                window::minimize(id, true)
            }
            Destination::Tray => {
                self.desktop.pending = true;
                operate(Scroll(0.)).map(move |offset| Msg::ParkReady(id, offset))
            }
        }
    }
    pub fn finish_park(&mut self, id: window::Id, offset: f32) -> Task<Msg> {
        if self.window != Some(id) || !std::mem::take(&mut self.desktop.pending) {
            return Task::none();
        }
        let Some(bridge) = &self.desktop.bridge else {
            return window::minimize(id, true);
        };
        self.refresh_tray();
        if !bridge.place() {
            bridge.remove();
            if self.desktop.measuring {
                println!("tray-unavailable");
            }
            return window::minimize(id, true);
        }
        self.motion.reset();
        self.motion.anchor = offset;
        self.desktop.scroll = offset;
        self.window = None;
        self.art.clear();
        if self.desktop.measuring {
            println!("parked");
        }
        Task::batch([window::close(id), self.wake_downloads()])
    }
}
