//! Verified per-user installer handoff, only in response to the update button.
use super::*;
use crate::storage;
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt},
    path::{Path, PathBuf},
    sync::Arc,
};
use windows_sys::Win32::{
    Foundation::CloseHandle,
    Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash},
    Storage::FileSystem::{DELETE, FILE_GENERIC_WRITE, FILE_SHARE_READ},
    System::Com::{
        COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
    },
    UI::Shell::{SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW},
};
use winreg::{
    RegKey,
    enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WOW64_64KEY},
};

const MAX_SETUP: usize = 64 * 1024 * 1024;
const CURRENT: &str = env!("CARGO_PKG_VERSION");
const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\GameJetty";
const OWNER: &str = "GameJetty.windows.x64.user.v1";

fn name(target: &str) -> String {
    format!("GameJetty-v{target}-Setup.exe")
}
fn route(repo: &str, target: &str) -> String {
    format!("/{repo}/releases/download/v{target}/{}", name(target))
}

// Portable copies must never update a different, installed copy on the PC.
// NSIS independently rechecks receipts, setup lock and version after exit.
fn registered() -> Option<PathBuf> {
    let base = storage::local_app_data().ok()?;
    let dir = base.join(r"Programs\GameJetty");
    let file = std::env::current_exe().ok()?;
    if !file
        .as_os_str()
        .eq_ignore_ascii_case(dir.join("GameJetty.exe").as_os_str())
    {
        return None;
    }
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(KEY, KEY_READ | KEY_WOW64_64KEY)
        .ok()?;
    let value = |keyname: &str| key.get_value::<String, _>(keyname).ok();
    let location = PathBuf::from(value("InstallLocation")?);
    if value("Owner")? != OWNER
        || value("DisplayVersion")? != CURRENT
        || !location.as_os_str().eq_ignore_ascii_case(dir.as_os_str())
        || value("File.GameJetty.exe")?.is_empty()
    {
        return None;
    }
    Some(base.join(r"GameJetty\Updates"))
}

pub(crate) fn installed() -> bool {
    registered().is_some()
}

struct Asset {
    size: usize,
    hash: [u8; 32],
}

fn asset(data: &[u8], target: &str, current: &str) -> Result<Asset, Error> {
    #[derive(Deserialize)]
    struct Release {
        tag_name: String,
        draft: bool,
        prerelease: bool,
        assets: Vec<Attachment>,
    }
    #[derive(Deserialize)]
    struct Attachment {
        name: String,
        state: String,
        size: usize,
        digest: Option<String>,
    }
    if data.len() > MAX_BODY || version(target)? <= version(current)? {
        return Err(Error::Invalid);
    }
    let release: Release = serde_json::from_slice(data).map_err(|_| Error::Invalid)?;
    if release.draft || release.prerelease || release.tag_name != format!("v{target}") {
        return Err(Error::Invalid);
    }
    let file = name(target);
    let mut matched = release.assets.into_iter().filter(|a| a.name == file);
    let item = matched.next().ok_or(Error::NoRelease)?;
    if matched.next().is_some() || item.state != "uploaded" || !(1..=MAX_SETUP).contains(&item.size)
    {
        return Err(Error::Invalid);
    }
    let digest = item
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        .ok_or(Error::Invalid)?;
    if digest.len() != 64 || !digest.is_ascii() {
        return Err(Error::Invalid);
    }
    let mut hash = [0; 32];
    for (i, pair) in hash.iter_mut().enumerate() {
        let hex = &digest[2 * i..2 * i + 2];
        if !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(Error::Invalid);
        }
        *pair = u8::from_str_radix(hex, 16).map_err(|_| Error::Invalid)?;
    }
    Ok(Asset {
        size: item.size,
        hash,
    })
}

impl Asset {
    fn verify(&self, data: &[u8]) -> Result<(), Error> {
        if data.len() != self.size {
            return Err(Error::Invalid);
        }
        let mut digest = [0u8; 32];
        // SAFETY: Windows 10's SHA-256 pseudo-handle needs no provider lifetime.
        // The input length is bounded by MAX_SETUP and digest is 32 writable bytes.
        let status = unsafe {
            BCryptHash(
                BCRYPT_SHA256_ALG_HANDLE,
                null(),
                0,
                data.as_ptr(),
                data.len() as u32,
                digest.as_mut_ptr(),
                32,
            )
        };
        if status < 0 || digest != self.hash {
            return Err(Error::Invalid);
        }
        Ok(())
    }
}

fn payload(
    repo: &str,
    target: &str,
    size: usize,
    mut get: impl FnMut(&str, &str) -> Result<Reply, Error>,
) -> Result<Vec<u8>, Error> {
    let mut reply = get("github.com", &route(repo, target))?;
    if let Reply::Redirect(ref link) = reply {
        let (host, path) = link
            .strip_prefix("https://")
            .and_then(|s| s.split_once('/'))
            .ok_or(Error::Invalid)?;
        if !matches!(
            host,
            "release-assets.githubusercontent.com" | "objects.githubusercontent.com"
        ) || path.is_empty()
            || !path
                .bytes()
                .all(|b| b.is_ascii_graphic() && !matches!(b, b'\\' | b'#'))
        {
            return Err(Error::Invalid);
        }
        reply = get(host, &format!("/{path}"))?;
    }
    match reply {
        Reply::Bytes(bytes) if bytes.len() == size => Ok(bytes),
        _ => Err(Error::Invalid),
    }
}

// Use only the GitHub-generated digest of this exact release. No URLs or
// executable names supplied by a release body or attachment URL are used.
pub(crate) fn download(target: &str, stop: &AtomicBool) -> Result<Ready, Error> {
    if stop.load(Ordering::Acquire) {
        return Err(Error::Unavailable);
    }
    let repo = repository(channel())?;
    let dir = registered().ok_or(Error::Unconfigured)?;
    let spec = asset(
        &fetch(&format!("/repos/{repo}/releases/latest"))?,
        target,
        CURRENT,
    )?;
    let deadline = Instant::now() + Duration::from_secs(120);
    let bytes = payload(repo, target, spec.size, |host, path| {
        request(host, path, spec.size, deadline, Some(stop))
    })?;
    if stop.load(Ordering::Acquire) {
        return Err(Error::Unavailable);
    }
    stage(&dir, target, repo, &spec, &bytes)
}

fn zone(path: &Path) -> PathBuf {
    let mut text = path.as_os_str().to_owned();
    text.push(":Zone.Identifier");
    text.into()
}
fn mark(repo: &str, target: &str) -> String {
    format!(
        "[ZoneTransfer]\r\nZoneId=3\r\nHostUrl=https://github.com{}\r\n",
        route(repo, target)
    )
}

fn remove_marked(path: &Path, marker: &str) {
    if let Ok(file) = storage::document(path, true)
        && let Ok(mut stream) = File::open(zone(path))
    {
        let mut saved = String::new();
        if (&mut stream).take(1024).read_to_string(&mut saved).is_ok() && saved == marker {
            drop(stream);
            let _ = storage::mark_deleted(&file);
        }
    }
}

pub(crate) fn cleanup() {
    let (Some(dir), Ok(repo)) = (registered(), repository(channel())) else {
        return;
    };
    let path = dir.join(name(CURRENT));
    if let Ok(_lock) = storage::pin_tree(&dir, false)
        && path.is_file()
    {
        // The parent installer may still be releasing its image on restart.
        let _ = std::thread::Builder::new()
            .name("remove-update".into())
            .spawn(move || {
                std::thread::sleep(Duration::from_secs(3));
                if let Ok(_guard) = storage::pin_tree(&dir, false) {
                    remove_marked(&path, &mark(repo, CURRENT));
                }
            });
    }
}
#[derive(Debug)]
struct Staged {
    _pins: Vec<File>,
    lock: Option<File>,
    path: PathBuf,
    marker: String,
    started: AtomicBool,
}

impl Drop for Staged {
    fn drop(&mut self) {
        drop(self.lock.take());
        if !*self.started.get_mut() {
            remove_marked(&self.path, &self.marker);
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Ready(Arc<Staged>);

fn stage(dir: &Path, target: &str, repo: &str, spec: &Asset, bytes: &[u8]) -> Result<Ready, Error> {
    spec.verify(bytes)?;
    let unavailable = |_: std::io::Error| Error::Unavailable;
    let pins = storage::pin_tree(dir, true).map_err(unavailable)?;
    let path = dir.join(name(target));
    let marker = mark(repo, target);
    // Only retire a previous update with this exact zone and origin.
    remove_marked(&path, &marker);
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .access_mode(FILE_GENERIC_WRITE | DELETE)
        .share_mode(0)
        .open(&path)
        .map_err(unavailable)?;
    // Preserve the Internet zone. If the volume cannot store a zone marker,
    // offer the browser route instead of launching an unmarked executable.
    let mut write = || -> std::io::Result<()> {
        let mut ads = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(zone(&path))?;
        ads.write_all(marker.as_bytes())?;
        ads.sync_all()?;
        file.write_all(bytes)?;
        file.sync_all()
    };
    if write().is_err() {
        let _ = storage::mark_deleted(&file);
        return Err(Error::Unavailable);
    }
    drop(file);
    let mut guard = Staged {
        _pins: pins,
        lock: None,
        path,
        marker,
        started: false.into(),
    };
    // Reopen with read sharing only and verify again before handing over.
    let locked = storage::document(&guard.path, false).map_err(unavailable)?;
    let mut saved = Vec::new();
    (&locked)
        .take(spec.size as u64 + 1)
        .read_to_end(&mut saved)
        .map_err(unavailable)?;
    spec.verify(&saved)?;
    guard.lock = Some(locked);
    Ok(Ready(Arc::new(guard)))
}
impl Ready {
    pub(crate) fn install(&self) -> Result<(), Error> {
        let staged = &self.0;
        let dir = registered().ok_or(Error::Unconfigured)?;
        if staged.path.parent() != Some(&dir)
            || staged.lock.is_none()
            || staged.started.load(Ordering::Acquire)
        {
            return Err(Error::Invalid);
        }
        let mut ads = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(zone(&staged.path))
            .map_err(|_| Error::Invalid)?;
        let mut marker = String::new();
        (&mut ads)
            .take(1024)
            .read_to_string(&mut marker)
            .map_err(|_| Error::Invalid)?;
        if marker != staged.marker || staged.started.swap(true, Ordering::AcqRel) {
            return Err(Error::Invalid);
        }
        let as_wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
        let exe = as_wide(&staged.path);
        let work = as_wide(&dir);
        let parameters = wide(&format!(
            "/GJUPDATE={CURRENT} /GJPID={}",
            std::process::id()
        ));
        // SAFETY: all strings live until this synchronous request returns.
        // Windows handles its normal prompts. No security UI is suppressed.
        let launched = unsafe {
            let com = CoInitializeEx(
                null(),
                (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
            );
            let mut action: SHELLEXECUTEINFOW = std::mem::zeroed();
            action.cbSize = size_of_val(&action) as u32;
            action.fMask = SEE_MASK_NOASYNC | SEE_MASK_NOCLOSEPROCESS;
            action.lpVerb = w!("open");
            action.lpFile = exe.as_ptr();
            action.lpParameters = parameters.as_ptr();
            action.lpDirectory = work.as_ptr();
            action.nShow = SW_SHOWNORMAL;
            let ok = ShellExecuteExW(&mut action) != 0 && !action.hProcess.is_null();
            if !action.hProcess.is_null() {
                CloseHandle(action.hProcess);
            }
            if com >= 0 {
                CoUninitialize();
            }
            ok
        };
        if !launched {
            staged.started.store(false, Ordering::Release);
            return Err(Error::Unavailable);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const VERSION: &str = "1.0.4";
    // CI can exercise the real metadata, redirect and bounded digest path.
    // This ignores installed status but never stages or opens the payload.
    #[test]
    #[ignore = "explicit GitHub Actions network test, never executes downloaded files"]
    fn github_setup_readonly() {
        assert_eq!(std::env::var("GITHUB_ACTIONS").as_deref(), Ok("true"));
        let repo = repository(channel()).unwrap();
        assert_eq!(repo, "Waytemlolka/GameJetty");
        let target = "1.0.2";
        let metadata = fetch(&format!("/repos/{repo}/releases/tags/v{target}")).unwrap();
        let spec = asset(&metadata, target, "1.0.1").unwrap();
        assert_eq!(spec.size, 13_146_381);
        let stop = AtomicBool::new(false);
        let deadline = Instant::now() + Duration::from_secs(120);
        let bytes = payload(repo, target, spec.size, |host, path| {
            request(host, path, spec.size, deadline, Some(&stop))
        })
        .unwrap();
        spec.verify(&bytes).unwrap();
        assert_eq!(
            spec.hash
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>(),
            "e11bae9d1acad77a640957b90d0a5db3f2c63a6e5fb1636a00b6045fde95bc57"
        );
        println!("PASS | In-memory release asset verified against API and pinned SHA-256");
    }

    #[test]
    fn cancelled_requests_stop_before_network_or_files() {
        let stop = AtomicBool::new(true);
        assert!(matches!(download(VERSION, &stop), Err(Error::Unavailable)));
        assert!(matches!(
            request(
                "",
                "",
                1,
                Instant::now() + Duration::from_secs(30),
                Some(&stop)
            ),
            Err(Error::Unavailable)
        ));
    }
    const REPO: &str = "example/GameJetty";
    const DIGEST: &str = "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    fn json_release() -> serde_json::Value {
        json!({"tag_name":"v1.0.4","draft":false,"prerelease":false,
          "assets":[{"name":"GameJetty-v1.0.4-Setup.exe","size":3,"state":"uploaded","digest":DIGEST}]})
    }
    fn parse(value: serde_json::Value) -> Result<Asset, Error> {
        asset(&value.to_string().into_bytes(), VERSION, "1.0.3")
    }
    #[test]
    fn release_is_bound_to_newer_version_exact_asset_and_digest() {
        let good = json_release();
        let data = good.to_string();
        let setup = parse(good.clone()).unwrap();
        assert_eq!(setup.size, 3);
        assert!(setup.verify(b"abc").is_ok());
        assert_eq!(setup.verify(b"abd"), Err(Error::Invalid));
        assert_eq!(setup.verify(b"ab"), Err(Error::Invalid));
        for (next, current) in [
            (VERSION, VERSION),
            (VERSION, "1.0.5"),
            ("1.0.4/evil", "1.0.3"),
            ("1.0.5", "1.0.3"),
        ] {
            assert!(asset(data.as_bytes(), next, current).is_err());
        }
        let mut bad = good.clone();
        bad["draft"] = json!(true);
        assert!(parse(bad).is_err());
        let mut bad = good.clone();
        bad["prerelease"] = json!(true);
        assert!(parse(bad).is_err());
        let mut bad = good.clone();
        bad["assets"]
            .as_array_mut()
            .unwrap()
            .push(good["assets"][0].clone());
        assert!(parse(bad).is_err());
        for (key, value) in [
            ("size", json!(0)),
            ("size", json!(MAX_SETUP + 1)),
            ("name", json!("GameJetty-v1.0.4-Setup-Check.exe")),
            ("state", json!("new")),
            ("digest", json!(null)),
            ("digest", json!("sha256:00")),
            ("digest", json!(DIGEST.replace("sha256:", "md5:"))),
        ] {
            let mut bad = good.clone();
            bad["assets"][0][key] = value;
            assert!(parse(bad).is_err());
        }
    }

    #[test]
    fn download_allows_only_a_single_redirect_to_githubs_release_cdn() {
        let url = "https://release-assets.githubusercontent.com/github-production-release-asset/42/x?sig=t%2Fx";
        let mut calls = 0;
        let result = payload(REPO, VERSION, 3, |host, path| {
            calls += 1;
            if calls == 1 {
                assert_eq!(host, "github.com");
                assert_eq!(
                    path,
                    "/example/GameJetty/releases/download/v1.0.4/GameJetty-v1.0.4-Setup.exe"
                );
                Ok(Reply::Redirect(url.into()))
            } else {
                assert_eq!(host, "release-assets.githubusercontent.com");
                assert_eq!(path, "/github-production-release-asset/42/x?sig=t%2Fx");
                Ok(Reply::Bytes(b"abc".to_vec()))
            }
        })
        .unwrap();
        assert_eq!(calls, 2);
        assert_eq!(result, b"abc");
        for bad in [
            "http://release-assets.githubusercontent.com/f",
            "https://release-assets.githubusercontent.com.evil/f",
            "https://github.com/downloads",
            "https://release-assets.githubusercontent.com@other.com/f",
            "https://release-assets.githubusercontent.com/f\r\nX-Header: yes",
            "https://release-assets.githubusercontent.com\\malicious/abc",
            "https://release-assets.githubusercontent.com/f#fragment",
        ] {
            let mut calls = 0;
            assert!(
                payload(REPO, VERSION, 3, |_, _| {
                    calls += 1;
                    Ok(Reply::Redirect(bad.into()))
                })
                .is_err()
            );
            assert_eq!(calls, 1);
        }
        assert!(payload(REPO, VERSION, 3, |_, _| Ok(Reply::Redirect(url.into()))).is_err());
        assert!(payload(REPO, VERSION, 3, |_, _| Ok(Reply::Bytes(vec![1]))).is_err());
    }

    #[test]
    fn stage_rechecks_hash_preserves_foreign_file_and_locks_until_drop() {
        let dir = std::env::temp_dir().join(format!(
            "GJup-{}-{}",
            std::process::id(),
            std::thread::current().name().unwrap().len()
        ));
        std::fs::create_dir(&dir).unwrap();
        let spec = parse(json_release()).unwrap();
        let path = dir.join(name(VERSION));
        let build = |data: &[u8]| stage(&dir, VERSION, REPO, &spec, data);
        std::fs::write(&path, b"foreign").unwrap();
        assert!(build(b"abc").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"foreign");
        std::fs::remove_file(&path).unwrap();
        assert!(build(b"abd").is_err());
        assert!(!path.exists());
        let file = build(b"abc").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"abc");
        assert!(
            std::fs::read_to_string(zone(&path))
                .unwrap()
                .contains("ZoneId=3")
        );
        assert!(std::fs::write(&path, b"abc").is_err());
        assert!(std::fs::remove_file(&path).is_err());
        drop(file);
        assert!(!path.exists());
        std::fs::remove_dir(&dir).unwrap();
    }
}
