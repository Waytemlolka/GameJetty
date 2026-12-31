//! User-picked Win32 executables. They never use Steam's actions, paths or account data.
use crate::{
    App, Msg, Panel,
    library::{Art, Game},
    organization::Organization,
    picker, storage, tr,
};
use iced::{Task, widget::operation, window};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    hash::BuildHasher,
    io,
    os::windows::fs::MetadataExt,
    path::{Component, Path, PathBuf, Prefix},
    process::Command,
};
const FIRST: u32 = 1 << 31;
const LIMIT: usize = 512;
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Entry {
    pub(crate) name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) path: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "is_zero")]
    played: u64,
}
fn is_zero(v: &u64) -> bool {
    *v == 0
}
impl Entry {
    pub(crate) fn new(name: &str, path: Option<PathBuf>) -> Self {
        Self {
            name: name.trim().to_owned(),
            path,
            played: 0,
        }
    }
    fn game(&self, id: u32) -> Game {
        let file = self.path.as_deref().filter(|p| available(p));
        Game {
            id,
            name: self.name.clone(),
            external: true,
            profiles: &[],
            access: vec![],
            kind: 1,
            installed: file.is_some(),
            hours: 0,
            last: "",
            size: String::new(),
            installed_bytes: None,
            default: None,
            played: self.played,
            paths: file
                .and_then(Path::parent)
                .map(Path::to_owned)
                .into_iter()
                .collect(),
            art: Art {
                cover: None,
                head: None,
                hero: None,
            },
        }
    }
}
fn valid_name(name: &str) -> bool {
    name == name.trim()
        && !name.is_empty()
        && name.chars().count() <= 64
        && !name.contains(['/', '\\'])
        && name.chars().all(crate::i18n::label_char)
}
fn valid_path(path: &Path) -> bool {
    path.is_absolute()
        && matches!(path.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_)))
        && path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
        && path.components().all(|c| match c {
            Component::Prefix(_) | Component::RootDir => true,
            Component::Normal(v) => v.to_str().is_some_and(|n| {
                !n.ends_with(['.', ' '])
                    && !n.contains([':', '"', '*', '?', '<', '>', '|'])
                    && n.chars().all(crate::i18n::label_char)
            }),
            _ => false,
        })
}
pub(crate) fn available(path: &Path) -> bool {
    if !valid_path(path) || !storage::local_volume(path) {
        return false;
    }
    // Check each component from the drive down, without following a junction to a network folder.
    path.ancestors()
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .all(|p| {
            p.symlink_metadata().is_ok_and(|m| {
                m.file_attributes()
                    & windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT
                    == 0
                    && if p == path { m.is_file() } else { m.is_dir() }
            })
        })
}
fn command(path: &Path) -> Option<Command> {
    if !available(path)
        || std::env::current_exe()
            .ok()
            .is_some_and(|exe| exe.as_os_str().eq_ignore_ascii_case(path.as_os_str()))
    {
        return None;
    }
    let mut process = Command::new(path);
    process.current_dir(path.parent()?);
    Some(process)
}
fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}
fn path_key(path: &Path) -> String {
    path.to_string_lossy().replace('/', "\\").to_lowercase()
}
impl Organization {
    pub(crate) fn valid_external(&self) -> bool {
        let mut names = BTreeSet::new();
        let mut paths = BTreeSet::new();
        self.external.len() <= LIMIT
            && self.external.iter().all(|(&id, game)| {
                id >= FIRST
                    && valid_name(&game.name)
                    && names.insert(game.name.to_lowercase())
                    && game
                        .path
                        .as_deref()
                        .is_none_or(|p| valid_path(p) && paths.insert(path_key(p)))
            })
    }
    fn vacant_link(&self, name: &str, avoid: impl Fn(u32) -> bool) -> Option<u32> {
        if self.external.len() >= LIMIT {
            return None;
        }
        let seed = std::collections::hash_map::RandomState::new().hash_one(name) as u32;
        (0..4096)
            .map(|offset| seed.wrapping_add(offset) | FIRST)
            .find(|id| !self.external.contains_key(id) && !avoid(*id))
    }
    fn used_titles(&self) -> BTreeSet<u32> {
        self.favorites
            .iter()
            .chain(self.collections.iter().flat_map(|group| group.games.iter()))
            .copied()
            .filter(|id| *id >= FIRST)
            .collect()
    }
    /// Export only named placeholders referenced by favorites or a collection.
    pub(crate) fn portable(&self) -> Self {
        let mut result = self.clone();
        result.pinned.clear();
        let used = result.used_titles();
        result.external.retain(|id, game| {
            game.path = None;
            game.played = 0;
            used.contains(id)
        });
        result
    }
    pub(crate) fn portable_only(&self) -> bool {
        self.pinned.is_empty()
            && self
                .external
                .values()
                .all(|g| g.path.is_none() && g.played == 0)
            && self
                .used_titles()
                .eq(&self.external.keys().copied().collect())
    }
    /// A backup has no executable authority. Reuse an existing title, otherwise keep an unlinked card.
    pub(crate) fn match_links(&mut self, source: &Self) -> io::Result<Self> {
        if !source.portable_only() {
            return Err(invalid());
        }
        let mut mapping = BTreeMap::new();
        for (&key, entry) in &source.external {
            let target = if let Some((&id, _)) = self
                .external
                .iter()
                .find(|(_, g)| g.name.to_lowercase() == entry.name.to_lowercase())
            {
                id
            } else {
                let id = self
                    .vacant_link(&entry.name, |_| false)
                    .ok_or_else(invalid)?;
                self.external.insert(id, entry.clone());
                id
            };
            mapping.insert(key, target);
        }
        let translate = |k: &u32| mapping.get(k).copied().unwrap_or(*k);
        let mut result = source.clone();
        result.favorites = result.favorites.iter().map(translate).collect();
        for group in &mut result.collections {
            group.games = group.games.iter().map(translate).collect()
        }
        Ok(result)
    }
}
#[derive(Clone)]
pub(crate) enum Act {
    Add,
    Edit(u32),
    Browse,
    Selected(Option<PathBuf>),
    Save,
    ConfirmRun(u32),
    Run(u32),
    ConfirmRemove(u32),
    Remove(u32),
    Move(u32),
    OpenSteam,
    CheckLocation,
}
#[derive(Default)]
pub(crate) struct Editor {
    pub(crate) file: Option<PathBuf>,
    pub(crate) picking: bool,
    pub(crate) error: Option<&'static str>,
}
impl App {
    pub(crate) fn attach_external(&mut self) {
        self.db.games.retain(|g| !g.external);
        if self.db.org.external.is_empty() {
            self.db.forget_external_filter();
            return;
        }
        let mut extras = Vec::new();
        let occupied = self.db.games.iter().map(|g| g.id).collect::<BTreeSet<_>>();
        for (&id, entry) in &self.db.org.external {
            if !occupied.contains(&id) {
                extras.push(entry.game(id))
            }
        }
        if let Some(dir) = self.library_file.as_deref().and_then(Path::parent) {
            crate::decoration::apply(dir, &mut extras)
        }
        self.db.games.extend(extras);
    }
    pub(crate) fn can_manage_external(&self) -> bool {
        self.can_change_art() && self.library_file.is_some() && !self.library_error
    }
    fn can_edit_link(&self) -> bool {
        self.can_manage_external()
            && self.launch.is_none()
            && self.changing_art.is_none()
            && !self.backup_running()
            && self
                .local
                .as_ref()
                .is_some_and(|l| !l.scanning && !l.importing)
    }
    fn visible_file(&self, id: u32) -> bool {
        self.db
            .games
            .iter()
            .enumerate()
            .any(|(i, g)| g.external && g.id == id && self.db.visible(i))
            && self.db.org.external.contains_key(&id)
    }
    pub(crate) fn can_save_link(&self) -> bool {
        let Panel::LocalEditor(editing) = self.panel else {
            return false;
        };
        let name = self.draft.trim();
        let Some(file) = self.editor.file.as_deref() else {
            return false;
        };
        let key = path_key(file);
        self.can_edit_link()
            && valid_name(name)
            && valid_path(file)
            && !self.db.org.external.iter().any(|(&id, entry)| {
                Some(id) != editing
                    && (entry.name.to_lowercase() == name.to_lowercase()
                        || entry.path.as_deref().is_some_and(|p| path_key(p) == key))
            })
    }
    fn edit_link(&mut self, id: Option<u32>, file: PathBuf) {
        if !self.can_edit_link() {
            return;
        }
        if command(&file).is_none() {
            self.editor.error = Some(tr!(
                "Выберите доступный .exe на локальном диске.",
                "Choose an accessible .exe on a local drive."
            ));
            return;
        }
        self.editor.file = Some(file.clone());
        self.editor.error = None;
        if id.is_none() && self.draft.trim().is_empty() {
            self.draft = file
                .file_stem()
                .and_then(|v| v.to_str())
                .unwrap_or_default()
                .chars()
                .take(64)
                .collect();
        }
        self.panel = Panel::LocalEditor(id);
    }
    fn save_external(&mut self, db: Organization, select: Option<u32>) -> bool {
        let Some(file) = self.library_file.as_ref() else {
            return false;
        };
        if !self.can_edit_link() || !db.valid_external() || db.save(file).is_err() {
            self.panel = Panel::Info(tr!(
                "Не удалось сохранить изменения. Проверьте доступ к библиотеке.",
                "Couldn’t save changes. Check access to the library."
            ));
            return false;
        }
        self.db.org = db;
        self.editor = Editor::default();
        self.draft.clear();
        self.library_revision = self.library_revision.wrapping_add(1);
        self.attach_external();
        self.selected = 0;
        self.panel = Panel::Closed;
        if let Some(id) = select
            && let Some(i) = self.db.games.iter().position(|g| g.id == id && g.external)
        {
            if !self.db.visible(i) {
                self.db.filter = crate::Filter::All;
            }
            if !self.db.visible(i) {
                self.db.filter = crate::Filter::External;
            }
            self.query.clear();
            self.selected = i;
            self.panel = Panel::Details(i);
        }
        self.motion.reset();
        true
    }
    fn pick_link(&mut self) -> Task<Msg> {
        if self.editor.picking || !self.can_edit_link() {
            return Task::none();
        }
        let Some(window) = self.window else {
            return Task::none();
        };
        self.editor.picking = true;
        window::run(window, |w| picker::Kind::Game.pick(w))
            .map(|selected| Msg::External(Act::Selected(selected)))
    }
    pub(crate) fn external_action(&mut self, action: Act) -> Task<Msg> {
        if self.launch.is_some() {
            return Task::none();
        }
        if let Act::Move(id) = action {
            if !self.local_only()
                && self.local.is_some()
                && !self.downloads.busy(id)
                && self
                    .db
                    .games
                    .iter()
                    .enumerate()
                    .any(|(i, g)| g.id == id && !g.external && g.installed && self.db.visible(i))
            {
                self.panel = Panel::MoveGame(id)
            }
            return Task::none();
        }
        if matches!(self.panel, Panel::MoveGame(_)) {
            if matches!(action, Act::CheckLocation) {
                self.panel = Panel::Closed;
                return self.update(Msg::Refresh);
            } else if matches!(action, Act::OpenSteam) && !self.local_only() {
                return self.native_event(crate::notification::Event::Steam);
            }
            return Task::none();
        }
        if !self.can_manage_external() {
            return Task::none();
        }
        match action {
            Act::Add if self.panel == Panel::Closed => {
                self.menu = None;
                self.draft.clear();
                self.editor = Editor::default();
                self.panel = Panel::LocalEditor(None);
                return self.pick_link();
            }
            Act::Edit(id) if self.visible_file(id) => {
                let entry = &self.db.org.external[&id];
                self.editor = Editor {
                    file: entry.path.clone(),
                    ..Editor::default()
                };
                self.draft = entry.name.clone();
                self.panel = Panel::LocalEditor(Some(id));
                return operation::focus("local-title");
            }
            Act::Browse if matches!(self.panel, Panel::LocalEditor(_)) => return self.pick_link(),
            Act::Selected(path) if self.editor.picking => {
                self.editor.picking = false;
                if let Panel::LocalEditor(id) = self.panel {
                    if let Some(file) = path {
                        self.edit_link(id, file);
                        return operation::focus("local-title");
                    }
                    if id.is_none() && self.editor.file.is_none() {
                        self.panel = Panel::Closed
                    }
                }
            }
            Act::Save if self.can_save_link() => {
                let Panel::LocalEditor(editing) = self.panel else {
                    return Task::none();
                };
                let Some(path) = self.editor.file.clone().filter(|p| command(p).is_some()) else {
                    self.editor.error = Some(tr!(
                        "Файл не найден. Выберите его заново.",
                        "File unavailable. Choose it again."
                    ));
                    return Task::none();
                };
                let mut next = self.db.org.clone();
                let Some(id) = editing.or_else(|| {
                    next.vacant_link(&self.draft, |key| self.db.games.iter().any(|g| g.id == key))
                }) else {
                    self.editor.error = Some(tr!(
                        "Достигнут лимит в 512 ярлыков.",
                        "The 512 shortcut limit has been reached."
                    ));
                    return Task::none();
                };
                let mut entry = Entry::new(&self.draft, Some(path));
                if let Some(old) = next.external.get(&id) {
                    entry.played = old.played
                }
                next.external.insert(id, entry);
                if self.save_external(next, Some(id)) {
                    return operation::snap_to("games", operation::RelativeOffset::START);
                }
            }
            Act::ConfirmRemove(id) if self.visible_file(id) => self.panel = Panel::RemoveLocal(id),
            Act::Remove(id) if self.panel == Panel::RemoveLocal(id) && self.visible_file(id) => {
                let mut next = self.db.org.clone();
                next.external.remove(&id);
                next.pinned.remove(&id);
                next.favorites.remove(&id);
                for group in &mut next.collections {
                    group.games.remove(&id);
                }
                if self.save_external(next, None) {
                    if self
                        .prefs
                        .history
                        .iter()
                        .any(|entry| entry.game == id && entry.user.is_none())
                    {
                        self.prefs
                            .history
                            .retain(|entry| entry.game != id || entry.user.is_some());
                        self.save_preferences();
                    }
                    if let Some(dir) = self.library_file.as_deref().and_then(Path::parent) {
                        use crate::decoration::Slot;
                        for slot in [Slot::Cover, Slot::Banner] {
                            self.art.forget_custom(id, slot);
                            let _ = storage::edit_art(&slot.path(dir, id), None);
                        }
                    }
                    return operation::snap_to("games", operation::RelativeOffset::START);
                }
            }
            Act::ConfirmRun(id) if self.visible_file(id) => {
                if self.db.org.external[&id]
                    .path
                    .as_deref()
                    .and_then(command)
                    .is_some()
                {
                    self.panel = Panel::RunLocal(id)
                } else {
                    return self.external_action(Act::Edit(id));
                }
            }
            Act::Run(id)
                if self.panel == Panel::RunLocal(id)
                    && self.can_edit_link()
                    && self.visible_file(id) =>
            {
                let process = self.db.org.external[&id].path.as_deref().and_then(command);
                if process.and_then(|mut cmd| cmd.spawn().ok()).is_none() {
                    self.panel = Panel::Info(tr!(
                        "Не удалось запустить игру. Проверьте выбранный .exe.",
                        "Couldn’t launch the game. Check the selected .exe."
                    ));
                    return Task::none();
                }
                self.panel = Panel::Closed;
                self.db.record_launch(id);
                self.remember_launch(id, None);
                if let Some(entry) = self.db.org.external.get_mut(&id)
                    && let Some(g) = self.db.games.iter().find(|g| g.id == id && g.external)
                {
                    entry.played = g.played;
                    if let Some(file) = &self.library_file {
                        self.library_error = self.db.org.save(file).is_err();
                    }
                }
                self.motion.reset();
                return Task::batch([
                    operation::snap_to("games", operation::RelativeOffset::START),
                    self.update(Msg::Park(crate::desktop::Reason::Game)),
                ]);
            }
            _ => (),
        }
        Task::none()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Local,
        library::{Filter, Library},
    };
    struct Dir(PathBuf);
    impl Dir {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "gj-shortcut-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            ));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn exe(&self) -> PathBuf {
            let file = self.0.join("A game.exe");
            std::fs::write(&file, b"fixture").unwrap();
            file
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).unwrap();
        }
    }
    #[test]
    fn move_help_is_only_for_an_installed_steam_title_and_never_acts_on_open() {
        let mut app = App::default();
        let id = app.db.games.iter().find(|g| g.installed).unwrap().id;
        let action = Msg::External(Act::Move(id));
        let _ = app.update(action.clone());
        assert_eq!(app.panel, Panel::Closed);
        app.local = Some(Local::default());
        app.prefs.local_only = true;
        let _ = app.update(action.clone());
        assert_eq!(app.panel, Panel::Closed);
        app.prefs.local_only = false;
        let _ = app.update(action);
        assert_eq!(app.panel, Panel::MoveGame(id));
        assert!(app.launch.is_none());
        let _ = app.update(Msg::Escape);
        assert_eq!(app.panel, Panel::Closed);
        let id = app.db.games.iter().find(|g| !g.installed).unwrap().id;
        let _ = app.update(Msg::External(Act::Move(id)));
        assert_eq!(app.panel, Panel::Closed);
    }
    #[test]
    fn external_paths_must_be_local_executables_without_options() {
        let folder = Dir::new();
        let exe = folder.exe();
        assert!(available(&exe));
        for v in [
            r"game.exe",
            r"C:\Folder\game.exe /run",
            r"\\server\games\a.exe",
            r"\\?\C:\games\a.exe",
            r"C:\dir\..\a.exe",
            r"C:\folder\my game.lnk",
            r"C:\folder\a:stream.exe",
            r"C:\folder\..\..\a.exe",
            r"C:\folder\game.bat",
        ] {
            assert!(!valid_path(Path::new(v)));
        }
        assert!(!available(&folder.0));
        assert!(!available(&folder.0.join("missing.exe")));
        let cmd = command(&exe).unwrap();
        assert_eq!(cmd.get_program(), exe.as_os_str());
        assert_eq!(cmd.get_current_dir(), exe.parent());
        assert_eq!(cmd.get_args().len(), 0);
    }
    #[test]
    fn external_games_do_not_enter_a_steam_account_or_dispatch_steam_actions() {
        let folder = Dir::new();
        let exe = folder.exe();
        let mut app = App::local_at(Some(folder.0.join("settings.json")));
        app.local = Some(Local::default());
        let id = FIRST;
        app.db
            .org
            .external
            .insert(id, Entry::new("Solo", Some(exe.clone())));
        app.attach_external();
        assert_eq!(app.db.count(Filter::All), 1);
        assert_eq!(app.db.count(Filter::Installed), 1);
        for f in [
            Filter::Account(0),
            Filter::Family,
            Filter::Hidden,
            Filter::Personal,
        ] {
            assert_eq!(app.db.count(f), 0)
        }
        assert!(app.launch_users(0).is_empty());
        for cmd in [
            Msg::Uninstall(id),
            Msg::Play(id, 123),
            Msg::Install(id, 123),
            Msg::Store(0),
        ] {
            let _ = app.update(cmd);
            assert!(app.launch.is_none());
            assert_eq!(app.panel, Panel::Closed);
        }
        let _ = app.update(Msg::External(Act::Run(id)));
        assert_eq!(app.panel, Panel::Closed);
        let _ = app.update(Msg::External(Act::ConfirmRun(id)));
        assert_eq!(app.panel, Panel::RunLocal(id));
        let _ = app.update(Msg::Escape);
        assert!(exe.exists());
        app.inspect();
        assert!(!app.can_manage_external());
        let _ = app.update(Msg::External(Act::ConfirmRun(id)));
        assert_ne!(app.panel, Panel::RunLocal(id));
    }
    #[test]
    fn external_link_survives_rescan_removal_is_shortcut_only() {
        let folder = Dir::new();
        let exe = folder.exe();
        let settings = folder.0.join("settings.json");
        let mut app = App::local_at(Some(settings.clone()));
        app.edit_link(None, exe.clone());
        app.draft = "С друзьями".into();
        let _ = app.update(Msg::External(Act::Save));
        let id = *app.db.org.external.keys().next().unwrap();
        assert!(id >= FIRST);
        let _ = app.update(Msg::Star(id));
        app.db
            .org
            .collections
            .push(crate::organization::Collection::new("One", [id]));
        app.db.org.save(&folder.0.join("library.json")).unwrap();
        let mut loaded = App::local_at(Some(settings));
        let _ = loaded.update(Msg::Scanned(Default::default()));
        assert_eq!(loaded.db.count(Filter::Starred), 1);
        assert_eq!(loaded.db.games[0].name, "С друзьями");
        assert!(loaded.db.games[0].external);
        assert!(loaded.db.games[0].installed);
        loaded.edit_link(None, exe.clone());
        loaded.draft = "Other".into();
        assert!(!loaded.can_save_link());
        let _ = loaded.update(Msg::Show(Panel::Closed));
        let _ = loaded.update(Msg::External(Act::Remove(id)));
        assert_eq!(loaded.db.count(Filter::All), 1);
        loaded.db.refine(Filter::Starred);
        loaded.db.refine(Filter::External);
        let _ = loaded.update(Msg::External(Act::ConfirmRemove(id)));
        let _ = loaded.update(Msg::External(Act::Remove(id)));
        assert_eq!(loaded.db.count(Filter::All), 0);
        assert_eq!(loaded.db.conditions(), &[Filter::Starred]);
        let result = Organization::load(&folder.0.join("library.json")).unwrap();
        assert!(
            result.external.is_empty()
                && result.collections[0].games.is_empty()
                && result.favorites.is_empty()
        );
        assert!(exe.exists());
    }
    #[test]
    fn external_entries_with_missing_files_stay_editable_and_cannot_run() {
        let mut app = App::with_library(Library::empty());
        app.db
            .org
            .external
            .insert(FIRST, Entry::new("Offline", None));
        app.attach_external();
        assert!(!app.db.games[0].installed);
        assert_eq!(app.db.count(Filter::Missing), 1);
        assert_eq!(app.db.count(Filter::External), 1);
        assert!(app.db.games[0].paths.is_empty());
    }
}
