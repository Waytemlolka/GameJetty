//! Import from the *running* Steam client. Never read old console
//! sessions or keep the raw response, package data, owners or purchase details.
use crate::{catalog, steam};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

#[derive(Default, Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Access {
    pub own: bool,
    pub family: u32,
    // Visibility comes from Steam collections on every scan, independently of licenses.
    #[serde(skip)]
    pub hidden: bool,
}
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    pub games: BTreeMap<u32, Access>,
    pub unresolved: usize,
    #[serde(skip)]
    pub age_seconds: u64,
    #[serde(skip)]
    pub updated_at: u64,
    #[serde(skip)]
    pub local_only: BTreeSet<u32>,
    #[serde(skip)]
    pub waiting: usize,
    #[serde(skip)]
    pub waiting_ids: BTreeSet<u32>,
}
pub fn limited(path: &Path, max: u64) -> Option<Vec<u8>> {
    let mut buf = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(max + 1)
        .read_to_end(&mut buf)
        .ok()?;
    (buf.len() as u64 <= max).then_some(buf)
}
fn path(id: u64) -> Option<PathBuf> {
    Some(crate::settings::location()?.with_file_name(crate::storage::report_name(id)))
}
pub fn load(id: u64) -> Option<Report> {
    load_file(&path(id)?)
}
pub(crate) fn load_file(file: &Path) -> Option<Report> {
    let mut report: Report = serde_json::from_slice(&crate::storage::read(file).ok()?).ok()?;
    report
        .games
        .retain(|id, v| !matches!(*id, 0 | 480 | 228980) && (v.own || v.family > 0));
    let modified = file.metadata().ok()?.modified().ok()?;
    report.age_seconds = modified.elapsed().unwrap_or_default().as_secs();
    report.updated_at = modified
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    Some(report)
}
fn lost_access(old: &Report, report: &Report) -> bool {
    // A game may still be present through a different license.
    old.games.iter().any(|(id, previous)| {
        report.games.get(id).is_none_or(|current| {
            (previous.own && !current.own) || current.family < previous.family
        })
    })
}
fn save(file: &Path, report: &Report) -> Result<usize, ImportError> {
    if report.unresolved > 0 && file.try_exists().map_err(|_| ImportError::Save)? {
        let old = load_file(file).ok_or(ImportError::Incomplete)?;
        if lost_access(&old, report) {
            return Err(ImportError::Incomplete);
        }
    }
    crate::storage::save(file, report).map_err(|_| ImportError::Save)?;
    Ok(report.games.len())
}
fn lines(log: &str) -> Option<String> {
    let mut out = String::new();
    let mut started = false;
    for line in log.lines() {
        let line = line.split_once("] ").map_or(line, |v| v.1).trim();
        if line.starts_with("ExecCommandLine:") {
            if started {
                return None;
            }
            started = line.ends_with("+licenses_print\"");
            continue;
        }
        if started && !line.is_empty() {
            out.push_str(line);
            out.push(' ')
        }
    }
    started.then(|| out.split_whitespace().collect::<Vec<_>>().join(" "))
}
fn section<'a>(s: &'a str, label: &str) -> Option<(&'a str, usize)> {
    let part = s.split_once(label)?.1;
    let (items, total) = part.split_once('(')?;
    Some((items, total.split_once(" in total)")?.0.parse().ok()?))
}
fn parse(
    log: &str,
    packages: &[u8],
    catalog: &BTreeMap<u32, catalog::Entry>,
    played: &steam::PlayHistory,
) -> Option<Report> {
    let text = lines(log)?;
    let mut result = Report::default();
    let mut common = false;
    let mut seen = BTreeSet::new();
    for block in text.split("License packageID ").skip(1) {
        let package = block.split_once(':')?.0.parse::<u32>().ok()?;
        let state = block.split_once("- State : ")?.1.split_once(" (flags")?.0;
        let (items, total) = section(block, "- Apps : ")?;
        section(block, "- Depots : ")?;
        if state.starts_with("Inactive") {
            continue;
        }
        let family = match state {
            "Active" => false,
            "Active , Borrowed" | "Active, Borrowed" if block.contains("Family Group") => true,
            _ => {
                result.unresolved += 1;
                continue;
            }
        };
        let owner = if family {
            block
                .split_once("- Original Owner : ")?
                .1
                .split_whitespace()
                .next()?
        } else {
            ""
        };
        if !seen.insert((package, owner)) {
            continue;
        }
        let mut ids = items
            .split([',', ' '])
            .filter(|s| !s.is_empty() && *s != "...")
            .map(str::parse::<u32>)
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        if ids.len() != total {
            ids = catalog::expand(packages, package, &ids, total)?
        }
        if package == 0 {
            common = true;
            // A missing history file and a genuinely empty history have
            // different implications when replacing a saved profile.
            result.unresolved += usize::from(played.incomplete);
        }
        for id in ids {
            // The common subscription includes free games never added to
            // this profile. Use play history only to limit that subscription.
            if (package == 0 && !played.games.contains(&id)) || matches!(id, 480 | 228980) {
                continue;
            }
            let Some(entry) = catalog.get(&id) else {
                result.unresolved += 1;
                continue;
            };
            if !matches!(entry.kind, 1 | 2 | 8) || (family && entry.excluded) {
                continue;
            }
            if entry.name.is_empty() {
                result.unresolved += 1
            }
            let access = result.games.entry(id).or_default();
            if family {
                access.family += 1
            } else {
                access.own = true
            }
        }
    }
    common.then_some(result)
}
fn build(log: &str, root: &Path, id: u64) -> Option<Report> {
    let catalog = catalog::load(root);
    if catalog.is_empty() {
        return None;
    }
    let packages = limited(&root.join("appcache/packageinfo.vdf"), 64 << 20)?;
    parse(log, &packages, &catalog, &steam::played(root, id))
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ImportError {
    Incomplete,
    AccountChanged,
    Save,
}

pub fn sync(id: u64) -> Result<usize, ImportError> {
    import(id, None)
}
pub(crate) fn sync_auto(id: u64, cancelled: &AtomicBool) -> Result<usize, ImportError> {
    let first = import(id, Some(cancelled));
    if first != Err(ImportError::AccountChanged) || cancelled.load(Ordering::Acquire) {
        return first;
    }
    // An active session can disappear briefly during Steam startup. Discard
    // the entire first response and request a new one only on the same account.
    let Some(root) = steam::root() else {
        return first;
    };
    let exe = root.join("steam.exe");
    if !reconnected(id, || {
        if cancelled.load(Ordering::Acquire) {
            return Err(());
        }
        std::thread::sleep(Duration::from_millis(250));
        match steam::running() {
            Some((active, path)) if path.as_os_str().eq_ignore_ascii_case(exe.as_os_str()) => {
                Ok(Some(active))
            }
            Some(_) => Err(()),
            None => Ok(None),
        }
    }) {
        return first;
    }
    import(id, Some(cancelled))
}
fn reconnected(id: u64, mut poll: impl FnMut() -> Result<Option<u64>, ()>) -> bool {
    let mut consecutive = 0;
    for _ in 0..32 {
        match poll() {
            Ok(Some(active)) if active == id => consecutive += 1,
            Ok(None) => consecutive = 0,
            _ => return false,
        }
        if consecutive >= 6 {
            return true;
        }
    }
    false
}
fn import(id: u64, cancelled: Option<&AtomicBool>) -> Result<usize, ImportError> {
    let changed = ImportError::AccountChanged;
    let (active, exe) = steam::running().ok_or(changed)?;
    let root = exe.parent().ok_or(changed)?;
    if active != id
        || !steam::root().is_some_and(|p| p.as_os_str().eq_ignore_ascii_case(root.as_os_str()))
    {
        return Err(changed);
    }
    let check = || {
        if cancelled.is_some_and(|flag| flag.load(Ordering::Acquire))
            || !steam::running().is_some_and(|(active, path)| {
                active == id && path.as_os_str().eq_ignore_ascii_case(exe.as_os_str())
            })
        {
            Err(changed)
        } else {
            Ok(())
        }
    };
    let file = path(id).ok_or(ImportError::Save)?;
    let mut backoff = 0;
    refresh(&file, cancelled.is_some(), check, || {
        for _ in 0..backoff {
            std::thread::sleep(Duration::from_millis(150));
            check()?;
        }
        backoff += 8;
        request(root, &exe, id, check)
    })
}

fn refresh(
    file: &Path,
    auto: bool,
    check: impl Fn() -> Result<(), ImportError>,
    mut read: impl FnMut() -> Result<Report, ImportError>,
) -> Result<usize, ImportError> {
    let previous = load_file(file);
    let mut pending = None;
    let mut partial: Option<Report> = None;
    for attempt in 0..if auto { 4 } else { 1 } {
        // Reserve one extra request only for a valid list awaiting confirmation.
        if attempt == 3 && pending.is_none() {
            break;
        }
        check()?;
        let report = match read() {
            Ok(report) => report,
            Err(ImportError::Incomplete) => continue,
            Err(error) => return Err(error),
        };
        check()?;
        if report.unresolved != 0 {
            if !report.games.is_empty()
                && partial.as_ref().is_none_or(|old| {
                    !lost_access(old, &report)
                        && (old.games != report.games || report.unresolved < old.unresolved)
                })
            {
                partial = Some(report);
            }
            continue;
        }
        // Right after login, even a well-formed response may arrive before
        // shared titles. Confirm new, empty or reduced libraries on a second read.
        if auto
            && (previous.is_none()
                || report.games.is_empty()
                || previous
                    .as_ref()
                    .is_some_and(|old| lost_access(old, &report)))
            && pending.as_ref() != Some(&report.games)
        {
            pending = Some(report.games);
            continue;
        }
        return save(file, &report);
    }
    // A partial first import can expose useful games, but never mark it as
    // complete or replace an existing, complete library in the background.
    if let Some(report) = partial
        && previous.is_none_or(|old| old.unresolved != 0)
    {
        check()?;
        save(file, &report)?;
    }
    Err(ImportError::Incomplete)
}

fn request(
    root: &Path,
    exe: &Path,
    id: u64,
    check: impl Fn() -> Result<(), ImportError>,
) -> Result<Report, ImportError> {
    let failed = ImportError::Incomplete;
    let path = root.join("logs/console_log.txt");
    let mut log = ConsoleTail::open(&path)?;
    check()?;
    let mut child = crate::client_process(exe)
        .arg("+licenses_print")
        .spawn()
        .map_err(|_| failed)?;
    for _ in 0..60 {
        std::thread::sleep(Duration::from_millis(180));
        check()?;
        if child.try_wait().map_err(|_| failed)?.is_some()
            && let Some(data) = log.poll(&path)?
        {
            return build(&String::from_utf8_lossy(&data), root, id).ok_or(failed);
        }
    }
    Err(failed)
}

// Capture a new boundary before *each* request. A clean client may create
// console_log.txt only when the command arrives. GameJetty never creates it.
struct ConsoleTail {
    file: Option<fs::File>,
    start: u64,
    last: u64,
    stable: u8,
}
impl ConsoleTail {
    fn existing(path: &Path) -> Result<Option<fs::File>, ImportError> {
        match fs::File::open(path) {
            Ok(file) => Ok(Some(file)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(_) => Err(ImportError::Incomplete),
        }
    }
    fn open(path: &Path) -> Result<Self, ImportError> {
        let mut file = Self::existing(path)?;
        let start = match &mut file {
            Some(log) => log
                .seek(SeekFrom::End(0))
                .map_err(|_| ImportError::Incomplete)?,
            None => 0,
        };
        Ok(Self {
            file,
            start,
            last: start,
            stable: 0,
        })
    }
    fn poll(&mut self, path: &Path) -> Result<Option<Vec<u8>>, ImportError> {
        if self.file.is_none() {
            self.file = Self::existing(path)?;
        }
        let Some(log) = &mut self.file else {
            return Ok(None);
        };
        let end = log.metadata().map_err(|_| ImportError::Incomplete)?.len();
        if end < self.last || end - self.start > 32 << 20 {
            return Err(ImportError::Incomplete);
        }
        self.stable = if end == self.last && end > self.start {
            self.stable + 1
        } else {
            0
        };
        self.last = end;
        if self.stable < 4 {
            return Ok(None);
        }
        let mut data = vec![0; (end - self.start) as usize];
        log.read_exact(&mut data)
            .map_err(|_| ImportError::Incomplete)?;
        Ok(Some(data))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_gap_requires_a_new_stable_session_and_a_different_user_is_final() {
        let mut polls = [None, Some(2), None].into_iter();
        assert!(reconnected(2, || Ok(polls.next().unwrap_or(Some(2)))));
        let mut polls = [None, Some(3)].into_iter();
        assert!(!reconnected(2, || Ok(polls.next().unwrap_or(Some(2)))));
        assert!(!reconnected(2, || Ok(None)));
        assert!(!reconnected(2, || Err(())));
    }
    const HEADER: &str = "[t] ExecCommandLine: \"steam +licenses_print\"\n";
    fn block(package: u32, state: &str, ids: &[u32]) -> String {
        let items = ids.iter().map(|id| format!("{id}, ")).collect::<String>();
        format!(
            "[t] License packageID {package}:\n[t] - State : {state} (flags 0x200) - Apps : {items}({} in total) - Depots : 911, (1 in total)\n",
            ids.len()
        )
    }
    fn borrowed(package: u32, owner: u32, ids: &[u32]) -> String {
        block(package, "Active , Borrowed", ids).replace(
            "- Apps",
            &format!("- Purchased : Family Group - Original Owner : {owner} - Apps"),
        )
    }
    #[test]
    fn separate_own_family_and_exclusions() {
        let catalog = (1..=8)
            .map(|id| {
                (
                    id,
                    catalog::Entry {
                        name: "Title".into(),
                        kind: if id == 6 { 32 } else { 1 },
                        excluded: id == 4,
                        installed_only: false,
                    },
                )
            })
            .collect();
        let base = HEADER.to_owned()
            + &block(0, "Active", &[1, 2])
            + &block(1, "Active", &[3, 4])
            + &block(2, "Inactive", &[7]);
        let text = base.clone()
            + &borrowed(4, 120, &[3, 4, 5, 6])
            + &borrowed(4, 120, &[3])
            + &borrowed(4, 121, &[3]);
        let played = steam::PlayHistory {
            games: BTreeSet::from([1]),
            incomplete: false,
        };
        let report = parse(&text, &[], &catalog, &played).unwrap();
        assert_eq!(
            report.games.keys().copied().collect::<Vec<_>>(),
            [1, 3, 4, 5]
        );
        assert_eq!(
            report.games[&3],
            Access {
                own: true,
                family: 2,
                hidden: false
            }
        );
        assert_eq!(
            report.games[&4],
            Access {
                own: true,
                family: 0,
                hidden: false
            }
        );
        assert_eq!(
            report.games[&5],
            Access {
                own: false,
                family: 1,
                hidden: false
            }
        );
        let next = parse(&base, &[], &catalog, &Default::default()).unwrap();
        assert_eq!(next.games[&3].family, 0);
        assert!(next.games[&3].own);
        assert!(!next.games.contains_key(&5));
        assert!(!serde_json::to_string(&report).unwrap().contains("120"));
    }
    fn temp_file(case: &str) -> PathBuf {
        let file = std::env::temp_dir().join(format!(
            "gamejetty-{case}-{}-{:?}.json",
            std::process::id(),
            std::thread::current().id()
        ));
        assert!(!file.exists());
        file
    }
    fn one_game(own: bool, family: u32, unresolved: usize) -> Report {
        Report {
            games: BTreeMap::from([(
                10,
                Access {
                    own,
                    family,
                    hidden: false,
                },
            )]),
            unresolved,
            ..Default::default()
        }
    }
    #[test]
    fn partial_import_preserves_both_license_types_for_the_same_game() {
        let file = temp_file("access");
        assert_eq!(save(&file, &one_game(true, 2, 0)), Ok(1));
        let original = fs::read(&file).unwrap();
        for partial in [
            one_game(false, 2, 1),
            one_game(true, 0, 1),
            one_game(true, 1, 1),
        ] {
            assert_eq!(save(&file, &partial), Err(ImportError::Incomplete));
            assert_eq!(fs::read(&file).unwrap(), original);
        }
        assert_eq!(save(&file, &one_game(true, 3, 1)), Ok(1));
        assert_eq!(save(&file, &one_game(false, 1, 0)), Ok(1));
        assert_eq!(load_file(&file).unwrap().games, one_game(false, 1, 0).games);
        fs::remove_file(file).unwrap();
    }
    #[test]
    fn first_login_retries_catalog_and_partial_results_before_saving() {
        let file = temp_file("first-login");
        let mut responses = [
            Err(ImportError::Incomplete),
            Ok(one_game(false, 1, 1)),
            Ok(one_game(true, 2, 0)),
            Ok(one_game(true, 2, 0)),
        ]
        .into_iter();
        assert_eq!(
            refresh(
                &file,
                true,
                || Ok(()),
                || {
                    assert!(!file.exists());
                    responses.next().unwrap()
                }
            ),
            Ok(1)
        );
        assert_eq!(responses.len(), 0);
        assert_eq!(load_file(&file).unwrap().games, one_game(true, 2, 0).games);
        fs::remove_file(file).unwrap();
    }
    #[test]
    fn first_personal_only_reply_must_wait_for_family_data() {
        let file = temp_file("family-late");
        let mut results = [
            one_game(true, 0, 0),
            one_game(true, 3, 0),
            one_game(true, 3, 0),
        ]
        .into_iter();
        assert_eq!(
            refresh(&file, true, || Ok(()), || Ok(results.next().unwrap())),
            Ok(1)
        );
        assert_eq!(load_file(&file).unwrap().games[&10].family, 3);
        fs::remove_file(file).unwrap();
    }
    #[test]
    fn incomplete_auto_import_never_reports_success_or_overwrites_a_good_snapshot() {
        let file = temp_file("bounded");
        let mut attempts = 0;
        assert_eq!(
            refresh(
                &file,
                true,
                || Ok(()),
                || {
                    attempts += 1;
                    Ok(one_game(false, 1, 1))
                }
            ),
            Err(ImportError::Incomplete)
        );
        assert_eq!(attempts, 3);
        assert_eq!(load_file(&file).unwrap().unresolved, 1);
        save(&file, &one_game(true, 1, 0)).unwrap();
        let original = fs::read(&file).unwrap();
        assert_eq!(
            refresh(&file, true, || Ok(()), || Ok(one_game(false, 1, 1))),
            Err(ImportError::Incomplete)
        );
        assert_eq!(fs::read(&file).unwrap(), original);
        fs::remove_file(file).unwrap();
    }
    #[test]
    fn transient_loss_does_not_replace_a_complete_snapshot() {
        let file = temp_file("family");
        let complete = one_game(true, 2, 0);
        save(&file, &complete).unwrap();
        let mut reads = [Report::default(), one_game(true, 0, 0), complete.clone()].into_iter();
        assert_eq!(
            refresh(&file, true, || Ok(()), || Ok(reads.next().unwrap())),
            Ok(1)
        );
        assert_eq!(reads.len(), 0);
        assert_eq!(load_file(&file).unwrap().games, complete.games);
        let mut count = 0;
        assert_eq!(
            refresh(
                &file,
                true,
                || Ok(()),
                || {
                    count += 1;
                    Ok(one_game(true, 0, 0))
                }
            ),
            Ok(1)
        );
        assert_eq!(count, 2);
        assert_eq!(load_file(&file).unwrap().games[&10].family, 0);
        fs::remove_file(file).unwrap();
    }
    #[test]
    fn timestamps_come_from_saved_files_and_are_not_identifying_report_fields() {
        let file = temp_file("snapshot-time");
        save(&file, &one_game(false, 1, 0)).unwrap();
        let report = load_file(&file).unwrap();
        fs::remove_file(file).unwrap();
        assert_ne!(report.updated_at, 0);
        assert!(
            !serde_json::to_string(&report)
                .unwrap()
                .contains("updated_at")
        );
    }
    #[test]
    fn manual_incomplete_reply_cannot_replace_the_last_success() {
        let file = temp_file("manual-incomplete");
        save(&file, &one_game(true, 1, 0)).unwrap();
        let previous = fs::read(&file).unwrap();
        let response = refresh(&file, false, || Ok(()), || Ok(one_game(true, 2, 1)));
        let stored = fs::read(&file).unwrap();
        fs::remove_file(file).unwrap();
        assert_eq!(response, Err(ImportError::Incomplete));
        assert_eq!(stored, previous);
    }
    #[test]
    fn manual_import_keeps_one_command_and_explicit_ownership_changes() {
        let file = temp_file("manual");
        save(&file, &one_game(true, 1, 0)).unwrap();
        let mut count = 0;
        assert_eq!(
            refresh(
                &file,
                false,
                || Ok(()),
                || {
                    count += 1;
                    Ok(Report::default())
                }
            ),
            Ok(0)
        );
        assert_eq!(count, 1);
        assert!(load_file(&file).unwrap().games.is_empty());
        fs::remove_file(file).unwrap();
    }
    #[test]
    fn cancellation_or_profile_change_prevents_writes_and_retries() {
        let file = temp_file("cancelled");
        let changed = std::cell::Cell::new(false);
        let check = || {
            if changed.get() {
                Err(ImportError::AccountChanged)
            } else {
                Ok(())
            }
        };
        assert_eq!(
            refresh(&file, true, check, || {
                changed.set(true);
                Ok(one_game(true, 0, 0))
            }),
            Err(ImportError::AccountChanged)
        );
        assert_eq!(
            refresh(&file, true, check, || panic!("unexpected command")),
            Err(ImportError::AccountChanged)
        );
        assert!(!file.exists());
    }
    #[test]
    fn fresh_console_output_excludes_earlier_sessions_even_after_a_retry() {
        use std::io::Write;
        let file = temp_file("new-log");
        let mut first = ConsoleTail::open(&file).unwrap();
        assert!(first.poll(&file).unwrap().is_none());
        fs::write(&file, b"new log").unwrap();
        let read = |tail: &mut ConsoleTail| (0..8).find_map(|_| tail.poll(&file).unwrap()).unwrap();
        assert_eq!(read(&mut first), b"new log");
        let mut retry = ConsoleTail::open(&file).unwrap();
        fs::OpenOptions::new()
            .append(true)
            .open(&file)
            .unwrap()
            .write_all(b"next")
            .unwrap();
        assert_eq!(read(&mut retry), b"next");
        let mut truncated = ConsoleTail::open(&file).unwrap();
        fs::write(&file, b"x").unwrap();
        assert_eq!(truncated.poll(&file), Err(ImportError::Incomplete));
        fs::remove_file(file).unwrap();
    }
    #[test]
    fn incomplete_history_cannot_replace_a_more_complete_profile() {
        let file = std::env::temp_dir().join(format!(
            "gamejetty-history-{}-{:?}.json",
            std::process::id(),
            std::thread::current().id()
        ));
        assert!(!file.exists());
        let catalog = [10, 20]
            .into_iter()
            .map(|id| {
                (
                    id,
                    catalog::Entry {
                        name: "Game".into(),
                        kind: 1,
                        excluded: false,
                        installed_only: false,
                    },
                )
            })
            .collect();
        let text = HEADER.to_owned() + &block(0, "Active", &[10]) + &block(1, "Active", &[20]);
        let read = |history| parse(&text, &[], &catalog, &history).unwrap();
        let full = read(steam::PlayHistory {
            games: BTreeSet::from([10]),
            incomplete: false,
        });
        assert_eq!(save(&file, &full), Ok(2));
        let original = fs::read(&file).unwrap();
        let partial = read(steam::PlayHistory {
            incomplete: true,
            ..Default::default()
        });
        assert!(partial.games[&20].own);
        assert!(!partial.games.contains_key(&10));
        assert_eq!(save(&file, &partial), Err(ImportError::Incomplete));
        assert_eq!(fs::read(&file).unwrap(), original);
        let empty_history = read(steam::PlayHistory::default());
        assert_eq!(save(&file, &empty_history), Ok(1));
        assert!(load_file(&file).unwrap().games[&20].own);
        fs::remove_file(file).unwrap();
    }

    #[test]
    fn reject_old_mixed_truncated_or_incomplete_responses() {
        let base = HEADER.to_owned() + &block(0, "Active", &[1]);
        for invalid in [
            base.replace(HEADER, ""),
            base.clone() + &base,
            base.clone() + "License packageID 5:",
            base.replace("1 in total", "44 in total"),
            HEADER.into(),
        ] {
            assert!(parse(&invalid, &[], &Default::default(), &Default::default()).is_none());
        }
        assert!(
            parse(&base, &[], &Default::default(), &Default::default())
                .unwrap()
                .games
                .is_empty()
        );
    }
}
