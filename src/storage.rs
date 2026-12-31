//! Open regular GameJetty documents on local volumes only. Pin every directory
//! before descending, including when creating a missing folder for the first run.
use crate::{friend_code, licenses::Report, organization::Organization, settings::Settings};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::windows::{
        ffi::OsStringExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
};
use windows_sys::Win32::{
    Storage::FileSystem::*,
    System::Com::CoTaskMemFree,
    UI::Shell::{FOLDERID_LocalAppData, SHGetKnownFolderPath},
};

const MAX_BYTES: u64 = 16 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scope {
    Profile(u64),
    All,
}

pub(crate) fn report_name(id: u64) -> String {
    format!("steam-{id}.json")
}

fn report_id(name: &str) -> Option<u64> {
    let id = name
        .strip_prefix("steam-")?
        .strip_suffix(".json")?
        .parse()
        .ok()?;
    (friend_code(id).is_some() && name == report_name(id)).then_some(id)
}
fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

pub(crate) fn local_volume(path: &Path) -> bool {
    let Some(std::path::Component::Prefix(prefix)) = path.components().next() else {
        return false;
    };
    let std::path::Prefix::Disk(drive) = prefix.kind() else {
        return false;
    };
    if !path.is_absolute()
        || path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return false;
    }
    let volume = [drive as u16, 58, 92, 0];
    // Removable, fixed and RAM disks. Don't probe mapped network volumes.
    matches!(unsafe { GetDriveTypeW(volume.as_ptr()) }, 2 | 3 | 6)
}

fn pin_directory(dir: &Path) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(dir)?;
    let meta = file.metadata()?;
    if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(invalid());
    }
    Ok(file)
}

fn pin(dir: &Path) -> io::Result<Vec<File>> {
    pin_tree(dir, false)
}

// A regular last component alone does not exclude a junction higher up. Keep
// each handle alive without FILE_SHARE_DELETE until the document I/O is done.
pub(crate) fn pin_tree(dir: &Path, create: bool) -> io::Result<Vec<File>> {
    if !local_volume(dir) {
        return Err(invalid());
    }
    let parents = dir.ancestors().collect::<Vec<_>>();
    let mut locks = Vec::with_capacity(parents.len());
    for parent in parents.into_iter().rev() {
        let handle = match pin_directory(parent) {
            Err(e) if create && !locks.is_empty() && e.kind() == io::ErrorKind::NotFound => {
                if let Err(e) = fs::create_dir(parent)
                    && e.kind() != io::ErrorKind::AlreadyExists
                {
                    return Err(e);
                }
                pin_directory(parent)?
            }
            result => result?,
        };
        locks.push(handle);
    }
    Ok(locks)
}

pub(crate) fn document(path: &Path, erase: bool) -> io::Result<File> {
    let access = if erase {
        FILE_GENERIC_READ | DELETE
    } else {
        FILE_GENERIC_READ
    };
    let file = OpenOptions::new()
        .access_mode(access)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let mut info = std::mem::MaybeUninit::<BY_HANDLE_FILE_INFORMATION>::uninit();
    // SAFETY: this live file owns the handle and info is writable.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), info.as_mut_ptr()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: GetFileInformationByHandle filled the structure on success.
    let info = unsafe { info.assume_init() };
    if info.nNumberOfLinks != 1
        || info.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT) != 0
        || !file.metadata()?.is_file()
    {
        return Err(invalid());
    }
    Ok(file)
}

fn bytes(file: &File) -> io::Result<Vec<u8>> {
    if file.metadata()?.len() > MAX_BYTES {
        return Err(invalid());
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(invalid());
    }
    Ok(bytes)
}
pub(crate) fn read(path: &Path) -> io::Result<Vec<u8>> {
    let _dir = pin(path.parent().ok_or_else(invalid)?)?;
    bytes(&document(path, false)?)
}

pub(crate) fn mark_deleted(file: &File) -> io::Result<()> {
    let flag = FILE_DISPOSITION_INFO { DeleteFile: 1 };
    // SAFETY: request deletion on the exact file we opened and checked, never
    // by resolving its name again. No recursive or wildcard removal.
    if unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileDispositionInfo,
            (&raw const flag).cast(),
            size_of_val(&flag) as u32,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub(crate) fn save(path: &Path, data: &impl serde::Serialize) -> io::Result<()> {
    save_bytes(path, &serde_json::to_vec_pretty(data)?, None)
}

type Validator = fn(&[u8]) -> io::Result<()>;
fn save_bytes(path: &Path, bytes: &[u8], check: Option<Validator>) -> io::Result<()> {
    let dir = path.parent().ok_or_else(invalid)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(invalid());
    }
    let _dir = pin_tree(dir, true)?;
    match document(path, false) {
        Ok(existing) => {
            if let Some(check) = check {
                check(&self::bytes(&existing)?)?;
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => (),
        Err(e) => return Err(e),
    }
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .access_mode(FILE_GENERIC_WRITE | DELETE)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
        .open(&tmp)?;
    let result = file
        .write_all(bytes)
        .and_then(|_| file.sync_all())
        .and_then(|_| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = mark_deleted(&file);
    }
    result
}

pub(crate) fn backup_path(path: &Path) -> bool {
    local_volume(path)
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("gjbackup"))
        && path.components().all(|c| match c {
            std::path::Component::Normal(v) => v
                .to_str()
                .is_some_and(|n| !n.contains(':') && !n.ends_with(['.', ' '])),
            _ => true,
        })
}
pub(crate) fn save_backup(path: &Path, bytes: &[u8], check: Validator) -> io::Result<()> {
    if !backup_path(path) {
        return Err(invalid());
    }
    let _parent = pin(path.parent().ok_or_else(invalid)?)?;
    save_bytes(path, bytes, Some(check))
}

pub(crate) fn artwork_files(dir: &Path) -> io::Result<Vec<(u32, crate::decoration::Slot)>> {
    let _dir = pin(dir)?;
    let mut ids = Vec::new();
    for file in fs::read_dir(dir)? {
        let file = file?;
        if let Some(pair) = file
            .file_name()
            .to_str()
            .and_then(crate::decoration::Slot::parse)
            && file.file_type()?.is_file()
        {
            ids.push(pair);
        }
    }
    Ok(ids)
}

pub(crate) fn edit_art(path: &Path, data: Option<&[u8]>) -> io::Result<()> {
    use crate::decoration::{Slot, validate};
    if path
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(Slot::parse)
        .is_none()
    {
        return Err(invalid());
    }
    if let Some(bytes) = data {
        validate(bytes)?;
        save_bytes(path, bytes, Some(validate))
    } else {
        let _dir = pin(path.parent().ok_or_else(invalid)?)?;
        let file = document(path, true)?;
        validate(&bytes(&file)?)?;
        mark_deleted(&file)
    }
}

pub(crate) fn report_ids(dir: &Path) -> io::Result<Vec<u64>> {
    let _dir = match pin(dir) {
        Ok(d) => d,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e),
    };
    let mut ids = Vec::new();
    for entry in fs::read_dir(dir)? {
        if let Some(id) = entry?.file_name().to_str().and_then(report_id) {
            ids.push(id);
        }
    }
    Ok(ids)
}

pub(crate) fn local_app_data() -> io::Result<PathBuf> {
    let mut raw = std::ptr::null_mut();
    // SAFETY: the shell returns a NUL-terminated string owned by the caller.
    let hr =
        unsafe { SHGetKnownFolderPath(&FOLDERID_LocalAppData, 0, std::ptr::null_mut(), &mut raw) };
    if hr < 0 || raw.is_null() {
        return Err(invalid());
    }
    let path = unsafe {
        let mut len = 0;
        while *raw.add(len) != 0 {
            len += 1
        }
        let value = std::ffi::OsString::from_wide(std::slice::from_raw_parts(raw, len));
        CoTaskMemFree(raw.cast());
        PathBuf::from(value)
    };
    Ok(path)
}

pub(crate) fn erase(settings: &Path, scope: Scope) -> io::Result<()> {
    erase_under(&local_app_data()?, settings, scope)
}
fn erase_under(base: &Path, settings: &Path, scope: Scope) -> io::Result<()> {
    let dir = base.join("GameJetty");
    if settings != dir.join("settings.json") || !local_volume(base) {
        return Err(invalid());
    }
    let _dir = match pin(&dir) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    let mut files = Vec::new();
    let mut include = |path: PathBuf, validate: fn(&[u8]) -> io::Result<()>| -> io::Result<()> {
        match document(&path, true) {
            Ok(f) => {
                validate(&bytes(&f)?)?;
                files.push(f);
                Ok(())
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    };
    let ids = match scope {
        Scope::All => {
            include(settings.into(), |buf| {
                let _: Settings = serde_json::from_slice(buf)?;
                let json: serde_json::Value = serde_json::from_slice(buf)?;
                if json.get("appearance").is_none() && json.get("enabled").is_none() {
                    return Err(invalid());
                }
                Ok(())
            })?;
            include(dir.join("library.json"), |buf| {
                let _: Organization = serde_json::from_slice(buf)?;
                Ok(())
            })?;
            for (id, slot) in artwork_files(&dir)? {
                include(slot.path(&dir, id), crate::decoration::validate)?;
            }
            report_ids(&dir)?
        }
        Scope::Profile(id) if friend_code(id).is_some() => vec![id],
        _ => return Err(invalid()),
    };
    for id in ids {
        include(dir.join(report_name(id)), |buf| {
            let _: Report = serde_json::from_slice(buf)?;
            Ok(())
        })?;
    }
    if let Scope::Profile(id) = scope {
        let mut prefs = Settings::load(settings)?;
        if prefs.forget(id) {
            prefs.save(settings)?;
        }
    }
    for file in files {
        mark_deleted(&file)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        licenses::{Access, Report},
        organization::{Collection, Organization},
        settings::Settings,
    };
    const A: u64 = 76_561_198_000_000_001;
    const B: u64 = A + 1;
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let parent = std::env::temp_dir().join(format!(
                "gj-data-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            ));
            fs::create_dir(&parent).unwrap();
            fs::create_dir(parent.join("GameJetty")).unwrap();
            Self(parent)
        }
        fn path(&self, name: &str) -> PathBuf {
            self.0.join("GameJetty").join(name)
        }
        fn setup(&self) {
            let mut s = Settings::default();
            s.aliases.insert(A, "Первый".into());
            s.aliases.insert(B, "Другой".into());
            s.hidden.extend([A, B]);
            s.preferred.extend([(10, A), (20, B)]);
            s.history.extend([A, B].map(|user| crate::history::Launch {
                game: 20,
                user: Some(user),
                when: 1_700_000_000,
            }));
            s.save(&self.path("settings.json")).unwrap();
            let o = Organization {
                pinned: Default::default(),
                external: Default::default(),
                favorites: [10, 20].into(),
                collections: vec![Collection::new("Вместе", [10, 20])],
            };
            o.save(&self.path("library.json")).unwrap();
            for id in [A, B] {
                let mut r = Report::default();
                r.games.insert(
                    10,
                    Access {
                        own: true,
                        ..Default::default()
                    },
                );
                r.games.insert(
                    20,
                    Access {
                        family: 1,
                        ..Default::default()
                    },
                );
                save(&self.path(&report_name(id)), &r).unwrap();
            }
            for other in [
                "other.json",
                "steam-1.json",
                "steam-invalid.json",
                "Steam.exe",
                "settings.json.bak",
            ] {
                fs::write(self.path(other), b"keep").unwrap();
            }
        }
        fn erase(&self, which: Scope) -> io::Result<()> {
            erase_under(&self.0, &self.path("settings.json"), which)
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }
    #[test]
    fn forget_clears_a_profile_used_only_by_navigation() {
        use crate::{App, Panel, settings::Home};
        let f = Fixture::new();
        let file = f.path("settings.json");
        for (home, last_page) in [
            (Home::Account(A), Home::All),
            (Home::Last, Home::Account(A)),
        ] {
            let mut prefs = Settings::load(&file).unwrap();
            prefs.home = home;
            prefs.last_page = last_page;
            prefs.preferred.insert(42, B);
            prefs.save(&file).unwrap();
            let mut app = App::local_at(Some(file.clone()));
            app.one_choice = Some((570, A));
            app.panel = Panel::Erase(Scope::Profile(A));
            assert!(app.may_erase(Scope::Profile(A)));
            f.erase(Scope::Profile(A)).unwrap();
            app.clear_profile(A);
            assert_eq!(app.one_choice, None);
            assert_eq!(app.saved_users(), [B].into());
            let next = App::local_at(Some(file.clone()));
            assert_eq!(next.saved_users(), [B].into());
            assert_ne!(next.prefs.home, Home::Account(A));
            assert_ne!(next.prefs.last_page, Home::Account(A));
            assert_eq!(next.prefs.preferred[&42], B);
        }
    }

    #[test]
    fn protected_ancestor_blocks_reads_writes_and_directory_creation() {
        let f = Fixture::new();
        let data = f.path("settings.json");
        Settings::default().save(&data).unwrap();
        let new_doc = f.path("other/backup.json");
        let lock = OpenOptions::new()
            .read(true)
            .share_mode(0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(&f.0)
            .unwrap();
        assert!(read(&data).is_err());
        assert!(save(&data, &false).is_err());
        assert!(save(&new_doc, &false).is_err());
        drop(lock);
        assert!(Settings::load(&data).is_ok());
        assert!(!f.path("other").exists());
        save(&new_doc, &true).unwrap();
        assert_eq!(read(&new_doc).unwrap(), b"true");
    }
    #[test]
    fn protected_labels_cannot_change_text_direction_or_rows() {
        let f = Fixture::new();
        let data = f.path("settings.json");
        for bad in ["L\nR", "x\u{202e}exe", "abc\u{2067}def", "a\u{2028}b"] {
            let mut s = Settings::default();
            s.aliases.insert(A, bad.to_owned());
            s.save(&data).unwrap();
            assert!(Settings::load(&data).unwrap().aliases.is_empty());
            assert!(!Organization::default().can_name(bad, None));
        }
        assert!(Organization::default().can_name("Друзья 🧑‍🚀", None));
    }
    #[test]
    fn forgetting_one_profile_preserves_shared_games_and_other_accounts() {
        let f = Fixture::new();
        f.setup();
        let other = f.path(&report_name(B));
        let before = fs::read(&other).unwrap();
        f.erase(Scope::Profile(A)).unwrap();
        let s = Settings::load(&f.path("settings.json")).unwrap();
        assert_eq!(s.preferred, [(20, B)].into());
        assert_eq!(s.history.len(), 1);
        assert_eq!(s.history[0].user, Some(B));
        assert_eq!(s.hidden, [B].into());
        assert_eq!(s.aliases, [(B, "Другой".into())].into());
        assert!(!f.path(&report_name(A)).exists());
        assert_eq!(fs::read(other).unwrap(), before);
        let o = Organization::load(&f.path("library.json")).unwrap();
        assert_eq!(o.favorites, [10, 20].into());
        assert_eq!(o.collections[0].games, o.favorites);
    }
    #[test]
    fn full_cleanup_validates_custom_art_and_leaves_originals_behind() {
        let f = Fixture::new();
        f.setup();
        let other = f.path("cover-15.gjart");
        fs::write(&other, b"unrelated").unwrap();
        assert!(f.erase(Scope::All).is_err());
        assert_eq!(fs::read(&other).unwrap(), b"unrelated");
        assert!(f.path("settings.json").is_file());
        fs::remove_file(other).unwrap();
        let mut data = b"GJART1\r\n".to_vec();
        let small = image::RgbImage::new(600, 900);
        image::codecs::jpeg::JpegEncoder::new(&mut data)
            .encode_image(&small)
            .unwrap();
        let path = f.path("cover-20.gjart");
        edit_art(&path, Some(&data)).unwrap();
        let original = f.path("poster.jpg");
        fs::write(&original, &data[8..]).unwrap();
        f.erase(Scope::Profile(A)).unwrap();
        assert!(path.exists());
        f.erase(Scope::All).unwrap();
        assert!(!path.exists());
        assert!(original.is_file());
    }
    #[test]
    fn reset_validates_root_and_only_touches_project_files() {
        let f = Fixture::new();
        f.setup();
        assert!(erase_under(&f.0, &f.0.join("other/settings.json"), Scope::All).is_err());
        assert!(f.erase(Scope::Profile(0)).is_err());
        assert!(f.path("settings.json").is_file());
        f.erase(Scope::All).unwrap();
        for owned in [
            "settings.json",
            "library.json",
            &report_name(A),
            &report_name(B),
        ] {
            assert!(!f.path(owned).exists());
        }
        for other in [
            "other.json",
            "steam-1.json",
            "steam-invalid.json",
            "Steam.exe",
            "settings.json.bak",
        ] {
            assert_eq!(fs::read(f.path(other)).unwrap(), b"keep");
        }
        f.erase(Scope::All).unwrap();
    }
    #[test]
    fn reset_preflights_non_owned_files_and_hardlinks_before_any_removal() {
        let f = Fixture::new();
        f.setup();
        let external = f.0.join("sentinel");
        fs::write(&external, b"untouched").unwrap();
        let forged = f.path(&report_name(B + 1));
        fs::hard_link(&external, &forged).unwrap();
        assert!(read(&forged).is_err());
        assert!(save(&forged, &Report::default()).is_err());
        assert!(f.erase(Scope::All).is_err());
        assert!(f.path("settings.json").exists());
        assert!(f.path(&report_name(A)).exists());
        assert_eq!(fs::read(&external).unwrap(), b"untouched");
        fs::remove_file(forged).unwrap();
        fs::write(f.path(&report_name(A)), b"bad snapshot").unwrap();
        assert!(f.erase(Scope::All).is_err());
        assert!(f.path("library.json").exists());
    }
    #[test]
    fn data_limits_and_existing_temporary_file_are_respected() {
        let f = Fixture::new();
        let target = f.path("settings.json");
        fs::File::create(&target)
            .unwrap()
            .set_len(MAX_BYTES + 1)
            .unwrap();
        assert!(Settings::load(&target).is_err());
        fs::remove_file(&target).unwrap();
        let tmp = target.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&tmp, b"unrelated").unwrap();
        let _ = Settings::default().save(&target);
        assert_eq!(fs::read(&tmp).unwrap(), b"unrelated");
    }
}
