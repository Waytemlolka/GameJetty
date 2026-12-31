//! User controls for cached profile data. The storage layer accepts only known files.
use super::{
    App, Filter, Msg, Panel, friend_code,
    licenses::Report,
    settings::Home,
    storage::{self, Scope},
};
use iced::{Task, widget::operation};
use std::collections::BTreeSet;

impl App {
    pub(crate) fn inspect(&mut self) {
        if let Some(local) = &mut self.local {
            local.inspect = true;
            self.file = None;
            self.library_file = None;
            self.prefs.list = false;
        }
    }

    pub(crate) fn steam_controls_page(&self) -> Panel {
        if self.local.as_ref().is_some_and(|l| l.inspect) || self.save_error && self.file.is_none()
        {
            Panel::Privacy
        } else {
            Panel::SteamOptions
        }
    }
    pub(crate) fn local_only(&self) -> bool {
        self.prefs.local_only || self.local.as_ref().is_some_and(|l| l.inspect)
    }

    pub(crate) fn archive(&self, id: u64) -> Option<&Report> {
        if self.prefs.hidden.contains(&id) {
            return None;
        }
        self.local.as_ref()?.info.archives.get(&id)
    }

    pub(crate) fn saved_users(&self) -> BTreeSet<u64> {
        let Some(local) = &self.local else {
            return BTreeSet::new();
        };
        let pages = [&self.prefs.home, &self.prefs.last_page]
            .into_iter()
            .filter_map(|page| match page {
                Home::Account(id) => Some(id),
                _ => None,
            });
        local
            .info
            .reports
            .keys()
            .chain(local.info.archives.keys())
            .chain(&local.info.damaged)
            .chain(self.prefs.aliases.keys())
            .chain(&self.prefs.hidden)
            .chain(self.prefs.preferred.values())
            .chain(
                self.prefs
                    .history
                    .iter()
                    .filter_map(|entry| entry.user.as_ref()),
            )
            .chain(pages)
            .copied()
            .filter(|&id| friend_code(id).is_some())
            .collect()
    }
    pub(crate) fn erase_obstacle(&self, which: Scope) -> Option<&'static str> {
        let Some(local) = &self.local else {
            return Some(crate::tr!(
                "В деморежиме нет сохранённых данных.",
                "Demo mode has no saved data."
            ));
        };
        if local.inspect {
            return Some(crate::tr!(
                "В режиме просмотра изменения на диске отключены.",
                "Changes can’t be saved in preview mode."
            ));
        }
        if self.file.is_none() || self.save_error || self.library_error && which == Scope::All {
            return Some(crate::tr!(
                "Проверьте доступ к файлам GameJetty и перезапустите программу.",
                "Check the permissions for your GameJetty files and restart the app."
            ));
        }
        if self.changing_art.is_some()
            || self.backup_running()
            || self.sync.refreshing()
            || local.importing
            || local.scanning
            || self.launch.is_some()
            || !self.downloads.waiting.is_empty()
        {
            return Some(crate::tr!(
                "Дождитесь завершения текущего действия и повторите.",
                "Wait for the current action to finish and try again."
            ));
        }
        if let Scope::Profile(id) = which
            && !self.saved_users().contains(&id)
        {
            return Some(crate::tr!(
                "Локальная копия профиля не найдена.",
                "No local copy of this profile was found."
            ));
        }
        None
    }
    pub(crate) fn may_erase(&self, which: Scope) -> bool {
        self.panel == Panel::Erase(which) && self.erase_obstacle(which).is_none()
    }
    pub(crate) fn erase_local(&mut self, which: Scope) -> Task<Msg> {
        if !self.may_erase(which) {
            return Task::none();
        }
        let Some(file) = &self.file else {
            return Task::none();
        };
        if storage::erase(file, which).is_err() {
            self.privacy_note = Some(crate::tr!(
                "Очистка не завершена. Закройте другие копии GameJetty и проверьте файлы в папке данных.",
                "Cleanup was incomplete. Close other instances of GameJetty and check the files in the data folder."
            ));
            return self.update(Msg::Show(Panel::Privacy));
        }
        match which {
            Scope::All => {
                self.file = None;
                self.library_file = None;
                iced::exit()
            }
            Scope::Profile(id) => {
                self.clear_profile(id);
                self.privacy_note = Some(crate::tr!(
                    "Данные профиля удалены. Для повторного импорта откройте «Аккаунты».",
                    "Profile data deleted. Go to Accounts to import it again."
                ));
                Task::batch([
                    self.update(Msg::Show(Panel::Privacy)),
                    operation::snap_to("games", operation::RelativeOffset::START),
                ])
            }
        }
    }
    pub(crate) fn clear_profile(&mut self, id: u64) {
        let Some(local) = &mut self.local else { return };
        self.prefs.forget(id);
        self.sync.forget(id);
        if self.one_choice.is_some_and(|(_, user)| user == id) {
            self.one_choice = None;
        }
        self.changes.forget(id);
        local.info.reports.remove(&id);
        local.info.archives.remove(&id);
        local.info.damaged.remove(&id);
        local.info.checks.remove(&id);
        local.notice = None;
        self.draft.clear();
        self.copied_friend = None;
        if let Some(index) = local.info.profiles.iter().position(|p| p.id == id) {
            if self.db.filter == Filter::Account(index) {
                self.db.filter = Filter::All;
            }
            for game in &mut self.db.games {
                game.access.retain(|(owner, _)| *owner != index);
            }
            self.db
                .games
                .retain(|game| game.external || game.installed || !game.access.is_empty());
            self.selected = 0;
            self.art.clear();
            self.motion.reset();
            self.apply_visibility();
        }
    }
}
