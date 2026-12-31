//! Recent launches confirmed through GameJetty. Store identifiers and UTC timestamps
//! only, then resolve names and visibility from the current library when displayed.
use crate::{App, library::Game};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) const LIMIT: usize = 50;

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Launch {
    pub game: u32,
    pub user: Option<u64>,
    pub when: u64,
}

/// Windows local time, including the offset in effect at the instant of the event.
pub(crate) fn local_time(seconds: u64) -> String {
    use windows_sys::Win32::{
        Foundation::{FILETIME, SYSTEMTIME},
        System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime},
    };
    let Some(ticks) = seconds
        .checked_add(11_644_473_600)
        .and_then(|s| s.checked_mul(10_000_000))
    else {
        return "—".into();
    };
    let file = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    // SAFETY: SYSTEMTIME contains integers. Both output buffers remain live and
    // are read only on success. A null zone selects the local Windows time zone.
    unsafe {
        let mut utc: SYSTEMTIME = std::mem::zeroed();
        let mut local: SYSTEMTIME = std::mem::zeroed();
        if FileTimeToSystemTime(&file, &mut utc) == 0
            || SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) == 0
        {
            return "—".into();
        }
        format!(
            "{:02}.{:02}.{:04}  {:02}:{:02}",
            local.wDay, local.wMonth, local.wYear, local.wHour, local.wMinute
        )
    }
}

impl App {
    pub(crate) fn history_game(&self, entry: &Launch) -> Option<&Game> {
        let game = self.db.games.iter().find(|g| g.id == entry.game)?;
        let Some(user) = entry.user else {
            return game.external.then_some(game);
        };
        if game.external || self.prefs.hidden.contains(&user) {
            return None;
        }
        let index = self
            .local
            .as_ref()?
            .info
            .profiles
            .iter()
            .position(|p| p.id == user)?;
        game.access
            .iter()
            .any(|&(i, a)| i == index && !a.hidden && (a.own || a.family > 0))
            .then_some(game)
    }

    pub(crate) fn remember_launch(&mut self, game: u32, user: Option<u64>) {
        if self.prefs.pause_history || self.local.as_ref().is_none_or(|l| l.inspect) {
            return;
        }
        let Ok(elapsed) = SystemTime::now().duration_since(UNIX_EPOCH) else {
            return;
        };
        let entry = Launch {
            game,
            user,
            when: elapsed.as_secs(),
        };
        if self.history_game(&entry).is_none() {
            return;
        }
        self.prefs.history.insert(0, entry);
        self.prefs.history.truncate(LIMIT);
        self.save_preferences();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Local, Msg, Panel, settings::Settings};

    #[test]
    fn launches_are_bounded_and_clearable_without_exporting_names_or_paths() {
        let mut app = App {
            local: Some(Local::default()),
            ..App::default()
        };
        app.db.games[0].external = true;
        let id = app.db.games[0].id;
        for _ in 0..LIMIT + 1 {
            app.remember_launch(id, None);
        }
        assert_eq!(app.prefs.history.len(), LIMIT);
        let raw = serde_json::to_string(&app.prefs).unwrap();
        assert!(!raw.contains(&app.db.games[0].name));
        app.prefs = serde_json::from_str::<Settings>(&raw).unwrap();
        let _ = app.update(Msg::ClearHistory);
        assert_eq!(app.prefs.history.len(), LIMIT);
        let _ = app.update(Msg::Show(Panel::ClearHistory));
        let _ = app.update(Msg::ClearHistory);
        assert!(app.prefs.history.is_empty());
        let _ = app.update(Msg::PauseHistory(true));
        app.remember_launch(id, None);
        assert!(app.prefs.history.is_empty());
        assert_eq!(local_time(u64::MAX), "—");
        assert!(local_time(1_730_000_000).contains("2024"));
    }
}
