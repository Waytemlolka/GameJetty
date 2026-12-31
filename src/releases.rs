//! Opt-in version checks. Only the update action in About can request a handoff.
use crate::{App, Msg, updates};
use iced::Task;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Default, Debug, PartialEq, Eq)]
pub enum Status {
    #[default]
    Idle,
    Checking,
    Current,
    Available(String),
    Failed(updates::Error),
}

#[derive(Default)]
pub struct Releases {
    pub status: Status,
    pub show_notice: bool,
    pub installed: bool,
    pub install: Install,
}

#[derive(Default)]
pub(crate) enum Install {
    #[default]
    Idle,
    Downloading(Arc<AtomicBool>),
    Failed(updates::Error),
}

impl Releases {
    pub(crate) fn downloading(&self) -> bool {
        matches!(self.install, Install::Downloading(_))
    }

    pub(crate) fn cancel(&mut self) {
        if let Install::Downloading(stop) = &self.install {
            stop.store(true, Ordering::Release);
            self.install = Install::Idle;
        }
    }

    pub fn version(&self) -> Option<&str> {
        match &self.status {
            Status::Available(version) => Some(version),
            _ => None,
        }
    }
}

fn due(now: u64, previous: u64) -> bool {
    previous == 0 || previous > now || now - previous >= 86400
}

impl App {
    pub(crate) fn can_apply_update(&self) -> bool {
        self.can_check_updates()
            && self.panel == crate::Panel::About
            && self.releases.installed
            && self.releases.version().is_some()
            && !self.releases.downloading()
            && !self.library_error
            && self
                .local
                .as_ref()
                .is_some_and(|l| !l.scanning && !l.importing)
            && self.launch.is_none()
            && !self.sync.active()
            && !self.sync.refreshing()
            && self.changing_art.is_none()
            && !self.backup_running()
            && self.downloads.waiting.is_empty()
            && !crate::transfers::active(&self.downloads.items)
    }

    pub(crate) fn apply_update(&mut self) -> Task<Msg> {
        if !self.can_apply_update() || self.window.is_none() || self.desktop.parked_or_parking() {
            return Task::none();
        }
        let Some(version) = self.releases.version().map(str::to_owned) else {
            return Task::none();
        };
        self.releases.show_notice = false;
        let ticket = Arc::new(AtomicBool::new(false));
        self.releases.install = Install::Downloading(ticket.clone());
        let stop = ticket.clone();
        Task::perform(
            async move { updates::download(&version, &stop) },
            move |result| Msg::Downloaded(ticket.clone(), result),
        )
    }

    pub(crate) fn downloaded(
        &mut self,
        ticket: &Arc<AtomicBool>,
        result: &Result<updates::Ready, updates::Error>,
    ) -> Task<Msg> {
        if !matches!(&self.releases.install, Install::Downloading(current) if Arc::ptr_eq(ticket,current))
        {
            return Task::none();
        }
        self.releases.install = Install::Idle;
        if ticket.load(Ordering::Acquire)
            || !self.can_apply_update()
            || self.window.is_none()
            || self.desktop.parked_or_parking()
        {
            return Task::none();
        }
        // A window can be parked or Steam can start an operation while the
        // response is in flight. Never leave the app before a successful handoff.
        match result
            .as_ref()
            .map_err(|e| *e)
            .and_then(|ready| ready.install())
        {
            Ok(()) => self.quit(),
            Err(error) => {
                self.diagnostics.add(crate::diagnostics::Issue::Setup);
                self.releases.install = Install::Failed(error);
                Task::none()
            }
        }
    }

    pub(crate) fn can_check_updates(&self) -> bool {
        self.local.is_some() && self.file.is_some() && !self.local_only() && !self.save_error
    }

    pub(crate) fn check_updates(&mut self, automatic: bool) -> Task<Msg> {
        if !self.can_check_updates()
            || self.releases.status == Status::Checking
            || self.releases.downloading()
        {
            return Task::none();
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        if automatic
            && (!self.prefs.auto_updates
                || !self.prefs.welcome_done
                || !due(now, self.prefs.last_update_check))
        {
            return Task::none();
        }
        if !updates::configured() {
            if !automatic {
                self.releases.status = Status::Failed(updates::Error::Unconfigured);
            }
            return Task::none();
        }
        if self.prefs.auto_updates
            && let Some(path) = self.file.as_ref()
        {
            self.prefs.last_update_check = now;
            self.save_error = self.prefs.save(path).is_err();
            if self.save_error && automatic {
                return Task::none();
            }
        }
        self.releases.show_notice = false;
        self.releases.install = Install::Idle;
        self.releases.status = Status::Checking;
        Task::perform(async { updates::check() }, Msg::Checked)
    }

    pub(crate) fn receive_update(&mut self, result: Result<Option<String>, updates::Error>) {
        if self.releases.status != Status::Checking || self.local_only() {
            return;
        }
        self.releases.status = match result {
            Ok(Some(version)) => Status::Available(version),
            Ok(None) => Status::Current,
            Err(error) => Status::Failed(error),
        };
        self.releases.installed = self.releases.version().is_some() && updates::installed();
        self.releases.show_notice = self.prefs.auto_updates
            && self.releases.version().is_some()
            && self.panel != crate::Panel::About;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Local, Panel, Step};
    #[test]
    fn update_button_only_works_in_about_for_an_idle_installed_copy() {
        let mut app = App {
            local: Some(Local::default()),
            file: Some("unused".into()),
            ..App::default()
        };
        app.releases.status = Status::Available("99.0.1".into());
        app.panel = Panel::About;
        assert!(!app.can_apply_update());
        app.releases.installed = true;
        assert!(app.can_apply_update());
        app.local.as_mut().unwrap().importing = true;
        assert!(!app.can_apply_update());
        app.local.as_mut().unwrap().importing = false;
        app.prefs.local_only = true;
        assert!(!app.can_apply_update());
        app.prefs.local_only = false;
        app.panel = Panel::Closed;
        assert!(!app.can_apply_update());
        let _ = app.update(Msg::ApplyUpdate);
        assert!(!app.releases.downloading());
    }

    #[test]
    fn cancelled_task_cannot_affect_a_newer_download_or_install_on_close() {
        let mut app = App::default();
        let ticket = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        app.releases.install = Install::Downloading(ticket.clone());
        app.panel = Panel::About;
        let _ = app.update(Msg::Show(Panel::Closed));
        assert!(ticket.load(std::sync::atomic::Ordering::Acquire));
        assert!(!app.releases.downloading());
        app.releases.install = Install::Downloading(std::sync::Arc::default());
        let _ = app.update(Msg::Downloaded(ticket, Err(updates::Error::Invalid)));
        assert!(app.releases.downloading());
        let _ = app.update(Msg::LocalOnly(true));
        assert!(!app.releases.downloading());
    }
    #[test]
    fn auto_checks_observe_opt_in_cooldown_and_privacy() {
        assert!(due(100_000, 0) && due(100_000, 13_600) && due(100_000, 110_000));
        assert!(!due(100_000, 13_601));
        let mut app = App::default();
        assert!(!app.can_check_updates());
        app.local = Some(Local::default());
        app.file = Some("unused".into());
        let _ = app.check_updates(true);
        assert_eq!(app.releases.status, Status::Idle);
        app.prefs.auto_updates = true;
        app.prefs.local_only = true;
        let _ = app.check_updates(false);
        let _ = app.check_updates(true);
        assert_eq!(app.releases.status, Status::Idle);
        app.prefs.local_only = false;
        app.inspect();
        assert!(!app.can_check_updates());
    }

    #[test]
    fn update_notice_does_not_interrupt_a_wizard_or_get_redisplayed_on_dismiss() {
        let mut app = App::default();
        app.prefs.auto_updates = true;
        app.releases.status = Status::Checking;
        app.panel = Panel::Welcome(Step::Profiles);
        let json = br#"{"tag_name":"v42.1.0","draft":false,"prerelease":false}"#;
        let _ = app.update(Msg::Checked(updates::check_fixture(json)));
        assert_eq!(app.panel, Panel::Welcome(Step::Profiles));
        assert!(app.releases.show_notice);
        let _ = app.update(Msg::DismissUpdate);
        assert_eq!(app.releases.version(), Some("42.1.0"));
        assert!(!app.releases.show_notice);
        app.releases.status = Status::Checking;
        let _ = app.update(Msg::LocalOnly(true));
        let _ = app.update(Msg::Checked(Ok(Some("42.1.0".into()))));
        assert_eq!(app.releases.status, Status::Idle);
    }
}
