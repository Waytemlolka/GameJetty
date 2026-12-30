use super::*;
use crate::licenses::ImportError;
use std::sync::atomic::AtomicBool;

type Import = std::result::Result<usize, ImportError>;
trait Client {
    fn connect(&self, stop: &AtomicBool) -> Result<u64>;
    fn remembered(&self, id: u64) -> bool;
    fn change(&self, from: u64, to: u64, stop: Option<&AtomicBool>) -> Result<()>;
    fn read(&self, id: u64, stop: &AtomicBool) -> Import;
}

// The list is frozen at consent. Unknown or hidden identities must not
// trigger imports, even if the user signs in during a restart.
fn collect(
    client: &impl Client,
    ids: &[u64],
    stop: &AtomicBool,
    mut progress: impl FnMut(Event),
) -> Result<()> {
    let original = client.connect(stop)?;
    if !ids.contains(&original) && !ids.is_empty() {
        return Err(CHANGED);
    }
    let mut active = original;
    let mut seen = std::collections::BTreeSet::new();
    let mut result = Ok(());
    for id in std::iter::once(original).chain(ids.iter().copied()) {
        if !seen.insert(id) {
            continue;
        }
        if stop.load(Ordering::Acquire) {
            break;
        }
        if id != original {
            if !client.remembered(original) || !client.remembered(id) {
                progress(Event::Manual(id));
                continue;
            }
            progress(Event::Switching(id));
            if stop.load(Ordering::Acquire) {
                break;
            }
            client.change(active, id, Some(stop))?;
            active = id;
        }
        if stop.load(Ordering::Acquire) {
            break;
        }
        progress(Event::Reading(id));
        let response = client.read(id, stop);
        if stop.load(Ordering::Acquire) {
            break;
        }
        progress(Event::Read(id, response));
        match response {
            Err(ImportError::AccountChanged) => return Err(CHANGED),
            Err(ImportError::Save) => {
                result = Err(crate::tr!(
                    "Не удалось сохранить библиотеку на ПК.",
                    "Could not save the library on this PC."
                ));
                break;
            }
            _ => (),
        }
    }
    // Cancellation stops new imports. Only restore from a verified session
    // we selected, with the normal activity and download guards still active.
    if active != original {
        progress(Event::Restoring);
        client.change(active, original, None)?;
    }
    if stop.load(Ordering::Acquire) {
        Err(CANCELLED)
    } else {
        result
    }
}

struct Steam {
    root: PathBuf,
    tray: bool,
}
impl Client for Steam {
    fn connect(&self, stop: &AtomicBool) -> Result<u64> {
        let root = &self.root;
        if stop.load(Ordering::Acquire) {
            return Err(CANCELLED);
        }
        let cold = !activity::client_running()? && current(root)?.is_none();
        if cold {
            start_client(root, None, false)?;
        }
        let mut last = None;
        let mut stable = 0;
        let deadline = Instant::now() + Duration::from_secs(100);
        while Instant::now() < deadline {
            if stop.load(Ordering::Acquire) {
                return Err(CANCELLED);
            }
            let signed_in = current(root)?;
            if signed_in != last {
                last = signed_in;
                stable = 0;
            }
            if let Some(id) = signed_in {
                stable += 1;
                if stable >= if cold { 12 } else { 5 } {
                    return Ok(id);
                }
            }
            thread::sleep(Duration::from_millis(400));
        }
        Err(SIGN_IN)
    }
    fn remembered(&self, id: u64) -> bool {
        steam::saved_selector(&self.root, id).is_some()
    }
    fn change(&self, from: u64, to: u64, stop: Option<&AtomicBool>) -> Result<()> {
        if client_root()? != self.root || current(&self.root)? != Some(from) {
            return Err(CHANGED);
        }
        if !self.remembered(to) {
            return Err(SIGN_IN);
        }
        let request = Request {
            action: Action::Change,
            user: to,
            original: Some(from),
            app: 0,
            tray: false,
            switch_tray: self.tray,
            quick: false,
            gate: Arc::new(AtomicU8::new(OPEN)),
        };
        switch_checked(&request, true, stop)?;
        wait_for_stable_session(&request, 9, stop)?;
        Ok(())
    }
    fn read(&self, id: u64, stop: &AtomicBool) -> Import {
        crate::licenses::sync_auto(id, stop)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Event {
    Connecting,
    Switching(u64),
    Reading(u64),
    Manual(u64),
    Read(u64, Import),
    Restoring,
    Done(Result<()>),
}

#[derive(Default)]
pub(crate) struct State {
    pub(crate) stop: Option<Arc<AtomicBool>>,
    pub(crate) stage: Option<Event>,
    pub(crate) total: usize,
    pub(crate) results: std::collections::BTreeMap<u64, Event>,
    pub(crate) checked: std::collections::BTreeSet<u64>,
    background: Option<(u64, Arc<AtomicBool>)>,
}

impl State {
    pub(crate) fn active(&self) -> bool {
        self.stop.is_some()
    }
    pub(crate) fn stopping(&self) -> bool {
        self.stop
            .as_ref()
            .is_some_and(|c| c.load(Ordering::Acquire))
    }
    pub(crate) fn cancel(&self) {
        if let Some(stop) = &self.stop {
            stop.store(true, Ordering::Release);
        }
    }
    pub(crate) fn refreshing(&self) -> bool {
        self.background.is_some()
    }
    pub(crate) fn stop_refresh(&self) {
        if let Some((_, cancel)) = &self.background {
            cancel.store(true, Ordering::Release);
        }
    }
    pub(crate) fn forget(&mut self, id: u64) {
        self.results.remove(&id);
        self.checked.remove(&id);
        self.stage = None;
    }
}

impl App {
    pub(crate) fn can_sync_all(&self) -> bool {
        self.local.as_ref().is_some_and(|l| {
            l.info.found
                && !l.stale
                && !l.scanning
                && !l.importing
                && (l.info.profiles.is_empty() && self.prefs.hidden.is_empty()
                    || self.prefs.visible(&l.info.profiles).next().is_some())
                && !l
                    .info
                    .active
                    .is_some_and(|id| self.prefs.hidden.contains(&id))
        }) && !self.local_only()
            && self.changing_art.is_none()
            && !self.backup_running()
            && self.file.is_some()
            && !self.save_error
            && self.launch.is_none()
            && !self.sync.refreshing()
            && !self.sync.active()
            && self.downloads.waiting.is_empty()
            && !transfers::active(&self.downloads.items)
    }

    pub(crate) fn sync_all(&mut self) -> Task<Msg> {
        if !self.can_sync_all()
            || !matches!(
                self.panel,
                Panel::Steam | Panel::Welcome(crate::Step::Profiles | crate::Step::Welcome)
            )
        {
            return Task::none();
        }
        let local = self.local.as_mut().unwrap();
        let ids: Vec<_> = self
            .prefs
            .visible(&local.info.profiles)
            .map(|p| p.id)
            .collect();
        let client = Steam {
            root: match client_root() {
                Ok(root) => root,
                Err(error) => {
                    self.sync.stage = Some(Event::Done(Err(error)));
                    return Task::none();
                }
            },
            tray: self.prefs.hides(HideSteam::Switch),
        };
        let hide = self.prefs.hides(HideSteam::Sync);
        local.importing = true;
        local.notice = None;
        self.sync.total = ids.len().max(1);
        self.sync.results.clear();
        self.sync.stage = Some(Event::Connecting);
        if matches!(self.panel, Panel::Welcome(_)) {
            self.panel = Panel::Welcome(crate::Step::Profiles);
            self.prefs.auto_import = true;
            self.save_preferences();
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.sync.stop = Some(stop.clone());
        let (send, events) = iced::futures::channel::mpsc::unbounded();
        let worker = thread::Builder::new()
            .name("steam-libraries".into())
            .spawn(move || {
                let mut original = None;
                let result = collect(&client, &ids, &stop, |event| {
                    if let Event::Reading(id) = event {
                        original.get_or_insert(id);
                    }
                    let _ = send.unbounded_send(event);
                });
                if hide
                    && result.is_ok()
                    && let Some(id) = original
                {
                    tray::minimize(&client.root, id);
                }
                let _ = send.unbounded_send(Event::Done(result));
            });
        if worker.is_err() {
            return self.sync_event(Event::Done(Err(FAILED)));
        }
        Task::batch([
            Task::run(events, Msg::SyncEvent),
            iced::widget::operation::snap_to(
                "welcome",
                iced::widget::operation::RelativeOffset::START,
            ),
        ])
    }

    pub(crate) fn sync_event(&mut self, event: Event) -> Task<Msg> {
        if !self.sync.active() {
            return Task::none();
        }
        self.sync.stage = Some(event);
        match event {
            Event::Read(id, _) | Event::Manual(id) => {
                self.sync.results.insert(id, event);
                self.sync.checked.insert(id);
            }
            Event::Done(_) => {
                self.sync.stop = None;
                if let Some(l) = &mut self.local {
                    l.importing = false;
                }
                if self.quit_after_switch {
                    return iced::exit();
                }
                return self.update(Msg::Refresh);
            }
            _ => (),
        }
        Task::none()
    }

    // Never start Steam, switch users, or rediscover a forgotten library in the background.
    fn background_target(&self) -> Option<u64> {
        let l = self.local.as_ref()?;
        let id = l.info.active?;
        (self.prefs.auto_import
            && !self.local_only()
            && self.file.is_some()
            && !self.save_error
            && self.panel == Panel::Closed
            && self.launch.is_none()
            && !self.sync.refreshing()
            && !self.sync.checked.contains(&id)
            && !l.scanning
            && !l.stale
            && !l.importing
            && !self.prefs.hidden.contains(&id)
            && l.info.reports.contains_key(&id)
            && self.profile(id).is_some())
        .then_some(id)
    }
    pub(crate) fn refresh_active(&mut self) -> Task<Msg> {
        let Some(id) = self.background_target() else {
            return Task::none();
        };
        self.sync.checked.insert(id);
        let stop = Arc::new(AtomicBool::new(false));
        self.sync.background = Some((id, stop.clone()));
        let (send, events) = iced::futures::channel::mpsc::unbounded();
        if thread::Builder::new()
            .name("steam-active".into())
            .spawn(move || {
                let _ = send.unbounded_send(crate::licenses::sync_auto(id, &stop));
            })
            .is_err()
        {
            self.sync.background = None;
            return Task::none();
        }
        Task::run(events, move |result| Msg::ActiveImported(id, result))
    }
    pub(crate) fn active_imported(&mut self, id: u64, result: Import) -> Task<Msg> {
        if !self
            .sync
            .background
            .as_ref()
            .is_some_and(|(user, _)| *user == id)
        {
            return Task::none();
        }
        let (_, stop) = self.sync.background.take().unwrap();
        if !stop.load(Ordering::Acquire)
            && let Some(local) = &mut self.local
            && local.info.active == Some(id)
            && !self.prefs.hidden.contains(&id)
        {
            local.notice = result.err().map(Err);
        }
        if result.is_ok() || result == Err(ImportError::Incomplete) {
            self.downloads.refresh_due = true;
            return self.wake_downloads();
        }
        Task::none()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    fn fixture() -> App {
        let mut local = crate::Local::default();
        local.info.found = true;
        local.info.active = Some(4);
        local.info.profiles.push(steam::Profile {
            id: 4,
            name: "Test".into(),
        });
        local.info.reports.insert(4, Default::default());
        App {
            local: Some(local),
            file: Some(PathBuf::from("fixture")),
            ..Default::default()
        }
    }
    #[test]
    fn first_open_requires_consent_and_existing_library_for_background_work() {
        let mut app = fixture();
        assert_eq!(app.background_target(), None);
        app.prefs.auto_import = true;
        assert_eq!(app.background_target(), Some(4));
        app.sync.checked.insert(4);
        assert_eq!(app.background_target(), None);
        app.sync.checked.clear();
        app.prefs.hidden.insert(4);
        assert_eq!(app.background_target(), None);
        assert!(!app.can_sync_all());
        app.prefs.hidden.clear();
        app.local.as_mut().unwrap().info.reports.clear();
        assert_eq!(app.background_target(), None);
        assert!(app.can_sync_all());
        app.changing_art = Some((1, crate::decoration::Slot::Cover));
        assert!(!app.can_sync_all());
        app.changing_art = None;
        app.prefs.local_only = true;
        assert!(!app.can_sync_all());
        app.prefs.local_only = false;
        app.inspect();
        assert!(!app.can_sync_all());
    }
    #[test]
    fn progress_survives_navigation_and_quit_cancels_before_exit() {
        let mut app = fixture();
        app.panel = Panel::Welcome(crate::Step::Profiles);
        app.sync.stop = Some(Arc::new(AtomicBool::new(false)));
        app.sync.total = 1;
        app.local.as_mut().unwrap().importing = true;
        for stage in [
            Event::Connecting,
            Event::Reading(4),
            Event::Read(4, Ok(6)),
            Event::Restoring,
        ] {
            let _ = app.update(Msg::SyncEvent(stage));
            let _ = app.view();
            let _ = app.update(Msg::Show(Panel::Downloads));
            assert_eq!(app.panel, Panel::Welcome(crate::Step::Profiles));
        }
        let _ = app.update(Msg::Quit);
        assert!(app.quit_after_switch && app.sync.stopping());
        let _ = app.update(Msg::SyncEvent(Event::Done(Err(CANCELLED))));
        assert!(!app.sync.active());
        assert!(!app.local.unwrap().importing);
    }

    #[test]
    fn an_explicit_steam_action_can_preempt_background_refresh() {
        let mut app = fixture();
        let cancel = Arc::new(AtomicBool::new(false));
        app.sync.background = Some((4, cancel.clone()));
        app.panel = Panel::Steam;
        app.file = None;
        let _ = app.update(Msg::LocalOnly(true));
        assert!(cancel.load(Ordering::Acquire));
        let _ = app.update(Msg::ActiveImported(4, Err(ImportError::AccountChanged)));
        assert!(!app.sync.refreshing());
        assert!(app.local.unwrap().notice.is_none());
    }

    #[derive(Default)]
    struct Fake {
        session: Cell<u64>,
        calls: RefCell<Vec<u64>>,
        reads: RefCell<Vec<u64>>,
        missing: u64,
        stop_on: u64,
        busy_on: u64,
        partial: u64,
    }
    impl Client for Fake {
        fn connect(&self, _: &AtomicBool) -> Result<u64> {
            self.session.set(2);
            Ok(2)
        }
        fn remembered(&self, id: u64) -> bool {
            id != self.missing
        }
        fn change(&self, from: u64, to: u64, stop: Option<&AtomicBool>) -> Result<()> {
            assert_eq!(stop.is_none(), to == 2);
            assert_eq!(self.session.get(), from);
            if self.busy_on == to {
                return Err(BUSY);
            }
            self.calls.borrow_mut().push(to);
            self.session.set(to);
            Ok(())
        }
        fn read(&self, id: u64, stop: &AtomicBool) -> Import {
            assert_eq!(self.session.get(), id);
            self.reads.borrow_mut().push(id);
            if id == self.stop_on {
                stop.store(true, Ordering::Release);
            }
            if id == self.partial {
                return Err(ImportError::Incomplete);
            }
            Ok(12)
        }
    }
    fn run(c: &Fake, ids: &[u64]) -> Result<()> {
        collect(c, ids, &AtomicBool::new(false), |_| {})
    }
    #[test]
    fn first_run_starts_with_active_deduplicates_and_restores() {
        let c = Fake::default();
        run(&c, &[1, 2, 1, 3]).unwrap();
        assert_eq!(*c.reads.borrow(), [2, 1, 3]);
        assert_eq!(*c.calls.borrow(), [1, 3, 2]);
    }
    #[test]
    fn hidden_origin_does_not_authorize_any_restart() {
        let c = Fake::default();
        assert!(run(&c, &[1, 3]).is_err());
        assert!(c.reads.borrow().is_empty() && c.calls.borrow().is_empty());
    }
    #[test]
    fn skip_manual_profiles_and_do_not_leave_an_unrestorable_session() {
        let c = Fake {
            missing: 1,
            ..Default::default()
        };
        run(&c, &[1, 2, 3]).unwrap();
        assert_eq!(*c.reads.borrow(), [2, 3]);
        let c = Fake {
            missing: 2,
            ..Default::default()
        };
        run(&c, &[1, 2, 3]).unwrap();
        assert_eq!(*c.reads.borrow(), [2]);
        assert!(c.calls.borrow().is_empty());
    }
    #[test]
    fn cancellation_returns_original_and_does_not_continue() {
        let c = Fake {
            stop_on: 1,
            ..Default::default()
        };
        assert!(run(&c, &[1, 2, 3]).is_err());
        assert_eq!(*c.reads.borrow(), [2, 1]);
        assert_eq!(c.session.get(), 2);
    }
    #[test]
    fn busy_steam_is_not_interrupted() {
        let c = Fake {
            busy_on: 1,
            ..Default::default()
        };
        assert_eq!(run(&c, &[1, 2, 3]), Err(BUSY));
        assert_eq!(*c.reads.borrow(), [2]);
        assert!(c.calls.borrow().is_empty());
    }
    #[test]
    fn partial_profile_not_counted_as_complete_and_next_is_tried() {
        let c = Fake {
            partial: 1,
            ..Default::default()
        };
        let mut events = Vec::new();
        collect(&c, &[1, 2, 3], &AtomicBool::new(false), |e| events.push(e)).unwrap();
        assert!(events.contains(&Event::Read(1, Err(ImportError::Incomplete))));
        assert!(events.contains(&Event::Read(3, Ok(12))));
        assert_eq!(c.session.get(), 2);
    }
}
