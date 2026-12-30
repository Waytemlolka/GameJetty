//! Windows Steam inventory. Reads metadata only. An install never supplies a license.
use crate::art::Source;
use crate::library::{Art, Game};
use iced::widget::image::Handle;
use keyvalues_parser::{Obj, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::{Component, Path, PathBuf},
};

#[derive(Clone)]
pub struct Profile {
    pub id: u64,
    pub name: String,
}
#[derive(Clone, Default)]
pub struct Info {
    pub found: bool,
    pub active: Option<u64>,
    pub profiles: Vec<Profile>,
    pub avatars: BTreeMap<u64, Handle>,
    unnamed: BTreeSet<u64>,
    pub folders: Vec<PathBuf>,
    pub problems: usize,
    catalog_warnings: usize,
    pub checks: BTreeMap<u64, Comparison>,
    pub reports: BTreeMap<u64, crate::licenses::Report>,
    pub archives: BTreeMap<u64, crate::licenses::Report>,
    pub damaged: BTreeSet<u64>,
}
#[derive(Default)]
pub struct Snapshot {
    pub info: Info,
    pub games: Vec<Game>,
}
impl Snapshot {
    pub(crate) fn is_incomplete_for(&self, previous: &[Game]) -> bool {
        if !self.info.found || self.info.folders.is_empty() {
            return true;
        }
        // A missing catalog entry still produces a game with its AppID. It
        // cannot explain another AppID disappearing after a valid uninstall.
        if self.info.problems <= self.info.catalog_warnings {
            return false;
        }
        let current: BTreeSet<_> = self.games.iter().map(|g| g.id).collect();
        previous
            .iter()
            .any(|g| !g.external && !current.contains(&g.id))
    }
}
// Don't dump user identifiers, artwork or library paths in message traces.
impl std::fmt::Debug for Snapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Snapshot")
            .field("count", &self.games.len())
            .finish()
    }
}
#[cfg(windows)]
pub fn root() -> Option<PathBuf> {
    use winreg::{
        RegKey,
        enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE},
    };
    let mut candidates = Vec::new();
    for (hive, path, key) in [
        (HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath"),
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Valve\Steam",
            "InstallPath",
        ),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\Valve\Steam", "InstallPath"),
    ] {
        if let Ok(dir) = RegKey::predef(hive)
            .open_subkey(path)
            .and_then(|k| k.get_value::<String, _>(key))
        {
            candidates.push(PathBuf::from(dir.replace('/', r"\")));
        }
    }
    for env in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(dir) = std::env::var_os(env) {
            candidates.push(PathBuf::from(dir).join("Steam"))
        }
    }
    candidates
        .into_iter()
        .find(|p| local_path(p) && (p.join("steamapps").is_dir() || p.join("steam.exe").is_file()))
}
#[cfg(not(windows))]
pub fn root() -> Option<PathBuf> {
    None
}
fn local_path(path: &Path) -> bool {
    crate::storage::local_volume(path)
}
pub fn discover() -> Snapshot {
    let location = crate::settings::location();
    let mut snapshot = discover_at(root(), location.as_deref().and_then(Path::parent));
    if snapshot.info.found {
        snapshot.info.active = active_user();
    }
    snapshot
}
fn discover_at(dir: Option<PathBuf>, data: Option<&Path>) -> Snapshot {
    let mut snapshot = scan(dir.clone());
    let mut saved = BTreeMap::new();
    if let Some(data) = data {
        match crate::storage::report_ids(data) {
            Ok(ids) => {
                for id in ids {
                    if let Some(r) =
                        crate::licenses::load_file(&data.join(crate::storage::report_name(id)))
                    {
                        saved.insert(id, r);
                    } else {
                        snapshot.info.damaged.insert(id);
                        snapshot.info.problems += 1;
                    }
                }
            }
            Err(_) => snapshot.info.problems += 1,
        }
    }
    if let Some(dir) = dir {
        add_licenses(&dir, &mut snapshot, |id| saved.remove(&id));
    }
    // A profile missing in loginusers cannot be used to switch or launch.
    // Expose its saved AppIDs only on explicit request in Settings.
    if let Some(data) = data {
        crate::decoration::apply(data, &mut snapshot.games);
    }
    snapshot.info.archives.extend(saved);
    snapshot
}
fn steam_id(account: u32) -> Option<u64> {
    (account != 0).then_some(76_561_197_960_265_728 + u64::from(account))
}

#[cfg(windows)]
pub(crate) fn process_path(pid: u32) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
        },
    };
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    // SAFETY: query only, the buffer has len UTF-16 units and the handle is closed once.
    let ok = unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let result = QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &mut len);
        CloseHandle(handle);
        result != 0
    };
    if !ok {
        return None;
    }
    Some(std::ffi::OsString::from_wide(&path[..len as usize]).into())
}

#[cfg(windows)]
pub fn running() -> Option<(u64, PathBuf)> {
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};
    let process = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Valve\Steam\ActiveProcess")
        .ok()?;
    let account = steam_id(process.get_value("ActiveUser").ok()?)?;
    let pid: u32 = process.get_value("pid").ok()?;
    // A previous session may leave registry values behind. Verify the running client.
    let path = process_path(pid)?;
    path.file_name()?
        .eq_ignore_ascii_case("steam.exe")
        .then_some((account, path))
}
pub fn active_user() -> Option<u64> {
    running().map(|v| v.0)
}
#[cfg(not(windows))]
pub fn running() -> Option<(u64, PathBuf)> {
    None
}

pub(crate) fn read_obj(path: &Path, tag: &str) -> Option<Obj<'static>> {
    let mut text = String::new();
    let max = 4 * 1024 * 1024;
    fs::File::open(path)
        .ok()?
        .take(max + 1)
        .read_to_string(&mut text)
        .ok()?;
    if text.len() > max as usize {
        return None;
    }
    let data = keyvalues_parser::parse(text.trim_start_matches('\u{feff}')).ok()?;
    if !data.key.eq_ignore_ascii_case(tag) {
        return None;
    }
    match data.value {
        Value::Obj(obj) => Some(obj.into_owned()),
        _ => None,
    }
}
pub(crate) fn field<'a>(obj: &'a Obj<'_>, key: &str) -> Option<&'a str> {
    obj.iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))?
        .1
        .first()?
        .get_str()
}
#[derive(Default)]
pub(crate) struct PlayHistory {
    pub games: BTreeSet<u32>,
    pub incomplete: bool,
}

pub(crate) fn played(root: &Path, id: u64) -> PlayHistory {
    let path = root.join(format!("userdata/{}/config/localconfig.vdf", id as u32));
    let mut history = PlayHistory {
        incomplete: true,
        ..Default::default()
    };
    let Some(data) = read_obj(&path, "UserLocalConfigStore") else {
        return history;
    };
    let mut obj = &data;
    for name in ["Software", "Valve", "Steam", "apps"] {
        let Some(child) = obj
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .and_then(|(_, v)| v.first()?.get_obj())
        else {
            return history;
        };
        obj = child;
    }
    history.incomplete = false;
    for (id, values) in obj.iter() {
        let Ok(id) = id.parse::<u32>() else { continue };
        let Some(app) = values.first().and_then(Value::get_obj) else {
            history.incomplete = true;
            continue;
        };
        for key in ["Playtime", "LastPlayed"] {
            if let Some(value) = field(app, key) {
                match value.parse::<u64>() {
                    Ok(0) => (),
                    Ok(_) => {
                        history.games.insert(id);
                        break;
                    }
                    Err(_) => history.incomplete = true,
                }
            }
        }
    }
    history
}
fn unnamed_profile(id: u64) -> String {
    crate::tr_format!("Профиль •{:04}", "Profile •{:04}", id % 10000)
}

impl Info {
    pub(crate) fn relocalize_profiles(&mut self) {
        for p in &mut self.profiles {
            if self.unnamed.contains(&p.id) {
                p.name = unnamed_profile(p.id);
            }
        }
    }
}

fn profiles(root: &Path, info: &mut Info) {
    let file = root.join("config/loginusers.vdf");
    let Some(users) = read_obj(&file, "users") else {
        info.problems += usize::from(file.exists());
        return;
    };
    for (key, values) in users.iter() {
        let Ok(id) = key.parse::<u64>() else { continue };
        if key.len() != 17 || crate::friend_code(id).is_none() {
            continue;
        }
        let Some(user) = values.first().and_then(Value::get_obj) else {
            continue;
        };
        // Some players deliberately use a blank nickname. Never substitute AccountName.
        let mut name:String=field(user,"PersonaName").unwrap_or("").trim().chars()
            .filter(|&c|!c.is_control() && !matches!(c,'\u{ad}'|'\u{200b}'..='\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2060}'..='\u{206f}'|'\u{2800}'|'\u{3164}'|'\u{feff}'|'\u{e0000}'..='\u{e007f}'))
            .take(64).collect();
        if name.trim().is_empty() {
            info.unnamed.insert(id);
            name = unnamed_profile(id);
        }
        info.profiles.push(Profile { id, name });
    }
}
pub(crate) fn folders(root: &Path, info: &mut Info) -> Vec<PathBuf> {
    let mut dirs = vec![root.to_owned()];
    let file = root.join("steamapps/libraryfolders.vdf");
    let file = if file.is_file() {
        file
    } else {
        root.join("config/libraryfolders.vdf")
    };
    if let Some(vdf) = read_obj(&file, "libraryfolders") {
        for (index, values) in vdf.iter() {
            if index.parse::<u32>().is_err() {
                continue;
            }
            for value in values {
                let Some(raw) = value.get_str().or_else(|| field(value.get_obj()?, "path")) else {
                    info.problems += 1;
                    continue;
                };
                let path = PathBuf::from(raw);
                if !local_path(&path) {
                    info.problems += 1;
                    continue;
                }
                if !dirs
                    .iter()
                    .any(|dir| dir.to_string_lossy().eq_ignore_ascii_case(raw))
                {
                    dirs.push(path)
                }
            }
        }
    } else if file.exists() {
        info.problems += 1
    }
    dirs
}

struct Candidate {
    path: PathBuf,
    by_path: bool,
    legacy: bool,
}
impl Candidate {
    fn source(self) -> Source {
        if self.by_path {
            Source::Ready(Handle::from_path(self.path))
        } else {
            Source::Deferred(std::sync::Arc::new(crate::art::Request::Raw(self.path)))
        }
    }
}
fn art_handle(path: PathBuf) -> Option<Candidate> {
    let metadata = path.metadata().ok()?;
    if !metadata.is_file() || !(1..=10_000_000).contains(&metadata.len()) {
        return None;
    }
    let reader = image::ImageReader::open(&path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    let format = reader.format()?;
    let (x, y) = reader.into_dimensions().ok()?;
    if x == 0 || y == 0 || u64::from(x) * u64::from(y) > 8_000_000 {
        return None;
    }
    let legacy = format == image::ImageFormat::Png
        && (x, y) == (600, 900)
        && path.file_name()?.to_str()?.ends_with("library_600x900.jpg");
    let by_path = Some(format) == image::ImageFormat::from_path(&path).ok();
    Some(Candidate {
        path,
        by_path,
        legacy,
    })
}
fn artwork(root: &Path, id: u32, installed: bool) -> Art {
    let cache = root.join("appcache/librarycache");
    let base = cache.join(id.to_string());
    let mut dirs = vec![base.clone()];
    if let Ok(entries) = fs::read_dir(&base) {
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                dirs.push(entry.path())
            }
        }
    }
    dirs.sort();
    let find = |names: &[&str]| {
        names.iter().find_map(|name| {
            dirs.iter()
                .map(|d| d.join(name))
                .chain([cache.join(format!("{id}_{name}"))])
                .find_map(art_handle)
        })
    };
    let cover = find(&[
        "library_capsule.jpg",
        "library_capsule_russian.jpg",
        "library_capsule.png",
        "library_600x900.jpg",
        "library_600x900.png",
    ]);
    let head = find(&[
        "header.jpg",
        "library_header.jpg",
        "header_russian.jpg",
        "library_header_russian.jpg",
    ]);
    let need_alt = cover.as_ref().is_none_or(|p| p.legacy);
    let hero = (installed || need_alt)
        .then(|| find(&["library_hero.jpg", "library_hero.png"]))
        .flatten();
    let cover = if need_alt && (cover.is_some() || hero.is_some() || head.is_some()) {
        Some(Source::Deferred(std::sync::Arc::new(
            crate::art::Request::Poster {
                old: cover.map(|p| p.path),
                hero: hero.as_ref().map(|p| p.path.clone()),
                header: head.as_ref().map(|p| p.path.clone()),
            },
        )))
    } else {
        cover.map(Candidate::source)
    };
    let head = head.map(Candidate::source);
    Art {
        cover,
        hero: hero.map(Candidate::source).or_else(|| head.clone()),
        head,
    }
}

pub fn disk_size(n: u64) -> String {
    match n {
        0 => crate::tr!("Размер неизвестен", "Size unknown").to_owned(),
        n if n < 1_000_000_000 => crate::tr_format!("{} МБ", "{} MB", n.div_ceil(1_000_000)),
        n => crate::tr!(
            format!("{:.1} ГБ", n as f64 / 1e9).replace('.', ","),
            format!("{:.1} GB", n as f64 / 1e9)
        ),
    }
}

pub(crate) fn install_dir(obj: &Obj<'_>, apps: &Path) -> Option<PathBuf> {
    let dir = Path::new(field(obj, "installdir")?);
    if dir.as_os_str().is_empty() || !dir.components().all(|c| matches!(c, Component::Normal(_))) {
        return None;
    }
    let install = apps.join("common").join(dir);
    install.is_dir().then_some(install)
}

fn read_manifest(path: &Path, id: u32) -> Option<(Obj<'static>, u32)> {
    let obj = read_obj(path, "AppState")?;
    if field(&obj, "appid")?.parse::<u32>().ok()? != id {
        return None;
    }
    let flags = field(&obj, "StateFlags")?.parse::<u32>().ok()?;
    Some((obj, flags))
}
fn installed_game((obj, flags): (Obj<'_>, u32), apps: &Path, id: u32) -> Option<Game> {
    if flags & 4 == 0 || flags & 1 != 0 {
        return None;
    }
    let install = install_dir(&obj, apps)?;
    let name = field(&obj, "name")
        .filter(|s| !s.trim().is_empty())
        .map_or_else(|| format!("Steam App {id}"), str::to_owned);
    let bytes = |key| {
        field(&obj, key)
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or_default()
    };
    let size = bytes("SizeOnDisk");
    Some(Game {
        external: false,
        id,
        name,
        installed: true,
        profiles: &[],
        access: vec![],
        kind: 1,
        default: None,
        played: bytes("LastPlayed"),
        hours: 0,
        last: "",
        size: disk_size(size),
        installed_bytes: (size != 0).then_some(size),
        paths: vec![install],
        art: Art {
            cover: None,
            head: None,
            hero: None,
        },
    })
}
fn scan(root: Option<PathBuf>) -> Snapshot {
    let mut result = Snapshot::default();
    let Some(root) = root else { return result };
    let info = &mut result.info;
    info.found = true;
    profiles(&root, info);
    // Keep only small round thumbnails in memory, never copy or fetch profile data.
    let avatars = root.join("config/avatarcache");
    for p in info.profiles.iter().take(64) {
        if let Some(bitmap) = crate::art::avatar(&avatars.join(format!("{}.png", p.id))) {
            info.avatars.insert(p.id, bitmap);
        }
    }
    let mut games = BTreeMap::<u32, Game>::new();
    for folder in folders(&root, info) {
        let apps = folder.join("steamapps");
        let Ok(entries) = fs::read_dir(&apps) else {
            info.problems += 1;
            continue;
        };
        info.folders.push(folder);
        for entry in entries {
            let Ok(entry) = entry else {
                info.problems += 1;
                continue;
            };
            let file = entry.file_name().to_string_lossy().to_ascii_lowercase();
            let Some(id) = file
                .strip_prefix("appmanifest_")
                .and_then(|n| n.strip_suffix(".acf"))
                .and_then(|s| s.parse::<u32>().ok())
            else {
                continue;
            };
            // Steamworks Common Redistributables, not a user-facing title.
            if id == 0 || id == 228980 {
                continue;
            }
            let data = read_manifest(&entry.path(), id);
            if let Some((_, flags)) = &data
                && flags & 4 == 0
                && crate::transfers::pending(*flags)
            {
                continue;
            }
            let Some(mut item) = data.and_then(|m| installed_game(m, &apps, id)) else {
                info.problems += 1;
                continue;
            };
            if let Some(previous) = games.get_mut(&id) {
                previous.installed_bytes = previous
                    .installed_bytes
                    .zip(item.installed_bytes)
                    .and_then(|(a, b)| a.checked_add(b));
                previous.size = disk_size(previous.installed_bytes.unwrap_or_default());
                previous.paths.append(&mut item.paths);
                previous.played = previous.played.max(item.played);
            } else {
                item.art = artwork(&root, id, true);
                games.insert(id, item);
            }
        }
    }
    result.games = games.into_values().collect();
    result.games.sort_by_key(|g| std::cmp::Reverse(g.played));
    result
}

#[derive(Clone, Default)]
pub struct Comparison {
    pub total: usize,
    pub missing: usize,
    pub extra: usize,
}
#[derive(Default)]
struct Lists {
    hidden: BTreeSet<u32>,
    check: Option<BTreeSet<u32>>,
}
// Userdata uses the lower 32 bits of SteamID64. Collection membership
// is a comparison source only and can never grant a license.
fn collections(root: &Path, profile: u64) -> Result<Lists, ()> {
    #[derive(serde::Deserialize)]
    struct Collection {
        id: String,
        #[serde(default)]
        name: String,
        added: BTreeSet<u32>,
        #[serde(default)]
        removed: Vec<u32>,
    }
    let file = root.join(format!(
        "userdata/{}/config/cloudstorage/cloud-storage-namespace-1.json",
        profile as u32
    ));
    let mut result = Lists::default();
    if matches!(file.try_exists(), Ok(false)) {
        return Ok(result);
    }
    let bytes = crate::licenses::limited(&file, 16 << 20).ok_or(())?;
    let records: Vec<(String, serde_json::Value)> =
        serde_json::from_slice(&bytes).map_err(|_| ())?;
    let mut ambiguous = false;
    for (key, record) in records {
        let hidden = key == "user-collections.hidden";
        if !hidden && !key.starts_with("user-collections.uc-") {
            continue;
        }
        let Some(value) = record
            .get("value")
            .and_then(|v| v.as_str())
            .filter(|v| !v.is_empty())
        else {
            continue;
        };
        let Ok(mut list) = serde_json::from_str::<Collection>(value) else {
            if hidden {
                return Err(());
            }
            continue;
        };
        for app in list.removed {
            list.added.remove(&app);
        }
        if hidden {
            if list.id != "hidden" {
                return Err(());
            }
            result.hidden = list.added;
        } else if list.name.trim().eq_ignore_ascii_case("GJCheck")
            && result.check.replace(list.added).is_some()
        {
            ambiguous = true;
        }
    }
    if ambiguous {
        result.check = None;
    }
    Ok(result)
}
fn compare(ids: &BTreeSet<u32>, report: &crate::licenses::Report) -> Comparison {
    let visible = report
        .games
        .iter()
        .filter_map(|(&id, a)| (!a.hidden).then_some(id))
        .chain(report.local_only.iter().copied())
        .collect::<BTreeSet<_>>();
    Comparison {
        total: ids.len(),
        extra: visible.difference(ids).count(),
        missing: ids.difference(&visible).count(),
    }
}

fn add_licenses(
    root: &Path,
    snapshot: &mut Snapshot,
    mut load: impl FnMut(u64) -> Option<crate::licenses::Report>,
) {
    let info = &mut snapshot.info;
    let catalog = crate::catalog::load(root);
    let installed = snapshot.games.iter().map(|g| g.id).collect::<BTreeSet<_>>();
    for profile in &info.profiles {
        if let Some(mut report) = load(profile.id) {
            match collections(root, profile.id) {
                Ok(lists) => {
                    for (&id, access) in &mut report.games {
                        access.hidden = lists.hidden.contains(&id);
                    }
                    // Steam may include other accounts’ installed games in its UI.
                    // Keep them only for the GJCheck comparison, never as access.
                    report.local_only = installed
                        .iter()
                        .copied()
                        .filter(|id| {
                            !lists.hidden.contains(id)
                                && !report.games.contains_key(id)
                                && catalog.get(id).is_some_and(|entry| entry.kind == 1)
                        })
                        .collect();

                    report.games.retain(|id, _| {
                        let show = installed.contains(id)
                            || !catalog.get(id).is_some_and(|entry| entry.installed_only);
                        if !show {
                            report.waiting_ids.insert(*id);
                        }
                        show
                    });
                    report.waiting = report.waiting_ids.len();
                    if let Some(ids) = lists.check {
                        info.checks.insert(profile.id, compare(&ids, &report));
                    }
                }
                Err(()) => {
                    info.problems += 1;
                    info.archives.insert(profile.id, report);
                    continue;
                }
            }
            info.reports.insert(profile.id, report);
        }
    }
    if info.reports.is_empty() {
        return;
    }

    let mut games: BTreeMap<_, _> = snapshot.games.drain(..).map(|g| (g.id, g)).collect();
    for (index, p) in info.profiles.iter().enumerate() {
        let Some(report) = info.reports.get(&p.id) else {
            continue;
        };
        for (&id, &access) in &report.games {
            if id == 0 || matches!(id, 480 | 228980) || (!access.own && access.family == 0) {
                continue;
            }
            let meta = catalog.get(&id);
            let kind = meta.map_or(0, |m| m.kind);
            if kind == 0 {
                info.problems += 1;
                info.catalog_warnings += 1;
            }
            let g = games.entry(id).or_insert_with(|| Game {
                external: false,
                id,
                name: meta
                    .filter(|m| !m.name.is_empty())
                    .map_or_else(|| format!("Steam App {id}"), |m| m.name.clone()),
                profiles: &[],
                access: vec![],
                kind,
                installed: false,
                hours: 0,
                last: "",
                size: String::new(),
                installed_bytes: None,
                default: None,
                art: artwork(root, id, false),
                paths: vec![],
                played: 0,
            });
            g.kind = kind;
            g.access.push((index, access));
        }
    }
    snapshot.games = games.into_values().collect();
    snapshot.games.sort_by_cached_key(|g| {
        (
            !g.installed,
            std::cmp::Reverse(g.played),
            g.name.to_lowercase(),
        )
    });
}
#[cfg(test)]
#[path = "steam_tests.rs"]
mod tests;
// Resolve the selector at switch time only. Never put the login in the model,
// a command line, settings, diagnostics or IPC. Steam manages the saved session.
pub(crate) fn saved_selector(root: &Path, id: u64) -> Option<String> {
    let users = read_obj(&root.join("config/loginusers.vdf"), "users")?;
    let entry = users.get(id.to_string().as_str())?;
    if entry.len() != 1 {
        return None;
    }
    let user = entry.first()?.get_obj()?;
    if field(user, "RememberPassword") != Some("1") || field(user, "AllowAutoLogin") == Some("0") {
        return None;
    }
    let name = field(user, "AccountName")?;
    if name.trim().is_empty() || name.len() > 128 || name.chars().any(char::is_control) {
        return None;
    }
    Some(name.to_owned())
}

pub(crate) fn has_access(root: &Path, id: u64, app: u32) -> bool {
    crate::licenses::load(id).is_some_and(|r| r.games.contains_key(&app))
        && collections(root, id).is_ok_and(|lists| !lists.hidden.contains(&app))
}

pub(crate) fn is_installed(root: &Path, app: u32) -> bool {
    folders(root, &mut Info::default()).into_iter().any(|dir| {
        let apps = dir.join("steamapps");
        read_manifest(&apps.join(format!("appmanifest_{app}.acf")), app)
            .and_then(|m| installed_game(m, &apps, app))
            .is_some()
    })
}

#[cfg(test)]
#[test]
fn switch_selector_requires_a_saved_login_for_this_exact_id() {
    let tmp = std::env::temp_dir().join(format!("gj-selector-{}", std::process::id()));
    std::fs::create_dir_all(tmp.join("config")).unwrap();
    let fixture = tmp.join("config/loginusers.vdf");
    for (remember, allow, allowed) in [("1", "1", true), ("0", "1", false), ("1", "0", false)] {
        std::fs::write(&fixture,format!(r#""users" {{ "123" {{ "AccountName" "fixture" "RememberPassword" "{remember}" "AllowAutoLogin" "{allow}" }} }}"#)).unwrap();
        assert_eq!(saved_selector(&tmp, 123).is_some(), allowed);
        assert!(saved_selector(&tmp, 124).is_none());
    }
    std::fs::remove_file(fixture).unwrap();
    std::fs::remove_dir(tmp.join("config")).unwrap();
    std::fs::remove_dir(tmp).unwrap();
}
