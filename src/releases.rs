//! Startup checks are opt-in. The app never downloads or starts an installer.
use crate::{App, Msg, updates};
use iced::Task;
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
}

impl Releases {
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
    pub(crate) fn can_check_updates(&self) -> bool {
        self.local.is_some() && self.file.is_some() && !self.local_only() && !self.save_error
    }

    pub(crate) fn check_updates(&mut self, automatic: bool) -> Task<Msg> {
        if !self.can_check_updates() || self.releases.status == Status::Checking {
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
