//! Optional update checks. A build without a release repository stays offline.
#[path = "updater.rs"]
mod updater;
use serde::Deserialize;
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
pub(crate) use updater::{Ready, cleanup, download, installed};
use windows_sys::{
    Win32::{
        Networking::WinHttp::*,
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    },
    core::w,
};

fn release_channel(custom: Option<&str>) -> Option<&str> {
    custom.or_else(|| env!("CARGO_PKG_REPOSITORY").strip_prefix("https://github.com/"))
}
fn channel() -> Option<&'static str> {
    release_channel(option_env!("GAMEJETTY_REPOSITORY"))
}
const MAX_BODY: usize = 512 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Error {
    Unconfigured,
    NoRelease,
    Unavailable,
    Invalid,
}

// The host and endpoint never come from the API, a settings file or user input.
fn repository(value: Option<&str>) -> Result<&str, Error> {
    let path = value.ok_or(Error::Unconfigured)?;
    let (owner, project) = path.split_once('/').ok_or(Error::Unconfigured)?;
    if !(1..=39).contains(&owner.len())
        || owner.starts_with('-')
        || owner.ends_with('-')
        || !owner
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        || !(1..=100).contains(&project.len())
        || matches!(project, "." | "..")
        || project.ends_with(".git")
        || !project
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
    {
        return Err(Error::Unconfigured);
    }
    Ok(path)
}

pub(crate) fn configured() -> bool {
    repository(channel()).is_ok()
}

pub(crate) fn check() -> Result<Option<String>, Error> {
    check_with(channel(), env!("CARGO_PKG_VERSION"), fetch)
}

fn check_with(
    repo: Option<&str>,
    current: &str,
    request: impl FnOnce(&str) -> Result<Vec<u8>, Error>,
) -> Result<Option<String>, Error> {
    let path = repository(repo)?;
    let bytes = request(&format!("/repos/{path}/releases/latest"))?;
    if bytes.len() > MAX_BODY {
        return Err(Error::Invalid);
    }
    #[derive(Deserialize)]
    struct Release {
        tag_name: String,
        draft: bool,
        prerelease: bool,
    }

    let release: Release = serde_json::from_slice(&bytes).map_err(|_| Error::Invalid)?;
    if release.draft || release.prerelease {
        return Ok(None);
    }
    let tag = release.tag_name.strip_prefix('v').ok_or(Error::Invalid)?;
    Ok((version(tag)? > version(current)?).then(|| tag.to_owned()))
}

fn version(tag: &str) -> Result<[u32; 3], Error> {
    let mut parts = tag.split('.');
    let mut numbers = [0; 3];
    for number in &mut numbers {
        let part = parts.next().ok_or(Error::Invalid)?;
        if !part.bytes().all(|c| c.is_ascii_digit()) || part.len() > 1 && part.starts_with('0') {
            return Err(Error::Invalid);
        }
        *number = part.parse().map_err(|_| Error::Invalid)?;
    }
    if parts.next().is_some() {
        return Err(Error::Invalid);
    }
    Ok(numbers)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GitHubPage {
    Bug,
    Feature,
    Project,
    Releases,
}

impl GitHubPage {
    // No diagnostics, paths, account identifiers or user text in browser URLs.
    fn url(self, repo: Option<&str>) -> Result<String, Error> {
        let repo = repository(repo)?;
        let path = match self {
            Self::Bug => "/issues/new?template=bug.md",
            Self::Feature => "/issues/new?template=feature.md",
            Self::Project => "",
            Self::Releases => "/releases",
        };
        Ok(format!("https://github.com/{repo}{path}"))
    }

    pub(crate) fn open(self) -> Result<(), Error> {
        open_page(&self.url(channel())?)
    }
}
pub(crate) fn store(app: u32) -> Result<(), Error> {
    open_page(&format!("https://store.steampowered.com/app/{app}/"))
}
fn open_page(page: &str) -> Result<(), Error> {
    let url = wide(page);
    // SAFETY: the UTF-16 URL is NUL terminated for the duration of this call.
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            w!("open"),
            url.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize > 32 {
        Ok(())
    } else {
        Err(Error::Unavailable)
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

struct Handle(*mut c_void);

impl Handle {
    fn new(raw: *mut c_void) -> Result<Self, Error> {
        if raw.is_null() {
            Err(Error::Unavailable)
        } else {
            Ok(Self(raw))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: handles are uniquely owned and dropped child before parent.
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn http_status(code: u32) -> Result<(), Error> {
    match code {
        200 => Ok(()),
        404 => Err(Error::NoRelease),
        _ => Err(Error::Unavailable),
    }
}

fn fetch(endpoint: &str) -> Result<Vec<u8>, Error> {
    let deadline = Instant::now() + Duration::from_secs(20);
    match request("api.github.com", endpoint, MAX_BODY, deadline, None)? {
        Reply::Bytes(bytes) => Ok(bytes),
        Reply::Redirect(_) => Err(Error::Unavailable),
    }
}

enum Reply {
    Bytes(Vec<u8>),
    Redirect(String),
}

// Synchronous WinHTTP. Call only from the background worker. Automatic
// redirects stay disabled so the release host can be validated before use.
fn request(
    host: &str,
    endpoint: &str,
    limit: usize,
    deadline: Instant,
    stop: Option<&AtomicBool>,
) -> Result<Reply, Error> {
    let cancelled =
        || Instant::now() >= deadline || stop.is_some_and(|s| s.load(Ordering::Acquire));
    if cancelled() {
        return Err(Error::Unavailable);
    }
    let binary = stop.is_some();
    let path = wide(endpoint);
    let host = wide(host);
    let accept = if binary {
        w!("Accept: application/octet-stream\r\n")
    } else {
        w!("Accept: application/vnd.github+json\r\n")
    };
    // SAFETY: all handles stay alive across their synchronous calls, UTF-16
    // arguments are NUL terminated and buffer lengths match their allocations.
    unsafe {
        let session = Handle::new(WinHttpOpen(
            w!("GameJetty"),
            WINHTTP_ACCESS_TYPE_NO_PROXY,
            null(),
            null(),
            0,
        ))?;
        if WinHttpSetTimeouts(session.0, 4000, 5000, 5000, 5000) == 0 {
            return Err(Error::Unavailable);
        }
        let connection = Handle::new(WinHttpConnect(session.0, host.as_ptr(), 443, 0))?;
        let request = Handle::new(WinHttpOpenRequest(
            connection.0,
            w!("GET"),
            path.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        let disable =
            WINHTTP_DISABLE_AUTHENTICATION | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS;
        if WinHttpSetOption(
            request.0,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&raw const disable).cast(),
            size_of::<u32>() as u32,
        ) == 0
            || WinHttpSendRequest(request.0, accept, u32::MAX, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(request.0, null_mut()) == 0
        {
            return Err(Error::Unavailable);
        }

        let mut status = 0u32;
        let mut length = size_of::<u32>() as u32;
        if WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&raw mut status).cast(),
            &mut length,
            null_mut(),
        ) == 0
        {
            return Err(Error::Unavailable);
        }
        if binary && matches!(status, 301 | 302 | 303 | 307 | 308) {
            let mut location = [0u16; 8192];
            let mut bytes = size_of_val(&location) as u32;
            if WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_LOCATION,
                null(),
                location.as_mut_ptr().cast(),
                &mut bytes,
                null_mut(),
            ) == 0
                || bytes == 0
                || !bytes.is_multiple_of(2)
                || bytes as usize >= size_of_val(&location)
            {
                return Err(Error::Invalid);
            }
            return String::from_utf16(&location[..bytes as usize / 2])
                .map(Reply::Redirect)
                .map_err(|_| Error::Invalid);
        }
        http_status(status)?;

        let mut body = Vec::new();
        let mut buffer = [0u8; 32768];
        loop {
            let mut count = 0;
            if cancelled()
                || WinHttpReadData(
                    request.0,
                    buffer.as_mut_ptr().cast(),
                    buffer.len() as u32,
                    &mut count,
                ) == 0
            {
                return Err(Error::Unavailable);
            }
            if count == 0 {
                return Ok(Reply::Bytes(body));
            }
            if body.len() + count as usize > limit {
                return Err(Error::Invalid);
            }
            body.extend_from_slice(&buffer[..count as usize]);
        }
    }
}

#[cfg(test)]
pub(crate) fn check_fixture(json: &[u8]) -> Result<Option<String>, Error> {
    check_with(Some("example/GameJetty"), env!("CARGO_PKG_VERSION"), |_| {
        Ok(json.to_vec())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const SAMPLE: Option<&str> = Some("example/GameJetty");

    #[test]
    fn github_pages_use_fixed_paths_and_the_configured_repository() {
        for (page, target) in [
            (GitHubPage::Bug, "/issues/new?template=bug.md"),
            (GitHubPage::Feature, "/issues/new?template=feature.md"),
            (GitHubPage::Project, ""),
            (GitHubPage::Releases, "/releases"),
        ] {
            assert_eq!(
                page.url(SAMPLE),
                Ok(format!("https://github.com/example/GameJetty{target}"))
            );
            assert_eq!(page.url(None), Err(Error::Unconfigured));
            assert_eq!(page.url(Some("a/b?c")), Err(Error::Unconfigured));
            if let Some(template) = target.strip_prefix("/issues/new?template=") {
                assert!(
                    std::path::Path::new(".github/ISSUE_TEMPLATE")
                        .join(template)
                        .is_file()
                );
            }
        }
    }

    #[test]
    fn release_channel_uses_package_owner_and_respects_explicit_opt_out() {
        let default = release_channel(None);
        assert_eq!(repository(default), Ok("Waytemlolka/GameJetty"));
        assert_eq!(
            repository(release_channel(Some("other/fork"))),
            Ok("other/fork")
        );
        assert_eq!(
            repository(release_channel(Some(""))),
            Err(Error::Unconfigured)
        );
        assert_eq!(
            check_with(default, "1.0.0", |path| {
                assert_eq!(path, "/repos/Waytemlolka/GameJetty/releases/latest");
                http_status(404)?;
                panic!("must not read the error body")
            }),
            Err(Error::NoRelease)
        );
        assert_eq!(http_status(200), Ok(()));
        for code in [204, 301, 401, 403, 429, 500] {
            assert_eq!(http_status(code), Err(Error::Unavailable));
        }
    }

    #[test]
    fn missing_or_unsafe_target_does_not_send_a_request() {
        for repo in [
            None,
            Some(""),
            Some("/repo"),
            Some("a/.."),
            Some("name/"),
            Some("org/.git"),
            Some("https://example.com/launcher"),
            Some("a/b/c"),
            Some("a/b?c"),
            Some("a/#frag"),
            Some("org/evil%2fother"),
            Some("a/evil\0fake"),
            Some("a/b\r\nHeader: bad"),
        ] {
            assert_eq!(
                check_with(repo, "1.0.0", |_| panic!("unexpected request")),
                Err(Error::Unconfigured)
            );
        }
    }

    #[test]
    fn checks_one_stable_release_and_ignores_external_links() {
        let latest = br#"{"tag_name":"v0.10.0","draft":false,"prerelease":false,"html_url":"https://example.com/"}"#;
        let response = |path: &str| {
            assert_eq!(path, "/repos/example/GameJetty/releases/latest");
            Ok(latest.to_vec())
        };
        assert_eq!(
            check_with(SAMPLE, "0.9.9", response),
            Ok(Some("0.10.0".to_owned()))
        );
        assert_eq!(check_with(SAMPLE, "0.10.0", response), Ok(None));
        assert_eq!(check_with(SAMPLE, "1.0.0", response), Ok(None));
    }

    #[test]
    fn skip_drafts_and_previews() {
        for response in [
            br#"{"tag_name":"v5.0.0","draft":true,"prerelease":false}"#,
            br#"{"tag_name":"v5.0.0","draft":false,"prerelease":true}"#,
        ] {
            assert_eq!(check_fixture(response), Ok(None));
        }
    }

    #[test]
    fn errors_do_not_claim_up_to_date() {
        assert_eq!(
            check_with(SAMPLE, "0.9.6", |_| Err(Error::Unavailable)),
            Err(Error::Unavailable)
        );
        assert_eq!(check_fixture(&vec![0; MAX_BODY + 1]), Err(Error::Invalid));
        assert_eq!(check_fixture(b"not JSON"), Err(Error::Invalid));
        assert_eq!(
            check_fixture(br#"{"tag_name":"1.0.0"}"#),
            Err(Error::Invalid)
        );
        for tag in [
            "2.0.0",
            "v2.0",
            "v2.0.0.1",
            "v2.0.0-beta",
            "01.2.3",
            "v1.+1.0",
            "v1.4294967296.0",
            "v1.2.3/path",
            "vv2.3.4",
        ] {
            let json = serde_json::json!({"tag_name":tag,"draft":false,"prerelease":false});
            assert_eq!(
                check_fixture(json.to_string().as_bytes()),
                Err(Error::Invalid)
            );
        }
    }
}
