//! Last set of changes between complete Steam reports. Nothing is written to disk.
use crate::{
    library::Game,
    licenses::{Access, Report},
    steam::Info,
    tr, tr_format,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Own,
    Family,
    Both,
}
impl Kind {
    fn from(a: &Access) -> Option<Self> {
        match (a.own, a.family > 0) {
            (true, true) => Some(Self::Both),
            (false, true) => Some(Self::Family),
            (true, false) => Some(Self::Own),
            _ => None,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Own => tr!("Своя", "Owned"),
            Self::Family => "Steam Family",
            Self::Both => tr!("Своя и Steam Family", "Owned and Steam Family"),
        }
    }
}
type Transition = (Option<Kind>, Option<Kind>);
fn compare(before: &Report, after: &Report) -> BTreeMap<u32, Transition> {
    if before.unresolved != 0 || after.unresolved != 0 {
        return BTreeMap::new();
    }
    let mut changed = BTreeMap::new();
    for &id in before.games.keys().chain(
        after
            .games
            .keys()
            .filter(|id| !before.games.contains_key(*id)),
    ) {
        // Steam omits some titles when uninstalled. Hiding or removing local files is not a license change.
        if before.waiting_ids.contains(&id) || after.waiting_ids.contains(&id) {
            continue;
        }
        let a = before.games.get(&id);
        let b = after.games.get(&id);
        if a.is_some_and(|r| r.hidden) || b.is_some_and(|r| r.hidden) {
            continue;
        }
        let change = (a.and_then(Kind::from), b.and_then(Kind::from));
        if change.0 != change.1 {
            changed.insert(id, change);
        }
    }
    changed
}
pub(crate) struct Entry {
    pub(crate) profile: u64,
    pub(crate) name: String,
    app: u32,
    change: Transition,
}
impl Entry {
    pub(crate) fn label(&self) -> String {
        match self.change {
            (None, Some(a)) => tr_format!("Добавлено · {}", "Added · {}", a.label()),
            (Some(a), None) => tr_format!("Выбыло · {}", "Removed · {}", a.label()),
            (Some(a), Some(b)) => format!("{}  →  {}", a.label(), b.label()),
            _ => String::new(),
        }
    }
}
#[derive(Default)]
pub(crate) struct Changes {
    pub(crate) entries: Vec<Entry>,
    pub(crate) unread: bool,
}
impl Changes {
    pub(crate) fn totals(&self) -> [usize; 3] {
        let mut totals = [0; 3];
        for e in &self.entries {
            totals[if e.change.0.is_none() {
                0
            } else if e.change.1.is_none() {
                1
            } else {
                2
            }] += 1
        }
        totals
    }
    pub(crate) fn summary(&self) -> String {
        let [added, lost, changed] = self.totals();
        let mut fields = Vec::new();
        if added > 0 {
            fields.push(tr_format!("Добавлено {added}", "Added {added}"))
        }
        if lost > 0 {
            fields.push(tr_format!("Выбыло {lost}", "Removed {lost}"))
        }
        if changed > 0 {
            fields.push(tr_format!(
                "Изменён доступ {changed}",
                "Access changed {changed}"
            ))
        }
        fields.join("  ·  ")
    }
    pub(crate) fn forget(&mut self, profile: u64) {
        self.entries.retain(|e| e.profile != profile);
        self.unread &= !self.entries.is_empty();
    }
    pub(crate) fn observe(
        &mut self,
        old: &Info,
        next: &Info,
        previous: &[Game],
        current: &[Game],
        hidden: &BTreeSet<u64>,
    ) {
        self.entries.retain(|e| {
            !hidden.contains(&e.profile)
                && next
                    .reports
                    .get(&e.profile)
                    .is_some_and(|r| !r.games.get(&e.app).is_some_and(|a| a.hidden))
        });
        self.unread &= !self.entries.is_empty();
        let mut entries = Vec::new();
        for (&profile, after) in &next.reports {
            if hidden.contains(&profile) {
                continue;
            }
            let Some(before) = old.reports.get(&profile) else {
                continue;
            };
            for (app, change) in compare(before, after) {
                entries.push(Entry {
                    profile,
                    name: String::new(),
                    app,
                    change,
                });
            }
        }
        if entries.is_empty() {
            return;
        }
        let names = previous
            .iter()
            .chain(current)
            .map(|g| (g.id, &g.name))
            .collect::<HashMap<_, _>>();
        for entry in &mut entries {
            entry.name = names
                .get(&entry.app)
                .map_or_else(|| format!("AppID {}", entry.app), |n| (*n).clone());
        }
        entries.sort_by(|a, b| a.profile.cmp(&b.profile).then_with(|| a.name.cmp(&b.name)));
        self.entries = entries;
        self.unread = true;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        App, Local, Msg, Panel,
        library::Library,
        licenses::{Access, Report},
        steam::{Info, Profile, Snapshot},
    };
    use std::{path::PathBuf, sync::Arc};
    fn access(own: bool, family: u32) -> Access {
        Access {
            own,
            family,
            hidden: false,
        }
    }
    fn report(list: &[(u32, bool, u32)]) -> Report {
        Report {
            games: list
                .iter()
                .map(|&(id, own, family)| (id, access(own, family)))
                .collect(),
            ..Default::default()
        }
    }
    fn snapshot(data: Report) -> Arc<Snapshot> {
        let mut info = Info::default();
        info.found = true;
        info.folders.push(PathBuf::from("C:\\Fixture"));
        info.profiles.push(Profile {
            id: 99,
            name: "Anon".into(),
        });
        info.reports.insert(99, data);
        Arc::new(Snapshot {
            info,
            games: Vec::new(),
        })
    }
    #[test]
    fn change_cards_distinguish_ending_family_access_from_losing_a_game() {
        let a = report(&[
            (10, true, 0),
            (20, false, 2),
            (22, true, 3),
            (30, true, 0),
            (40, true, 1),
            (50, false, 2),
        ]);
        let b = report(&[
            (10, true, 0),
            (22, true, 0),
            (30, false, 1),
            (40, true, 2),
            (50, false, 1),
            (60, false, 1),
        ]);
        let c = compare(&a, &b);
        assert_eq!(c.len(), 4);
        assert_eq!(c[&20], (Some(Kind::Family), None));
        assert_eq!(c[&22], (Some(Kind::Both), Some(Kind::Own)));
        assert_eq!(c[&30], (Some(Kind::Own), Some(Kind::Family)));
        assert_eq!(c[&60], (None, Some(Kind::Family)));
    }
    #[test]
    fn change_cards_skip_partial_reports_install_only_and_hidden_items() {
        let mut a = report(&[(10, false, 1), (20, true, 0), (30, false, 1)]);
        let mut b = report(&[(30, true, 0), (50, false, 1)]);
        a.games.get_mut(&10).unwrap().hidden = true;
        b.games.get_mut(&30).unwrap().hidden = true;
        a.waiting_ids.insert(50);
        b.waiting_ids.insert(20);
        assert!(compare(&a, &b).is_empty());
        a.unresolved = 1;
        b.waiting_ids.clear();
        assert!(compare(&a, &b).is_empty());
        a.unresolved = 0;
        b.unresolved = 1;
        assert!(compare(&a, &b).is_empty());
    }
    #[test]
    fn change_cards_are_quiet_on_first_scan_and_cleared_on_hiding() {
        let mut app = App::with_library(Library::empty());
        app.local = Some(Local::default());
        let a = snapshot(report(&[(10, false, 1), (20, true, 0)]));
        let b = snapshot(report(&[(20, true, 0), (50, true, 0)]));
        let _ = app.update(Msg::Scanned(a.clone()));
        assert!(app.changes.entries.is_empty());
        let _ = app.update(Msg::Scanned(a.clone()));
        assert!(!app.changes.unread);
        let _ = app.update(Msg::Scanned(b.clone()));
        assert!(app.changes.unread);
        assert_eq!(app.changes.totals(), [1, 1, 0]);
        let _ = app.update(Msg::Show(Panel::Changes(0)));
        assert!(!app.changes.unread);
        assert_eq!(app.changes.entries.len(), 2);
        let _ = app.update(Msg::Scanned(b.clone()));
        assert!(!app.changes.unread);
        let _ = app.update(Msg::Show(Panel::Steam));
        let _ = app.update(Msg::Hide(99));
        assert!(app.changes.entries.is_empty());
        let _ = app.update(Msg::Scanned(a.clone()));
        assert!(app.changes.entries.is_empty());
        let _ = app.update(Msg::Hide(99));
        let _ = app.update(Msg::Scanned(b));
        let _ = app.update(Msg::DismissChanges);
        assert!(!app.changes.unread);
        assert_eq!(app.changes.entries.len(), 2);
        app.clear_profile(99);
        assert!(app.changes.entries.is_empty());
    }
}
