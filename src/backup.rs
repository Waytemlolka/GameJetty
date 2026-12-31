//! Manual, offline collection backups. A restore can append but never remove.
use crate::{organization::Organization, storage};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, io, path::Path, sync::Arc};

const FORMAT: &str = "GameJetty/1";
const MAX_GROUPS: usize = 512;
const MAX_ENTRIES: usize = 250_000;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Archive<T> {
    format: String,
    library: T,
}

pub(crate) struct Plan {
    before: Organization,
    pub(crate) library: Organization,
    // New favorites, new groups and additional memberships.
    pub(crate) additions: [usize; 3],
}
fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}
fn inspect(library: &Organization) -> io::Result<()> {
    if library.collections.len() > MAX_GROUPS
        || library.favorites.len()
            + library
                .collections
                .iter()
                .map(|g| g.games.len())
                .sum::<usize>()
            > MAX_ENTRIES
    {
        return Err(invalid());
    }
    library.validate()
}
fn encode(library: &Organization) -> io::Result<Vec<u8>> {
    inspect(library)?;
    let library = library.portable();
    if !library.portable_only() {
        return Err(invalid());
    }
    Ok(serde_json::to_vec_pretty(&Archive {
        format: FORMAT.to_owned(),
        library,
    })?)
}
fn parse(bytes: &[u8]) -> io::Result<Organization> {
    let archive: Archive<Organization> = serde_json::from_slice(bytes)?;
    if archive.format != FORMAT || !archive.library.portable_only() {
        return Err(invalid());
    }
    inspect(&archive.library)?;
    Ok(archive.library)
}
fn export(library: &Organization, path: &Path) -> io::Result<()> {
    storage::save_backup(path, &encode(library)?, |buf| parse(buf).map(drop))
}
fn read(path: &Path) -> io::Result<Organization> {
    if !storage::backup_path(path) {
        return Err(invalid());
    }
    parse(&storage::read(path)?)
}
fn plan(current: &Organization, incoming: &Organization) -> io::Result<Plan> {
    inspect(current)?;
    inspect(incoming)?;
    let mut library = current.clone();
    let incoming = library.match_links(incoming)?;
    let mut groups = library
        .collections
        .iter()
        .enumerate()
        .map(|(i, g)| (g.name.to_lowercase(), i))
        .collect::<HashMap<_, _>>();
    library.favorites.extend(&incoming.favorites);
    let mut links = 0;
    for group in &incoming.collections {
        let name = group.name.to_lowercase();
        if let Some(i) = groups.get(&name) {
            let games = &mut library.collections[*i].games;
            let old = games.len();
            games.extend(&group.games);
            links += games.len() - old;
        } else {
            links += group.games.len();
            groups.insert(name, library.collections.len());
            library.collections.push(group.clone());
        }
    }
    inspect(&library)?;
    let additions = [
        library.favorites.len() - current.favorites.len(),
        library.collections.len() - current.collections.len(),
        links,
    ];
    Ok(Plan {
        before: current.clone(),
        library,
        additions,
    })
}
use crate::{App, Msg, Panel, picker::Kind};
use iced::{Task, window};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    Export,
    Import,
}
pub(crate) type ResultData = Result<Option<Arc<Plan>>, ()>;
#[derive(Default)]
pub(crate) enum Status {
    #[default]
    Idle,
    Busy(Direction),
    Preview(Arc<Plan>),
    Exported,
    Applied,
    Identical,
    Failed(Direction),
    Changed,
}
impl App {
    pub(crate) fn backup_running(&self) -> bool {
        matches!(self.backup, Status::Busy(_))
    }
    fn backup_allowed(&self) -> bool {
        self.panel == Panel::Privacy
            && self.local.as_ref().is_some_and(|l| !l.inspect)
            && self.library_file.is_some()
            && !self.library_error
    }
    pub(crate) fn choose_backup(&mut self, how: Direction) -> Task<Msg> {
        if self.backup_running() || !self.backup_allowed() {
            return Task::none();
        }
        let Some(id) = self.window else {
            return Task::none();
        };
        self.backup = Status::Busy(how);
        let dialog = match how {
            Direction::Export => Kind::Export,
            Direction::Import => Kind::Import,
        };
        window::run(id, move |w| dialog.pick(w)).map(move |path| Msg::BackupFile(how, path))
    }
    pub(crate) fn run_backup(
        &mut self,
        how: Direction,
        file: Option<std::path::PathBuf>,
    ) -> Task<Msg> {
        if !matches!(self.backup,Status::Busy(d) if d==how) {
            return Task::none();
        }
        let Some(path) = file.filter(|_| self.backup_allowed()) else {
            self.backup = Status::Idle;
            return Task::none();
        };
        let snapshot = self.db.org.clone();
        Task::perform(
            async move {
                match how {
                    Direction::Export => export(&snapshot, &path).map(|_| None),
                    Direction::Import => read(&path)
                        .and_then(|incoming| plan(&snapshot, &incoming))
                        .map(|proposal| Some(Arc::new(proposal))),
                }
                .map_err(|_| ())
            },
            move |res| Msg::BackupResult(how, res),
        )
    }
    pub(crate) fn backup_result(&mut self, how: Direction, result: ResultData) {
        if !matches!(self.backup,Status::Busy(d) if d==how) {
            return;
        }
        self.backup = match result {
            Err(_) => Status::Failed(how),
            Ok(None) => Status::Exported,
            Ok(Some(_)) if !self.backup_allowed() => Status::Idle,
            Ok(Some(p)) if p.additions == [0; 3] => Status::Identical,
            Ok(Some(p)) => Status::Preview(p),
        };
    }
    pub(crate) fn restore_backup(&mut self) {
        if !self.backup_allowed() {
            return;
        }
        let (Some(file), Status::Preview(preview)) = (&self.library_file, &self.backup) else {
            return;
        };
        if Organization::load(file).as_ref().ok() != Some(&self.db.org)
            || preview.before != self.db.org
        {
            self.backup = Status::Changed;
        } else if preview.library.save(file).is_err() {
            self.backup = Status::Failed(Direction::Import);
        } else {
            self.db.org = preview.library.clone();
            self.library_revision = self.library_revision.wrapping_add(1);
            self.attach_external();
            self.backup = Status::Applied;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::organization::Collection;
    use std::{fs, path::PathBuf};
    #[test]
    fn backup_local_cards_do_not_transfer_executable_paths_or_history() {
        use crate::external::Entry;
        let mut a = sample();
        let k = 0x80000001;
        a.external
            .insert(k, Entry::new("One", Some(r"C:\Private\Secret.exe".into())));
        a.external
            .insert(k + 1, Entry::new("Not in a collection", None));
        a.collections[0].games.insert(k);
        a.favorites.insert(k);
        let bytes = encode(&a).unwrap();
        let json = std::str::from_utf8(&bytes).unwrap();
        for secret in [
            "Private",
            "path",
            "played",
            "Not in a collection",
            "Secret.exe",
        ] {
            assert!(!json.contains(secret))
        }
        let exported = parse(&bytes).unwrap();
        assert_eq!(exported.external.len(), 1);
        assert!(exported.external[&k].path.is_none());
        let stripped = plan(&Organization::default(), &exported).unwrap().library;
        let id = *stripped.external.keys().next().unwrap();
        assert!(stripped.favorites.contains(&id) && stripped.collections[0].games.contains(&id));
        assert_eq!(plan(&a, &exported).unwrap().library, a);
        let mut conflict = Organization::default();
        conflict.external.insert(k, Entry::new("Another", None));
        let result = plan(&conflict, &exported).unwrap().library;
        assert_eq!(result.external.len(), 2);
        assert!(!result.favorites.contains(&k));
        let invalid = serde_json::to_vec(&Archive {
            format: FORMAT.to_owned(),
            library: a,
        })
        .unwrap();
        assert!(parse(&invalid).is_err());
    }
    fn sample() -> Organization {
        Organization {
            pinned: Default::default(),
            external: Default::default(),
            favorites: [10, 20].into(),
            collections: vec![
                Collection::new("Ёж", [10, 20]),
                Collection::new("Буду играть", [45]),
            ],
        }
    }
    struct Folder(PathBuf);
    impl Folder {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "gj-backup-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }
    #[test]
    fn backup_preview_is_cancelable_and_stale_changes_cannot_overwrite_the_library() {
        let folder = Folder::new();
        let settings = folder.0.join("settings.json");
        let mut app = App::local_at(Some(settings));
        let library = app.library_file.clone().unwrap();
        app.panel = Panel::Privacy;
        let incoming = sample();
        let preview = Arc::new(plan(&app.db.org, &incoming).unwrap());
        app.backup = Status::Preview(preview.clone());
        let _ = app.update(Msg::CancelBackup);
        let _ = app.update(Msg::MergeBackup);
        assert!(app.db.org.collections.is_empty());
        assert!(!library.exists());
        app.backup = Status::Preview(preview.clone());
        let other = Organization {
            favorites: [777].into(),
            ..Organization::default()
        };
        other.save(&library).unwrap();
        app.restore_backup();
        assert!(matches!(app.backup, Status::Changed));
        assert_eq!(Organization::load(&library).unwrap(), other);
        app.db.org = other;
        app.backup = Status::Preview(preview);
        app.restore_backup();
        assert!(matches!(app.backup, Status::Changed));
        app.backup = Status::Preview(Arc::new(plan(&app.db.org, &incoming).unwrap()));
        let _ = app.update(Msg::MergeBackup);
        assert!(matches!(app.backup, Status::Applied));
        let restored = Organization::load(&library).unwrap();
        assert_eq!(restored, app.db.org);
        assert_eq!(restored.favorites, [10, 20, 777].into());
        app.inspect();
        assert!(!app.backup_allowed());
    }

    #[test]
    fn backup_roundtrip_has_no_settings_and_never_touches_foreign_files() {
        let folder = Folder::new();
        let file = folder.0.join("Подборка.gjbackup");
        let expected = sample();
        export(&expected, &file).unwrap();
        assert_eq!(read(&file).unwrap(), expected);
        let text = fs::read_to_string(&file).unwrap();
        for word in [
            "settings",
            "account",
            "path",
            "steam-",
            "preferred",
            "alias",
            "profile",
        ] {
            assert!(!text.contains(word));
        }
        export(&expected, &file).unwrap();
        assert!(export(&expected, &folder.0.join("settings.json")).is_err());
        assert!(export(&expected, &folder.0.join("games:other.gjbackup")).is_err());
        fs::write(&file, b"unrelated").unwrap();
        assert!(read(&file).is_err());
        assert!(export(&expected, &file).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"unrelated");
    }
    #[test]
    fn backup_merge_keeps_order_empty_groups_and_offline_ids() {
        let mut current = Organization {
            pinned: Default::default(),
            external: Default::default(),
            favorites: [10, 77].into(),
            collections: vec![
                Collection::new("Не трогать", []),
                Collection::new("ёж", [20, 21]),
            ],
        };
        let previous = current.clone();
        let preview = plan(&current, &sample()).unwrap();
        assert_eq!(preview.additions, [1, 1, 2]);
        assert_eq!(current, previous);
        current = preview.library;
        assert_eq!(current.favorites, [10, 20, 77].into());
        assert_eq!(current.collections[0], previous.collections[0]);
        assert_eq!(current.collections[1], Collection::new("ёж", [10, 20, 21]));
        assert_eq!(current.collections[2], Collection::new("Буду играть", [45]));
        assert_eq!(plan(&current, &sample()).unwrap().additions, [0; 3]);
    }
    #[test]
    fn backup_rejects_malformed_and_future_formats() {
        let text = String::from_utf8(encode(&sample()).unwrap()).unwrap();
        assert!(parse(text.replace("Ёж", "Буду играть").as_bytes()).is_err());
        assert!(parse(text.replace("Ёж", "   ").as_bytes()).is_err());
        assert!(parse(text.replace("45", "0").as_bytes()).is_err());
        assert!(parse(text.replace("GameJetty/1", "GameJetty/3").as_bytes()).is_err());
        assert!(parse(text.replacen('{', "{\"paths\":[],", 1).as_bytes()).is_err());
        let mut huge = sample();
        huge.collections = (0..=MAX_GROUPS)
            .map(|i| Collection::new(&format!("Set {i}"), []))
            .collect();
        assert!(plan(&Organization::default(), &huge).is_err());
    }
}
