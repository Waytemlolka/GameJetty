//! Launch choices are keyed by identity, not by the visible order of rows.
use crate::{App, library::Filter, licenses::Access, settings::AccountMode};

impl App {
    /// Pick from the accounts with a license, including Steam Family recipients.
    /// An installed file or a match in GJCheck alone never enables a launch.
    pub(crate) fn launch_users(&self, i: usize) -> Vec<(u64, Access)> {
        let (Some(local), Some(game)) = (&self.local, self.db.games.get(i)) else {
            return Vec::new();
        };
        if game.external || self.db.showing_hidden() || game.id == 0 {
            return Vec::new();
        }
        self.db
            .visible_access(i)
            .filter_map(|(index, access)| {
                let id = local.info.profiles.get(index)?.id;
                if self.prefs.hidden.contains(&id)
                    || matches!(self.db.filter, Filter::Account(a) if a != index)
                    || (!access.own && access.family == 0)
                {
                    return None;
                }
                Some((id, access))
            })
            .collect()
    }

    pub(crate) fn selected_user(&self, i: usize) -> Option<u64> {
        self.selected_from(i, &self.launch_users(i))
    }

    pub(crate) fn selected_from(&self, i: usize, users: &[(u64, Access)]) -> Option<u64> {
        let game = self.db.games.get(i)?;
        // An explicitly opened account view is scoped to that account, even
        // when this game has a different default in the combined library.
        if matches!(self.db.filter, Filter::Account(_)) {
            return users.first().map(|u| u.0);
        }
        let eligible = |id| users.iter().any(|u| u.0 == id);
        let mode = self.prefs.account_mode;
        if mode == AccountMode::Remember {
            if let Some(&saved) = self.prefs.preferred.get(&game.id) {
                // A missing preference must not redirect to different save files.
                return eligible(saved).then_some(saved);
            }
        } else if let Some((app, user)) = self.one_choice
            && game.id == app
        {
            return eligible(user).then_some(user);
        }
        let current = self.local.as_ref()?.info.active.filter(|id| eligible(*id));
        if let [(id, _)] = users {
            return Some(*id);
        }
        match mode {
            AccountMode::Remember | AccountMode::Active => current,
            AccountMode::Ask => None,
            AccountMode::Owned => {
                let mut owners = users.iter().filter(|(_, a)| a.own).map(|p| p.0);
                if let Some(user) = current
                    && owners.clone().any(|u| u == user)
                {
                    return Some(user);
                }
                match (owners.next(), owners.next()) {
                    (Some(user), None) => Some(user),
                    (None, _) => current,
                    _ => None,
                }
            }
        }
    }

    pub(crate) fn choose_user(&mut self, i: usize, id: u64) -> bool {
        if !self.launch_users(i).iter().any(|u| u.0 == id) {
            return false;
        }
        let app = self.db.games[i].id;
        if self.prefs.account_mode == AccountMode::Remember {
            self.prefs.preferred.insert(app, id);
        } else {
            self.one_choice = Some((app, id))
        }
        true
    }

    pub(crate) fn private_label(&self, id: u64) -> String {
        let rank = self
            .local
            .as_ref()
            .and_then(|l| l.info.profiles.iter().position(|p| p.id == id));
        if let Some(index) = rank {
            crate::tr_format!("Профиль {}", "Account {}", index + 1)
        } else {
            let rank = self
                .saved_users()
                .iter()
                .position(|&user| user == id)
                .unwrap_or(0)
                + 1;
            crate::tr_format!("Архив {}", "Archive {}", rank)
        }
    }
    pub(crate) fn profile_name(&self, profile: &crate::steam::Profile) -> String {
        if self.prefs.private {
            self.private_label(profile.id)
        } else {
            self.prefs.name(profile).to_owned()
        }
    }
    pub(crate) fn profile_hint(&self, id: u64) -> String {
        if self.prefs.private {
            self.private_label(id)
        } else {
            format!("•••• {:04}", id % 10000)
        }
    }
    pub(crate) fn user_label(&self, id: u64) -> String {
        let Some(local) = &self.local else {
            return crate::tr!("Профиль недоступен", "Profile unavailable").into();
        };
        let visible = || self.prefs.visible(&local.info.profiles);
        let Some(profile) = visible().find(|p| p.id == id) else {
            return crate::tr!("Профиль недоступен", "Profile unavailable").into();
        };
        if self.prefs.private {
            return self.private_label(id);
        }
        let name = self.prefs.name(profile);
        let key = name.trim().to_lowercase();
        let suffix = id % 10_000;
        let mut duplicate = false;
        let mut collision = false;
        let mut rank = 1;
        for other in visible().filter(|p| p.id != id) {
            if self.prefs.name(other).trim().to_lowercase() == key {
                duplicate = true;
                if other.id % 10_000 == suffix {
                    collision = true;
                    rank += usize::from(other.id < id);
                }
            }
        }
        // Keep the distinguishing digits visible even on narrow buttons.
        if collision {
            format!("•{suffix:04} ({rank}) · {name}")
        } else if duplicate {
            format!("•{suffix:04} · {name}")
        } else {
            name.into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Local, steam::Profile};

    const A: u64 = 76_561_198_000_000_001;
    const B: u64 = A + 10_000;
    const C: u64 = A + 2;

    fn fixture() -> App {
        let mut app = App::default();
        let mut local = Local::default();
        local.info.found = true;
        local.info.profiles = [A, B, C]
            .into_iter()
            .map(|id| Profile {
                id,
                name: "Игрок".into(),
            })
            .collect();
        app.local = Some(local);
        let game = &mut app.db.games[0];
        game.profiles = &[];
        game.access = vec![
            (
                0,
                Access {
                    own: true,
                    ..Access::default()
                },
            ),
            (
                1,
                Access {
                    family: 2,
                    ..Access::default()
                },
            ),
        ];
        app
    }

    #[test]
    fn account_modes_only_choose_eligible_profiles() {
        use crate::{Msg, settings::AccountMode as Mode};
        let mut app = fixture();
        let id = app.db.games[0].id;
        app.local.as_mut().unwrap().info.active = Some(B);
        assert_eq!(app.selected_user(0), Some(B));
        assert!(app.choose_user(0, A));
        assert_eq!(app.selected_user(0), Some(A));
        let _ = app.update(Msg::AccountMode(Mode::Active));
        assert_eq!(app.selected_user(0), Some(B));
        let _ = app.update(Msg::AccountMode(Mode::Owned));
        assert_eq!(app.selected_user(0), Some(A));
        let _ = app.update(Msg::AccountMode(Mode::Ask));
        assert_eq!(app.selected_user(0), None);
        assert!(!app.choose_user(0, C));
        assert!(app.choose_user(0, B));
        assert_eq!(app.selected_user(0), Some(B));
        assert_eq!(app.prefs.preferred[&id], A);
        app.db.games[0].installed = true;
        let _ = app.update(Msg::Play(id, B));
        assert!(app.launch.is_some());
        assert_eq!(app.selected_user(0), None);
        app.launch = None;
        app.db.filter = Filter::Account(1);
        assert_eq!(app.selected_user(0), Some(B));
        app.prefs.hidden.insert(B);
        assert_eq!(app.selected_user(0), None);
        app.db.filter = Filter::All;
        assert_eq!(app.selected_user(0), Some(A));
    }
    #[test]
    fn local_install_is_not_an_account_license() {
        let mut app = fixture();
        app.db.games.truncate(1);
        let id = app.db.games[0].id;
        app.db.games[0].installed = true;
        assert_eq!(app.db.count(Filter::All), 1);
        assert_eq!(app.db.count(Filter::Installed), 1);
        for account in [0, 1] {
            app.db.filter = Filter::Account(account);
            assert_eq!(app.db.ids(""), [0]);
            assert_eq!(app.launch_users(0).len(), 1);
        }
        app.db.filter = Filter::Account(2);
        assert!(app.db.ids("").is_empty());
        assert_eq!(app.db.count(app.db.filter), 0);
        assert!(app.db.ids(&id.to_string()).is_empty());
        assert!(app.launch_users(0).is_empty());
        app.db.games[0].access.clear();
        assert_eq!(app.db.count(Filter::Installed), 1);
        assert!(app.db.ids("").is_empty());
        app.db.games[0].access.push((
            2,
            Access {
                family: 1,
                ..Default::default()
            },
        ));
        assert_eq!(app.db.ids(""), [0]);
        assert_eq!(app.selected_user(0), Some(C));
        app.db.games[0].access[0].1.hidden = true;
        assert!(app.db.ids("").is_empty());
        assert_eq!(app.db.count(Filter::Hidden), 1);
    }
    // Drop the returned tasks so these state tests never contact a live client.
    #[test]
    fn standalone_switch_requires_explicit_confirmation_and_no_game() {
        use crate::{
            Msg, Panel,
            launch::{Action, Phase},
        };
        let mut a = fixture();
        a.local.as_mut().unwrap().info.active = Some(A);
        a.db.games.clear();
        let _ = a.update(Msg::Show(Panel::Steam));
        let _ = a.update(Msg::SwitchAccount(B));
        assert!(
            a.launch
                .as_ref()
                .is_some_and(|l| l.action == Action::Change && l.phase == Phase::Confirm)
        );
        let _ = a.view();
        let _ = a.update(Msg::CancelPlay);
        assert!(a.launch.is_none());
        let _ = a.update(Msg::Show(Panel::Steam));
        let _ = a.update(Msg::SwitchAccount(B));
        let _ = a.update(Msg::ConfirmPlay);
        assert_eq!(a.launch.as_ref().unwrap().phase, Phase::Switching);
        let _ = a.next_phase(Phase::Waiting);
        let _ = a.next_phase(Phase::Checking);
        assert_eq!(a.launch.as_ref().unwrap().phase, Phase::Started);
        assert_eq!(a.local.as_ref().unwrap().info.active, Some(B));
        assert!(a.db.games.is_empty() && a.downloads.waiting.is_empty());
        let _ = a.update(Msg::CancelPlay);
        a.prefs.hidden.insert(A);
        let _ = a.update(Msg::Show(Panel::Steam));
        let _ = a.update(Msg::SwitchAccount(A));
        assert!(a.launch.is_none());
    }
    #[test]
    fn current_user_skips_restart_and_stale_clicks_do_not_switch_profiles() {
        use crate::{Msg, Panel, launch::Phase};
        let mut app = fixture();
        app.db.games[0].installed = true;
        let id = app.db.games[0].id;
        app.local.as_mut().unwrap().info.active = Some(B);
        let _ = app.update(Msg::Play(id, A));
        assert!(app.launch.is_none());
        assert_eq!(app.panel, Panel::Details(0));
        app.db.games.swap(0, 1);
        let _ = app.update(Msg::Play(id, B));
        let launch = app.launch.as_ref().unwrap();
        assert_eq!(launch.index, 1);
        assert_eq!(launch.phase, Phase::Checking);
        let _ = app.update(Msg::Escape);
        assert!(app.launch.is_none());
    }

    #[test]
    fn family_switch_waits_for_consent_and_cancellation_before_another_launch() {
        use crate::{Msg, Panel, launch::Phase};
        let mut app = fixture();
        app.db.games[0].installed = true;
        let id = app.db.games[0].id;
        app.local.as_mut().unwrap().info.active = Some(A);
        let _ = app.update(Msg::Choose(0, B));
        let _ = app.update(Msg::Play(id, B));
        let launch = app.launch.as_ref().unwrap();
        assert_eq!(
            (launch.original, launch.user, launch.phase),
            (Some(A), B, Phase::Confirm)
        );
        let gate = launch.gate.clone();
        let _ = app.update(Msg::ConfirmPlay);
        assert_eq!(app.launch.as_ref().unwrap().phase, Phase::Switching);
        let _ = app.update(Msg::CancelPlay);
        let _ = app.update(Msg::Play(id, B));
        assert_eq!(app.launch.as_ref().unwrap().phase, Phase::Cancelling);
        let _ = app.update(Msg::LaunchPhase(Phase::Waiting, gate.clone()));
        assert!(app.launch.is_none());
        assert_eq!(app.panel, Panel::Closed);
        let _ = app.update(Msg::Play(id, B));
        let _ = app.update(Msg::LaunchPhase(Phase::Checking, gate));
        assert_eq!(app.launch.as_ref().unwrap().phase, Phase::Confirm);
    }

    #[test]
    fn uninstalled_or_refreshing_library_does_not_dispatch_or_leave_a_locked_modal() {
        use crate::{Msg, Panel, launch::Phase};
        let mut app = fixture();
        app.local.as_mut().unwrap().info.active = Some(A);
        let id = app.db.games[0].id;
        for installed in [false, true] {
            app.db.games[0].installed = installed;
            app.local.as_mut().unwrap().scanning = installed;
            let _ = app.update(Msg::Play(id, A));
            assert!(matches!(
                app.launch.as_ref().unwrap().phase,
                Phase::Failed(_)
            ));
            if installed {
                app.local.as_mut().unwrap().info.found = false;
                let _ = app.update(Msg::Scanned(Default::default()));
            } else {
                let _ = app.update(Msg::Escape);
            }
            assert!(app.launch.is_none());
            assert_eq!(app.panel, Panel::Closed);
        }
    }

    #[test]
    fn active_family_member_then_explicit_choice_follow_stable_ids() {
        let mut app = fixture();
        assert_eq!(app.selected_user(0), None);
        app.local.as_mut().unwrap().info.active = Some(B);
        assert_eq!(app.selected_user(0), Some(B));
        assert!(app.choose_user(0, A));
        assert_eq!(app.selected_user(0), Some(A));
        app.local.as_mut().unwrap().info.profiles.swap(0, 1);
        for (i, _) in &mut app.db.games[0].access {
            *i = 1 - *i;
        }
        app.db.games.swap(0, 1);
        assert_eq!(app.selected_user(1), Some(A));
        assert_eq!(app.selected_user(0), None);
    }

    #[test]
    fn account_scope_cannot_switch_to_someone_elses_license() {
        let mut app = fixture();
        assert!(app.choose_user(0, A));
        app.db.filter = Filter::Account(1);
        assert_eq!(app.selected_user(0), Some(B));
        assert!(!app.choose_user(0, A));
        app.db.filter = Filter::Account(2);
        assert_eq!(app.selected_user(0), None);
        assert!(!app.choose_user(0, C));
        app.db.filter = Filter::All;
        assert_eq!(app.selected_user(0), Some(A));
    }

    #[test]
    fn hidden_or_revoked_preference_never_silently_changes_account() {
        let mut app = fixture();
        app.local.as_mut().unwrap().info.active = Some(A);
        assert!(app.choose_user(0, B));
        app.prefs.toggle(B);
        app.apply_visibility();
        assert_eq!(app.selected_user(0), None);
        assert!(!app.choose_user(0, B));
        app.prefs.toggle(B);
        app.apply_visibility();
        assert_eq!(app.selected_user(0), Some(B));
        app.db.games[0].access[1].1.hidden = true;
        assert_eq!(app.selected_user(0), None);
        app.db.filter = Filter::Hidden;
        assert!(app.launch_users(0).is_empty());
        app.db.filter = Filter::All;
        app.db.games[0].access.pop();
        assert_eq!(app.selected_user(0), None);
        assert!(app.choose_user(0, A));
        assert_eq!(app.selected_user(0), Some(A));
    }

    #[test]
    fn no_access_for_demo_missing_or_malformed_entries() {
        let mut app = fixture();
        app.db.games[0].access[0].1 = Access::default();
        assert_eq!(app.selected_user(0), Some(B));
        assert!(!app.choose_user(usize::MAX, B));
        assert!(app.launch_users(usize::MAX).is_empty());
        app.local = None;
        assert!(!app.choose_user(0, B));
    }

    #[test]
    fn screen_privacy_obscures_aliases_and_suffixes_without_merging_profiles() {
        let mut app = fixture();
        app.prefs.aliases.insert(B, "Чтобы не было видно".into());
        app.prefs.private = true;
        let visible = app.launch_users(0);
        let id = app.selected_user(0);
        for (n, user) in [A, B, C].into_iter().enumerate() {
            let expected = format!("Профиль {}", n + 1);
            assert_eq!(app.user_label(user), expected);
            assert_eq!(app.profile_name(app.profile(user).unwrap()), expected);
            assert_eq!(app.profile_hint(user), expected);
        }
        let _ = app.update(crate::Msg::Show(crate::Panel::Rename(B)));
        assert_eq!(app.panel, crate::Panel::Steam);
        assert!(app.draft.is_empty());
        let _ = app.update(crate::Msg::CopyFriendCode(B));
        assert_eq!(app.copied_friend, None);
        app.prefs.private = false;
        assert_eq!(app.user_label(B), "Чтобы не было видно");
        assert_eq!(app.launch_users(0), visible);
        assert_eq!(app.selected_user(0), id);
    }

    #[test]
    fn aliases_are_private_and_duplicate_names_are_distinguishable() {
        let mut app = fixture();
        assert_ne!(app.user_label(A), app.user_label(B));
        assert_ne!(app.user_label(A), app.user_label(C));
        app.prefs.aliases.insert(B, "Другой".into());
        assert_eq!(app.user_label(B), "Другой");
        app.prefs.toggle(B);
        assert_eq!(app.user_label(B), app.user_label(0));
        assert!(!app.user_label(B).contains("Другой"));
    }
}
