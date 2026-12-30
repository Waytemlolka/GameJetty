//! Startup navigation uses Steam IDs and unique collection names, never row positions.
use crate::{App, Filter, settings::Home};
impl App {
    pub(crate) fn home_for(&self, section: Filter) -> Home {
        match section {
            Filter::Account(i) => self
                .local
                .as_ref()
                .map_or(Home::Account(i as u64), |local| {
                    local
                        .info
                        .profiles
                        .get(i)
                        .map_or(Home::All, |p| Home::Account(p.id))
                }),
            Filter::Collection(i) => self
                .db
                .org
                .collections
                .get(i)
                .map_or(Home::All, |c| Home::Collection(c.name.clone())),
            Filter::Starred => Home::Starred,
            Filter::Installed => Home::Installed,
            Filter::Missing => Home::Missing,
            _ => Home::All,
        }
    }
    pub(crate) fn open_home(&mut self) {
        self.home_pending = false;
        let page = if self.prefs.home == Home::Last {
            &self.prefs.last_page
        } else {
            &self.prefs.home
        };
        self.db.filter = match page {
            Home::Installed => Filter::Installed,
            Home::Missing => Filter::Missing,
            Home::Starred => Filter::Starred,
            Home::Account(id) if !self.prefs.hidden.contains(id) => self
                .local
                .as_ref()
                .and_then(|l| l.info.profiles.iter().position(|p| p.id == *id))
                .map_or(Filter::All, Filter::Account),
            Home::Collection(name) => self
                .db
                .org
                .collections
                .iter()
                .position(|c| c.name == *name)
                .map_or(Filter::All, Filter::Collection),
            _ => Filter::All,
        }
    }
    pub(crate) fn update_collection_home(&mut self, old: &str, new: Option<&str>) -> bool {
        let mut changed = false;
        for page in [&mut self.prefs.home, &mut self.prefs.last_page] {
            if matches!(page,Home::Collection(name) if name==old) {
                *page = new.map_or(Home::All, |name| Home::Collection(name.into()));
                changed = true;
            }
        }
        changed
    }
}
