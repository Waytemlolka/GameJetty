//! Snapshot the available actions when parking. Revalidate every choice before dispatch.
//! Menu strings are replaced when the active user or the library changes, even with no main HWND.
use crate::{
    App, Msg, Panel,
    external::Act,
    notification::{Event, Shortcuts},
};
use iced::Task;

impl App {
    pub(crate) fn tray_items(&self) -> Shortcuts {
        let mut menu = Shortcuts::default();
        let Some(local) = &self.local else {
            return menu;
        };
        if self.launch.is_some()
            || !matches!(
                self.panel,
                Panel::Closed | Panel::Downloads | Panel::Details(_)
            )
            || local.inspect
            || local.scanning
            || local.importing
            || local.stale
        {
            return menu;
        }
        if !self.local_only() && local.info.found {
            for p in self
                .prefs
                .visible(&local.info.profiles)
                .filter(|p| Some(p.id) != local.info.active)
                .take(16)
            {
                menu.accounts
                    .push((self.user_label(p.id), Event::Profile(p.id)));
            }
        }
        let mut recent = Vec::new();
        for (i, g) in self.db.games.iter().enumerate() {
            let starred = self.db.starred(i);
            if (!starred && g.played == 0)
                || !g.installed
                || !self.db.visible(i)
                || self.downloads.busy(g.id)
            {
                continue;
            }
            let choice = if g.external && self.can_manage_external() {
                (g.name.clone(), Event::Game(g.id, None))
            } else {
                if self.local_only() {
                    continue;
                }
                let users = self.launch_users(i);
                if users.is_empty() {
                    continue;
                }
                let account = self.selected_from(i, &users);
                let label = account.map_or_else(
                    || format!("{}…", g.name),
                    |id| format!("{}  ·  {}", g.name, self.user_label(id)),
                );
                (label, Event::Game(g.id, account))
            };
            if starred {
                menu.favorites.push(choice.clone())
            }
            if g.played > 0 {
                recent.push((g.played, choice))
            }
        }
        recent.sort_by_key(|item| std::cmp::Reverse(item.0));
        menu.recent = recent
            .into_iter()
            .take(6)
            .map(|(_, choice)| choice)
            .collect();
        menu.favorites
            .sort_by_cached_key(|(name, _)| name.to_lowercase());
        menu.favorites.truncate(12);
        menu
    }
    pub(crate) fn refresh_tray(&self) {
        if let Some(bridge) = &self.desktop.bridge {
            bridge.steam_enabled(self.local.is_some() && !self.local_only());
            bridge.set_shortcuts(self.tray_items());
        }
    }
    fn tray_choice(&self, choice: Event) -> bool {
        let items = self.tray_items();
        items
            .recent
            .iter()
            .chain(&items.favorites)
            .chain(&items.accounts)
            .any(|e| e.1 == choice)
    }
    pub(crate) fn can_run_parked(&self, choice: Event) -> bool {
        self.window.is_none()
            && self.panel == Panel::Closed
            && matches!(choice,Event::Game(_,Some(user)) if self.local.as_ref().and_then(|l|l.info.active)==Some(user))
            && self.tray_choice(choice)
    }
    pub(crate) fn tray_dispatch(&mut self, event: Event) -> Task<Msg> {
        if !self.tray_choice(event) {
            return Task::none();
        }
        match event {
            Event::Profile(id) => {
                self.panel = Panel::Steam;
                self.begin_switch(id)
            }
            Event::Game(id, owner) => {
                let Some(i) = self.db.games.iter().position(|g| g.id == id) else {
                    return Task::none();
                };
                if self.db.games[i].external {
                    return self.external_action(Act::ConfirmRun(id));
                }
                if let Some(id_user) = owner {
                    return self.update(Msg::Play(id, id_user));
                }
                self.update(Msg::Show(Panel::Pick(i)))
            }
            _ => Task::none(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{App, Local, Panel, library::Filter, licenses::Access, steam::Profile};
    fn fixture() -> App {
        let mut app = App::default();
        let mut local = Local::default();
        local.info.active = Some(12);
        local.info.found = true;
        local.info.profiles = vec![
            Profile {
                id: 12,
                name: "A&B".into(),
            },
            Profile {
                id: 24,
                name: "Second".into(),
            },
        ];
        app.local = Some(local);
        app.prefs.preferred.clear();
        app.db.games.truncate(3);
        for game in &mut app.db.games {
            game.profiles = &[];
            game.installed = true;
            game.access = vec![(
                0,
                Access {
                    own: true,
                    ..Default::default()
                },
            )];
            game.played = 17;
        }
        app.db.games[1].installed = false;
        app.db.games[2].played = 0;
        app.db.org.favorites = app.db.games.iter().map(|g| g.id).collect();
        app
    }
    #[test]
    fn tray_choice_is_bound_to_profile_and_library() {
        let mut app = fixture();
        let items = app.tray_items();
        assert_eq!(items.recent.len(), 1);
        assert_eq!(items.favorites.len(), 2);
        assert_eq!(items.accounts.len(), 1);
        let id = app.db.games[0].id;
        let game = Event::Game(id, Some(12));
        assert_eq!(items.recent[0].1, game);
        app.prefs.private = true;
        let masked = app.tray_items();
        assert!(!masked.accounts[0].0.contains("Second"));
        app.db.hidden.insert(0);
        assert!(!app.tray_choice(game));
        assert!(app.tray_items().favorites.is_empty());
        assert!(app.tray_items().recent.is_empty());
        app.db.hidden.clear();
        app.db.games[0].access[0].0 = 1;
        assert!(!app.tray_choice(game));
        app.prefs.local_only = true;
        let local = app.tray_items();
        assert!(local.favorites.is_empty() && local.accounts.is_empty());
    }
    #[test]
    fn tray_shortcuts_preserve_confirmations_and_respect_the_selected_section() {
        let mut app = fixture();
        app.db.filter = Filter::Account(1);
        assert!(app.tray_items().favorites.is_empty());
        app.db.filter = Filter::All;
        let game = Event::Game(app.db.games[0].id, Some(12));
        assert!(app.tray_choice(game));
        app.panel = Panel::New(None);
        assert!(!app.can_run_parked(game));
        app.panel = Panel::Closed;
        assert!(app.can_run_parked(game));
        app.local.as_mut().unwrap().info.active = Some(24);
        assert!(!app.can_run_parked(game));
        assert!(app.tray_choice(game));
        app.local.as_mut().unwrap().scanning = true;
        assert!(!app.tray_choice(game));
    }
    #[test]
    fn native_menu_never_silently_switches_accounts_or_discards_errors() {
        use crate::launch::{Action, Phase};
        // Check the route without polling any task that could submit an actual request.
        let mut app = fixture();
        let first = Event::Game(app.db.games[0].id, Some(12));
        let _ = app.native_event(first);
        assert!(app.window.is_none());
        assert_eq!(app.launch.as_ref().unwrap().phase, Phase::Checking);
        let _ = app.next_phase(Phase::Failed("offline"));
        assert!(app.window.is_some());
        assert_eq!(app.panel, Panel::Launch);
        let mut app = fixture();
        app.local.as_mut().unwrap().info.active = Some(24);
        let _ = app.native_event(first);
        assert!(app.window.is_some());
        assert_eq!(app.launch.as_ref().unwrap().phase, Phase::Confirm);
        let mut app = fixture();
        let _ = app.native_event(Event::Profile(24));
        let request = app.launch.as_ref().unwrap();
        assert_eq!(request.phase, Phase::Confirm);
        assert_eq!(request.action, Action::Change);
        assert_eq!(request.user, 24);
        let mut app = fixture();
        app.prefs.account_mode = crate::settings::AccountMode::Ask;
        app.db.games[0].access.push((
            1,
            Access {
                own: true,
                ..Default::default()
            },
        ));
        let _ = app.native_event(Event::Game(app.db.games[0].id, None));
        assert_eq!(app.panel, Panel::Pick(0));
        assert!(app.launch.is_none());
    }
}
