//! Observe local activity and downloads on a single worker. While idle with
//! a window, only the foreground AppID is checked. In the tray the worker
//! waits for a new request unless there are active transfers.
use crate::{
    App, Msg, Panel,
    launch::Action,
    transfers::{Monitor, Phase, Transfer},
};
use iced::{
    Task,
    futures::{SinkExt, channel::mpsc as stream},
};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

// Session history survives language changes. Resolve labels at display time.
const INSTALLED: &str = "Установлено";
const REMOVED: &str = "Удалено с ПК";
const UNCONFIRMED: &str = "Steam не подтвердил действие";
const UNKNOWN: &str = "Нет данных Steam";
const INTERRUPTED: &str = "Операция прервана";
const WATCH_ERROR: &str = "Не удалось включить наблюдение за загрузками.";
const FAILED: &str = "Нет ответа Steam. Проверьте очередь. Если действие не началось, выберите «Через Steam» в настройках GameJetty в разделе Steam.";

pub(crate) fn message(status: &'static str) -> &'static str {
    match status {
        INSTALLED => crate::tr!(INSTALLED, "Installed"),
        REMOVED => crate::tr!(REMOVED, "Uninstalled"),
        UNCONFIRMED => crate::tr!(UNCONFIRMED, "Steam didn’t confirm the request"),
        UNKNOWN => crate::tr!(UNKNOWN, "No data from Steam"),
        INTERRUPTED => crate::tr!(INTERRUPTED, "Operation interrupted"),
        WATCH_ERROR => crate::tr!(WATCH_ERROR, "Couldn’t start monitoring downloads."),
        FAILED => crate::tr!(
            FAILED,
            "No response from Steam. Check the queue. If the operation hasn’t started, select “Via Steam” in Settings → Steam."
        ),
        _ => crate::launch::message(status),
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Pending {
    pub action: Action,
    pub quick: bool,
    pub tray_user: Option<u64>,
    since: Instant,
}
/// Only a confirmed GameJetty launch can arm the one-shot exit action.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct ExitWatch {
    app: u32,
    user: u64,
    since: Instant,
}
impl ExitWatch {
    pub fn new(app: u32, user: u64) -> Self {
        Self {
            app,
            user,
            since: Instant::now(),
        }
    }
    fn decision(
        self,
        same_user: bool,
        playing: bool,
        different_game: bool,
        visible: bool,
        elapsed: Duration,
    ) -> Option<bool> {
        if !same_user || different_game || (playing && visible && elapsed >= Duration::from_secs(3))
        {
            Some(false)
        } else if playing {
            None
        } else {
            Some(true)
        }
    }
    fn check(self) -> Option<bool> {
        let foreground = crate::activity::running_app();
        let same = crate::steam::active_user() == Some(self.user);
        let playing = foreground == self.app || crate::activity::launched(self.app);
        self.decision(
            same,
            playing,
            foreground != 0 && foreground != self.app,
            playing && crate::launch::tray::visible(),
            self.since.elapsed(),
        )
    }
}
#[derive(Default)]
pub(crate) struct Downloads {
    pub exit_watch: Option<ExitWatch>,
    pub items: Vec<Transfer>,
    pub waiting: BTreeMap<u32, Pending>,
    pub recent: Vec<(u32, &'static str)>,
    pub error: Option<&'static str>,
    worker: Option<mpsc::Sender<Watch>>,
    pub refresh_due: bool,
    missing_since: BTreeMap<u32, Instant>,
    pub refreshing: bool,
}
#[derive(Clone)]
struct Watch {
    roots: Vec<PathBuf>,
    watch: bool,
    launches: bool,
    exit: Option<ExitWatch>,
}

impl Downloads {
    // Opt-in preview only in --demo, with no Steam connection or worker.
    pub fn demo(&mut self) {
        self.items = vec![
            Transfer {
                id: 3_100_000_006,
                phase: Phase::Downloading,
                done: 32_000_000_000,
                total: Some(50_000_000_000),
                speed: Some(24_000_000),
                eta: Some(750),
            },
            Transfer {
                id: 3_100_000_016,
                phase: Phase::Queued,
                done: 0,
                total: None,
                speed: None,
                eta: None,
            },
        ];
    }
    pub fn busy(&self, id: u32) -> bool {
        self.waiting.contains_key(&id) || self.items.iter().any(|d| d.id == id)
    }
    fn finish(&mut self, id: u32, label: &'static str) {
        self.recent.retain(|(app, _)| *app != id);
        self.recent.insert(0, (id, label));
        self.recent.truncate(5);
    }
    fn reconcile(&mut self, m: &Monitor, now: Instant) -> Option<u64> {
        let mut hide = None;
        let active = |id| m.items.iter().any(|t| t.id == id);
        let mut results = Vec::new();
        self.waiting.retain(|&id, p| {
            let Pending {
                action,
                since,
                quick,
                tray_user,
            } = *p;
            if let Some(t) = m.items.iter().find(|t| t.id == id) {
                if (action == Action::Uninstall) == (t.phase == Phase::Removing) {
                    hide = tray_user.or(hide);
                }
                return false;
            }
            if m.installed(id) == Some(action == Action::Install) {
                hide = tray_user.or(hide);
                results.push((
                    id,
                    if action == Action::Install {
                        INSTALLED
                    } else {
                        REMOVED
                    },
                ));
                self.refresh_due = true;
                return false;
            }
            if now.saturating_duration_since(since)
                >= Duration::from_secs(if quick { 20 } else { 90 })
            {
                if quick {
                    self.error = Some(FAILED);
                }
                results.push((id, UNCONFIRMED));
                return false;
            }
            true
        });
        self.missing_since
            .retain(|&id, _| !active(id) && m.installed(id).is_none());
        let mut next = m.items.clone();
        for previous in &self.items {
            if active(previous.id) {
                continue;
            }
            let removing = previous.phase == Phase::Removing;
            match m.installed(previous.id) {
                None => {
                    // A manifest can briefly disappear while being replaced.
                    let since = self.missing_since.entry(previous.id).or_insert(now);
                    if now.saturating_duration_since(*since) >= Duration::from_secs(10) {
                        self.missing_since.remove(&previous.id);
                        results.push((previous.id, UNKNOWN));
                        continue;
                    }
                    let mut last = previous.clone();
                    last.speed = None;
                    last.eta = None;
                    next.push(last);
                }
                Some(installed) => {
                    self.refresh_due = true;
                    let label = match (removing, installed) {
                        (false, true) => INSTALLED,
                        (true, false) => REMOVED,
                        _ => INTERRUPTED,
                    };
                    results.push((previous.id, label));
                }
            }
        }
        for (id, label) in results {
            self.finish(id, label);
        }
        self.recent.retain(|(id, _)| !active(*id));
        self.items = next;
        hide
    }
}

impl App {
    fn needs_download_watch(&self) -> bool {
        (self.panel == Panel::Downloads && self.window.is_some())
            || !self.downloads.waiting.is_empty()
            || !self.downloads.items.is_empty()
            || (self.downloads.refresh_due && self.can_refresh_downloads())
    }

    pub(crate) fn wake_downloads(&mut self) -> Task<Msg> {
        let Some(local) = &self.local else {
            return Task::none();
        };
        if local.info.folders.is_empty() {
            return Task::none();
        }
        let watch = Watch {
            roots: local.info.folders.clone(),
            watch: self.needs_download_watch(),
            launches: self.window.is_some(),
            exit: self.downloads.exit_watch,
        };
        if let Some(worker) = &self.downloads.worker
            && worker.send(watch.clone()).is_ok()
        {
            return Task::none();
        }
        let (send, receive) = mpsc::channel();
        let (mut output, input) = stream::channel(1);
        // Keep the worker off iced's executor so a slow disk cannot delay input.
        let started = std::thread::Builder::new()
            .name("steam-downloads".into())
            .spawn(move || {
                let mut monitor = Monitor::default();
                let mut config = watch;
                let mut running = 0;
                loop {
                    while let Ok(update) = receive.try_recv() {
                        config = update;
                    }
                    let mut started = None;
                    if config.launches {
                        let current = crate::activity::running_app();
                        if current != running && current != 0 {
                            started = crate::steam::active_user().map(|user| (current, user));
                        }
                        running = current;
                    }
                    monitor.poll(&config.roots);
                    if iced::futures::executor::block_on(
                        output.send(Msg::Transfers(Arc::new(monitor.clone()), started)),
                    )
                    .is_err()
                    {
                        break;
                    }
                    let idle = !config.watch && monitor.items.is_empty();
                    if idle && !config.launches && config.exit.is_none() {
                        let Ok(update) = receive.recv() else { break };
                        config = update;
                        continue;
                    }
                    let delay = if idle {
                        2000
                    } else if monitor.items.is_empty() {
                        1000
                    } else {
                        750
                    };
                    // No manifest scan or UI message on an unchanged, idle client.
                    loop {
                        match receive.recv_timeout(Duration::from_millis(delay)) {
                            Ok(update) => config = update,
                            Err(mpsc::RecvTimeoutError::Disconnected) => return,
                            Err(mpsc::RecvTimeoutError::Timeout) => {
                                if let Some(w) = config.exit
                                    && let Some(hide) = w.check()
                                {
                                    config.exit = None;
                                    if iced::futures::executor::block_on(
                                        output.send(Msg::GameEnded(w, hide)),
                                    )
                                    .is_err()
                                    {
                                        return;
                                    }
                                }
                                if idle
                                    && (config.launches || config.exit.is_some())
                                    && crate::activity::running_app() == running
                                {
                                    continue;
                                }
                            }
                        }
                        break;
                    }
                }
            });
        if started.is_err() {
            self.downloads.error = Some(WATCH_ERROR);
            return Task::none();
        }
        self.downloads.worker = Some(send);
        Task::run(input, |msg| msg)
    }

    pub(crate) fn exit_observed(&mut self, watch: ExitWatch, hide: bool) -> Task<Msg> {
        if self.downloads.exit_watch != Some(watch) {
            return Task::none();
        }
        self.downloads.exit_watch = None;
        let action = if hide && self.prefs.hides(crate::settings::HideSteam::Exit) {
            self.tray_after(Some(watch.user))
        } else {
            Task::none()
        };
        Task::batch([action, self.wake_downloads()])
    }

    pub(crate) fn storage_sent(&mut self, id: u32, action: Action, quick: bool, user: Option<u64>) {
        self.downloads.recent.retain(|(app, _)| *app != id);
        self.downloads.waiting.insert(
            id,
            Pending {
                action,
                since: Instant::now(),
                quick,
                tray_user: user.filter(|_| self.prefs.hides(action.hide_event())),
            },
        );
        self.downloads.error = None;
    }
    pub(crate) fn can_refresh_downloads(&self) -> bool {
        self.launch.is_none()
            && self.changing_art.is_none()
            && self.menu.is_none()
            && self.dropdown.is_none()
            && matches!(
                self.panel,
                Panel::Closed | Panel::Downloads | Panel::Details(_)
            )
    }
    pub(crate) fn update_downloads(
        &mut self,
        monitor: &Monitor,
        launch: Option<(u32, u64)>,
    ) -> Task<Msg> {
        // Only update play times. Preserve every panel, selected account and
        // game index, even while the user is entering a collection name.
        let mut new_activity = false;
        if let Some((id, user)) = launch
            && self.profile(user).is_some()
            && !self.prefs.hidden.contains(&user)
        {
            self.db.record_launch(id);
            new_activity = true;
        }
        for g in &mut self.db.games {
            if g.installed
                && let Some(played) = monitor.played(g.id)
            {
                new_activity |= played > g.played;
                g.played = g.played.max(played);
            }
        }
        let safe = self.can_refresh_downloads();
        let d = &mut self.downloads;
        let before = (!d.waiting.is_empty(), !d.items.is_empty(), d.refresh_due);
        let changed_jobs = self.window.is_none()
            && (d
                .items
                .iter()
                .map(|t| t.id)
                .ne(monitor.items.iter().map(|t| t.id))
                || !d.waiting.is_empty());
        let had_error = d.error.is_some();
        let hide = d.reconcile(monitor, Instant::now());
        if !had_error && d.error.is_some() {
            self.diagnostics.add(crate::diagnostics::Issue::Transfer);
        }
        if d.refresh_due
            && safe
            && self
                .local
                .as_ref()
                .is_some_and(|l| !l.scanning && !l.importing)
        {
            d.refresh_due = false;
            d.refreshing = true;
            return Task::batch([self.tray_after(hide), self.update(Msg::Refresh)]);
        }
        let changed = before != (!d.waiting.is_empty(), !d.items.is_empty(), d.refresh_due);
        if self.window.is_none() && (new_activity || changed_jobs || changed) {
            self.refresh_tray();
        }
        let tray = self.tray_after(hide);
        if changed {
            return Task::batch([tray, self.wake_downloads()]);
        }
        tray
    }
    pub(crate) fn transfer_visible(&self, id: u32) -> bool {
        self.db.games.iter().find(|g| g.id == id).is_some_and(|g| {
            g.access.is_empty()
                || g.access
                    .iter()
                    .any(|(i, a)| !a.hidden && !self.db.hidden.contains(i))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn external_launch_does_not_change_open_game_or_use_hidden_profiles() {
        let mut local = crate::Local::default();
        local.info.profiles.push(crate::steam::Profile {
            id: 2,
            name: "Игрок".into(),
        });
        let mut app = App {
            local: Some(local),
            panel: Panel::Details(0),
            query: "north".into(),
            ..App::default()
        };
        let target = app.db.games[1].id;
        let old_owner = app.db.games[1].default;
        let signal = |user| Msg::Transfers(Arc::new(Monitor::default()), Some((target, user)));
        app.prefs.hidden.insert(2);
        let _ = app.update(signal(2));
        let _ = app.update(signal(99));
        assert_eq!(app.db.recent(true), None);
        app.prefs.hidden.remove(&2);
        let _ = app.update(signal(2));
        assert_eq!(app.db.recent(true), Some(1));
        assert_eq!(app.db.ids("")[0], 1);
        assert_eq!(app.db.games[1].default, old_owner);
        assert_eq!(app.panel, Panel::Details(0));
        assert_eq!(app.query, "north");
    }

    #[test]
    fn focus_refresh_merges_last_played_from_changed_manifest_only() {
        let root = std::env::temp_dir().join(format!("gj-played-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let apps = root.join("steamapps");
        std::fs::create_dir_all(apps.join("common/Test")).unwrap();
        let file = apps.join("appmanifest_570.acf");
        let mut app = App {
            local: Some(crate::Local::default()),
            panel: Panel::New(Some(0)),
            draft: "Новая подборка".into(),
            ..App::default()
        };
        app.db.games[0].played = 100;
        app.db.games[1].id = 570;
        let mut m = Monitor::default();
        let poll = |m: &mut Monitor, app: &mut App| {
            m.poll(std::slice::from_ref(&root));
            let _ = app.update(Msg::Transfers(Arc::new(m.clone()), None));
            app.db.recent(true)
        };
        let write = |played: u64| {
            std::fs::write(&file, format!(
            r#""AppState" {{ "appid" "570" "StateFlags" "4" "installdir" "Test" "LastPlayed" "{played}" }}"#
        )).unwrap()
        };
        write(0);
        assert_eq!(poll(&mut m, &mut app), Some(0));
        write(101);
        assert_eq!(poll(&mut m, &mut app), Some(1));
        assert_eq!(poll(&mut m, &mut app), Some(1));
        assert_eq!(m.played(570), Some(101));
        write(90);
        assert_eq!(poll(&mut m, &mut app), Some(1));
        assert_eq!(app.db.games[1].played, 101);
        assert_eq!(app.panel, Panel::New(Some(0)));
        assert_eq!(app.draft, "Новая подборка");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn pending_rescan_sleeps_during_a_dialog_and_wakes_on_return() {
        let mut app = App {
            panel: Panel::Diagnostics,
            local: Some(crate::Local::default()),
            ..App::default()
        };
        app.downloads.refresh_due = true;
        assert!(!app.needs_download_watch());
        let _ = app.update(Msg::Show(Panel::Closed));
        assert!(app.needs_download_watch());
        let _ = app.update_downloads(&Monitor::default(), None);
        assert!(!app.downloads.refresh_due);
        assert!(app.local.as_ref().unwrap().scanning);
    }

    #[test]
    fn idle_download_panel_sleeps_in_tray_but_active_jobs_continue() {
        let mut app = App {
            panel: Panel::Downloads,
            window: Some(iced::window::Id::unique()),
            ..App::default()
        };
        assert!(app.needs_download_watch());
        app.window = None;
        assert!(!app.needs_download_watch());
        app.downloads.refresh_due = true;
        assert!(app.needs_download_watch());
    }
    #[test]
    fn unavailable_library_does_not_block_the_game_forever() {
        let start = Instant::now();
        let mut d = Downloads::default();
        d.items.push(Transfer {
            id: 10,
            phase: Phase::Downloading,
            done: 7,
            total: Some(10),
            speed: Some(1),
            eta: Some(3),
        });
        d.reconcile(&Monitor::default(), start);
        assert!(d.busy(10));
        assert_eq!(d.items[0].speed, None);
        d.reconcile(&Monitor::default(), start + Duration::from_secs(11));
        assert!(!d.busy(10));
        assert_eq!(d.recent, vec![(10, "Нет данных Steam")]);
    }
    #[test]
    fn hide_only_after_install_is_acknowledged_and_never_repeat() {
        let mut app = App::default();
        app.storage_sent(10, Action::Install, true, Some(123));
        let mut monitor = Monitor::default();
        assert_eq!(app.downloads.reconcile(&monitor, Instant::now()), None);
        monitor.items.push(Transfer {
            id: 10,
            phase: Phase::Queued,
            done: 0,
            total: None,
            speed: None,
            eta: None,
        });
        assert_eq!(app.downloads.reconcile(&monitor, Instant::now()), Some(123));
        assert_eq!(app.downloads.reconcile(&monitor, Instant::now()), None);
        app.storage_sent(10, Action::Install, false, Some(123));
        app.keep_steam_open();
        assert_eq!(app.downloads.reconcile(&monitor, Instant::now()), None);
        app.prefs.steam_tray = false;
        app.storage_sent(10, Action::Install, true, Some(123));
        assert_eq!(app.downloads.reconcile(&monitor, Instant::now()), None);
    }
    #[test]
    fn closing_a_game_respects_manual_windows_and_session_changes() {
        let w = ExitWatch::new(1, 2);
        let t = Duration::from_secs(4);
        assert_eq!(w.decision(true, true, false, false, t), None);
        assert_eq!(w.decision(true, true, false, true, t), Some(false));
        assert_eq!(w.decision(true, false, false, false, t), Some(true));
        assert_eq!(w.decision(false, false, false, false, t), Some(false));
        assert_eq!(w.decision(true, false, true, false, t), Some(false));
        let mut a = App::default();
        a.downloads.exit_watch = Some(w);
        a.keep_steam_open();
        assert!(a.downloads.exit_watch.is_none());
        assert_eq!(a.exit_observed(w, true).units(), 0);
    }
    #[test]
    fn uninstall_hides_only_after_manifest_is_really_gone() {
        let root = std::env::temp_dir().join(format!("gj-tray-delete-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let apps = root.join("steamapps");
        std::fs::create_dir_all(apps.join("common/Test")).unwrap();
        let file = apps.join("appmanifest_10.acf");
        std::fs::write(
            &file,
            r#""AppState" { "appid" "10" "StateFlags" "4" "installdir" "Test" }"#,
        )
        .unwrap();
        let mut monitor = Monitor::default();
        let mut app = App::default();
        app.storage_sent(10, Action::Uninstall, true, Some(123));
        monitor.poll(std::slice::from_ref(&root));
        assert_eq!(app.downloads.reconcile(&monitor, Instant::now()), None);
        std::fs::remove_file(file).unwrap();
        monitor.poll(std::slice::from_ref(&root));
        assert_eq!(app.downloads.reconcile(&monitor, Instant::now()), None);
        monitor.poll(std::slice::from_ref(&root));
        assert_eq!(app.downloads.reconcile(&monitor, Instant::now()), Some(123));
        assert_eq!(app.downloads.recent[0].1, "Удалено с ПК");
        assert_eq!(app.downloads.reconcile(&monitor, Instant::now()), None);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn no_confirmation_does_not_imply_success_or_retry() {
        let mut app = App::default();
        app.storage_sent(10, Action::Uninstall, true, Some(123));
        let monitor = Monitor::default();
        assert_eq!(
            app.downloads
                .reconcile(&monitor, Instant::now() + Duration::from_secs(21)),
            None
        );
        assert!(app.downloads.error.is_some());
        assert!(!app.downloads.busy(10));
        assert_eq!(app.downloads.recent[0].1, "Steam не подтвердил действие");
    }
    #[test]
    fn completing_during_collection_entry_defers_refresh() {
        let mut app = App {
            panel: Panel::New(Some(0)),
            draft: "Вечер".into(),
            local: Some(crate::Local {
                scanning: true,
                ..Default::default()
            }),
            ..Default::default()
        };
        app.downloads.refreshing = true;
        let _ = app.update(Msg::Scanned(Arc::new(crate::steam::Snapshot::default())));
        assert_eq!(app.draft, "Вечер");
        assert_eq!(app.panel, Panel::New(Some(0)));
        assert!(app.downloads.refresh_due);
        assert!(!app.local.unwrap().scanning);
    }
}
