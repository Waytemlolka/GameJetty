//! Read-only snapshots of Steam's library manifests. No Steam user data, file
//! names or paths are retained in the monitor or logged in UI messages.
use crate::steam::{field, install_dir, read_obj};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

// AppState is a bitset. Steam may keep the last operation's byte counters
// even after StateFlags has returned to FullyInstalled.
const UNINSTALLED: u32 = 1;
const REQUIRED: u32 = 2;
const INSTALLED: u32 = 4;
const QUEUED: u32 = 8;
const RUNNING: u32 = 256;
const PAUSED: u32 = 512;
const STARTED: u32 = 1024;
const REMOVING: u32 = 2048;
const VALIDATING: u32 = 1 << 17;
const ADDING: u32 = 1 << 18;
const ALLOCATING: u32 = 1 << 19;
const DOWNLOADING: u32 = 1 << 20;
const STAGING: u32 = 1 << 21;
const COMMITTING: u32 = 1 << 22;
const STOPPING: u32 = 1 << 23;

/// Order the currently moving transfer before pending entries in the footer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Phase {
    Downloading,
    Staging,
    Verifying,
    Preparing,
    Removing,
    Queued,
    Paused,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transfer {
    pub id: u32,
    pub phase: Phase,
    /// Byte counters for this phase. No percentage without a known total.
    pub done: u64,
    pub total: Option<u64>,
    /// Bytes per second and remaining download seconds. No disk work included.
    pub speed: Option<u64>,
    pub eta: Option<u64>,
}

/// Paused and queued jobs can stay in Steam for days without any work in progress.
pub(crate) fn active(items: &[Transfer]) -> bool {
    items
        .iter()
        .any(|t| !matches!(t.phase, Phase::Paused | Phase::Queued))
}

#[derive(Clone, Debug)]
struct Sample {
    changed: Instant,
    done: u64,
    total: Option<u64>,
    rate: Option<u64>,
    gap_since: Option<Instant>,
}

impl Sample {
    fn record(prev: Option<&Self>, now: Instant, done: u64, total: Option<u64>) -> Self {
        let mut next = Self {
            changed: now,
            done,
            total,
            rate: None,
            gap_since: None,
        };
        let Some(old) = prev.filter(|p| p.total == total && p.done <= done) else {
            return next;
        };
        let dt = now.saturating_duration_since(old.changed);
        if done == old.done {
            // Keep the baseline between sparse writes, but expire stale speed.
            next.changed = old.changed;
            if dt <= Duration::from_secs(30) {
                next.rate = old.rate;
            }
        } else if (Duration::from_millis(100)..=Duration::from_secs(90)).contains(&dt) {
            let bytes = u128::from(done - old.done);
            next.rate = u64::try_from(bytes * 1_000_000_000 / dt.as_nanos())
                .ok()
                .filter(|v| *v > 0);
        }
        next
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    library: usize,
    changed: SystemTime,
    size: u64,
}

#[derive(Clone, Debug)]
enum Seen {
    Absent,
    Unreadable,
    Installed(Option<Stamp>, u64),
    Transfer(Transfer),
}

impl Seen {
    // When Steam temporarily leaves two manifests during a move, do not
    // consider a game gone while the other library still has it.
    fn priority(&self) -> u8 {
        match self {
            Self::Absent => 0,
            Self::Unreadable => 1,
            Self::Installed(..) => 2,
            Self::Transfer(t) => 16 - t.phase as u8,
        }
    }
}

pub(super) fn pending(flags: u32) -> bool {
    phase(flags, false, false).is_some()
}

fn phase(flags: u32, has_download: bool, has_stage: bool) -> Option<Phase> {
    let has = |mask| flags & mask != 0;
    if has(REMOVING) {
        Some(Phase::Removing)
    } else if has(PAUSED | STOPPING) {
        Some(Phase::Paused)
    } else if has(VALIDATING) {
        Some(Phase::Verifying)
    } else if has(DOWNLOADING) {
        Some(Phase::Downloading)
    } else if has(STAGING | COMMITTING) {
        Some(Phase::Staging)
    } else if has(ALLOCATING | ADDING) {
        Some(Phase::Preparing)
    } else if has(QUEUED) && !has(RUNNING) {
        Some(Phase::Queued)
    } else if has(RUNNING | STARTED) {
        // Several client builds only write UpdateStarted + UpdateRequired.
        Some(if has_download {
            Phase::Downloading
        } else if has_stage {
            Phase::Staging
        } else {
            Phase::Preparing
        })
    } else if has(REQUIRED) && !has(INSTALLED | UNINSTALLED) {
        Some(Phase::Queued)
    } else {
        None
    }
}

fn manifest(
    path: &Path,
    id: u32,
    stamp: Option<Stamp>,
    samples: &mut BTreeMap<u32, Sample>,
    previous: &BTreeMap<u32, Sample>,
    now: Instant,
) -> Option<Seen> {
    let obj = read_obj(path, "AppState")?;
    if field(&obj, "appid")?.parse::<u32>().ok()? != id {
        return None;
    }
    let flags = field(&obj, "StateFlags")?.parse::<u32>().ok()?;
    let bytes = |key| field(&obj, key)?.parse::<u64>().ok();
    let counters = |done, total| {
        let done = bytes(done)?;
        let total = bytes(total).filter(|n| *n > 0);
        total.is_none_or(|n| done <= n).then_some((done, total))
    };
    let get = counters("BytesDownloaded", "BytesToDownload");
    let stage = counters("BytesStaged", "BytesToStage");
    let left =
        |pair: Option<(u64, Option<u64>)>| pair.is_some_and(|(n, t)| t.is_some_and(|t| n < t));
    let Some(phase) = phase(flags, left(get), left(stage)) else {
        if flags & UNINSTALLED != 0 {
            return Some(Seen::Absent);
        }
        if flags & INSTALLED != 0 {
            install_dir(&obj, path.parent()?)?;
            return Some(Seen::Installed(
                stamp,
                bytes("LastPlayed").unwrap_or_default(),
            ));
        }
        return None;
    };
    // Steam briefly writes 0/0 during a priority change (e.g. shaders).
    // Only bridge this specific transitional state, never a pause or restart.
    if flags & STARTED != 0
        && phase == Phase::Preparing
        && flags & (ALLOCATING | ADDING) == 0
        && get.is_none_or(|pair| pair == (0, None))
        && stage.is_none_or(|pair| pair == (0, None))
        && let Some(old) = previous.get(&id).filter(|s| s.total.is_some())
    {
        let since = old.gap_since.unwrap_or(now);
        if now.saturating_duration_since(since) < Duration::from_secs(3) {
            samples.insert(
                id,
                Sample {
                    gap_since: Some(since),
                    ..old.clone()
                },
            );
            return Some(Seen::Transfer(Transfer {
                id,
                phase: Phase::Downloading,
                done: old.done,
                total: old.total,
                speed: None,
                eta: None,
            }));
        }
    }
    let counts = match phase {
        Phase::Downloading | Phase::Queued | Phase::Paused => get,
        Phase::Staging => stage,
        _ => None,
    };
    let (done, total) = counts.unwrap_or((0, None));
    let mut t = Transfer {
        id,
        phase,
        done,
        total,
        speed: None,
        eta: None,
    };
    if phase == Phase::Downloading && counts.is_some() && total != Some(done) {
        let sample = Sample::record(previous.get(&id), now, done, total);
        t.speed = sample.rate;
        if let (Some(rate), Some(size)) = (sample.rate, total) {
            // Estimate only the time left on the network. Expiring an
            // estimate must never imply that the download actually finished.
            let age = now.saturating_duration_since(sample.changed).as_secs();
            let remaining = (size - done).div_ceil(rate).saturating_sub(age);
            t.eta = (remaining > 0).then_some(remaining);
        }
        samples.insert(id, sample);
    }
    Some(Seen::Transfer(t))
}

#[derive(Clone, Default, Debug)]
pub struct Monitor {
    pub items: Vec<Transfer>,
    files: BTreeMap<u32, Seen>,
    samples: BTreeMap<u32, Sample>,
    complete: bool,
}

impl Monitor {
    pub(crate) fn fully_read(&self) -> bool {
        self.complete && !self.files.values().any(|s| matches!(s, Seen::Unreadable))
    }

    // The existing metadata cache already invalidates changed manifests.
    // Carry the latest play time without scanning the library a second time.
    pub fn played(&self, id: u32) -> Option<u64> {
        match self.files.get(&id) {
            Some(Seen::Installed(_, played)) if *played != 0 => Some(*played),
            _ => None,
        }
    }

    /// None means in progress, unreadable, or not yet observed.
    pub fn installed(&self, id: u32) -> Option<bool> {
        match self.files.get(&id) {
            Some(Seen::Installed(..)) => Some(true),
            Some(Seen::Absent) | None if self.complete => Some(false),
            _ => None,
        }
    }

    pub fn poll(&mut self, roots: &[PathBuf]) {
        self.poll_at(roots, Instant::now());
    }

    fn poll_at(&mut self, roots: &[PathBuf], now: Instant) {
        let mut next = Self {
            complete: !roots.is_empty(),
            ..Self::default()
        };
        for (library, root) in roots.iter().enumerate() {
            let Ok(entries) = fs::read_dir(root.join("steamapps")) else {
                next.complete = false;
                continue;
            };
            for entry in entries {
                let Ok(entry) = entry else {
                    next.complete = false;
                    continue;
                };
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                let Some(id) = name
                    .strip_prefix("appmanifest_")
                    .and_then(|n| n.strip_suffix(".acf"))
                    .and_then(|n| n.parse::<u32>().ok())
                    .filter(|n| *n > 0)
                else {
                    continue;
                };
                let state = entry
                    .metadata()
                    .ok()
                    .filter(|k| k.is_file())
                    .and_then(|meta| {
                        // On Windows this metadata is supplied by the directory listing.
                        // Avoid reading and parsing all completed games every 750 ms.
                        let stamp = meta.modified().ok().map(|changed| Stamp {
                            library,
                            changed,
                            size: meta.len(),
                        });
                        if let Some(old @ Seen::Installed(Some(last), _)) = self.files.get(&id)
                            && stamp == Some(*last)
                        {
                            return Some(old.clone());
                        }
                        manifest(
                            &entry.path(),
                            id,
                            stamp,
                            &mut next.samples,
                            &self.samples,
                            now,
                        )
                    })
                    .unwrap_or(Seen::Unreadable);
                if next
                    .files
                    .get(&id)
                    .is_none_or(|old| state.priority() > old.priority())
                {
                    next.files.insert(id, state);
                }
            }
        }
        // A manifest can disappear for a tick during atomic replacement.
        // Confirm disappearance only after a second clean scan.
        for (&id, old) in &self.files {
            if matches!(old, Seen::Installed(..) | Seen::Transfer(_)) {
                next.files.entry(id).or_insert(Seen::Unreadable);
            }
        }
        next.items = next
            .files
            .values()
            .filter_map(|s| match s {
                Seen::Transfer(t) => Some(t.clone()),
                _ => None,
            })
            .collect();
        next.items.sort_by_key(|item| item.phase);
        *self = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_counters_and_update_required_are_not_an_active_transfer() {
        for flags in [INSTALLED, INSTALLED | REQUIRED, INSTALLED | 8192, 70] {
            assert_eq!(phase(flags, true, true), None);
        }
        assert_eq!(phase(1026, true, true), Some(Phase::Downloading));
        assert_eq!(phase(1026, false, true), Some(Phase::Staging));
        assert_eq!(phase(STARTED | QUEUED, true, true), Some(Phase::Queued));
        assert_eq!(
            phase(STARTED | PAUSED | DOWNLOADING, true, true),
            Some(Phase::Paused)
        );
        assert_eq!(
            phase(VALIDATING | RUNNING, false, true),
            Some(Phase::Verifying)
        );
        assert_eq!(
            phase(ALLOCATING | RUNNING, true, true),
            Some(Phase::Preparing)
        );
        assert_eq!(
            phase(INSTALLED | REMOVING, false, false),
            Some(Phase::Removing)
        );
    }

    #[test]
    fn sparse_updates_keep_the_baseline_without_showing_stale_estimates() {
        let start = Instant::now();
        let at = |s| start + Duration::from_secs(s);
        let mut sample = Sample::record(None, start, 10, Some(1000));
        for n in 1..5 {
            sample = Sample::record(Some(&sample), at(n), 10, Some(1000));
            assert_eq!(sample.rate, None);
        }
        sample = Sample::record(Some(&sample), at(5), 110, Some(1000));
        assert_eq!(sample.rate, Some(20));
        assert_eq!(
            Sample::record(Some(&sample), at(6), 110, Some(1000)).rate,
            Some(20)
        );
        for (t, done, total) in [
            (7, 0, 1000),
            (8, 120, 2000),
            (36, 110, 1000),
            (100, 120, 1000),
        ] {
            assert_eq!(
                Sample::record(Some(&sample), at(t), done, Some(total)).rate,
                None
            );
        }
    }

    #[test]
    fn short_zero_reset_keeps_speed_baseline_until_next_steam_write() {
        let root = std::env::temp_dir().join(format!("gj-sparse-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let apps = root.join("steamapps");
        fs::create_dir(&apps).unwrap();
        let path = apps.join("appmanifest_20.acf");
        let mut monitor = Monitor::default();
        let start = Instant::now();
        let mut observe = |s, done: u64, total: u64| {
            fs::write(
                &path,
                format!(
                    r#""AppState" {{ "appid" "20" "StateFlags" "1026"
                "BytesDownloaded" "{done}" "BytesToDownload" "{total}" }}"#
                ),
            )
            .unwrap();
            monitor.poll_at(std::slice::from_ref(&root), start + Duration::from_secs(s));
            monitor.items[0].clone()
        };
        let size = 275_295_648;
        let done = 35_903_008;
        assert_eq!(observe(0, 0, size).speed, None);
        assert_eq!(observe(4, 0, 0).phase, Phase::Downloading);
        assert_eq!(observe(5, 0, 0).total, Some(size));
        let first = observe(6, done, size);
        assert_eq!(first.speed, Some(5_983_834));
        assert_eq!(first.eta, Some(41));
        let next = observe(23, done, size);
        assert_eq!(next.done, done);
        assert_eq!(next.speed, first.speed);
        assert_eq!(next.eta, Some(24));
        assert_eq!(observe(24, 0, 0).done, done);
        assert_eq!(observe(27, 0, 0).phase, Phase::Preparing);
        assert_eq!(observe(28, done, size).speed, None);
        let fresh = observe(29, size - 5, size);
        assert_eq!(fresh.eta, Some(1));
        assert_eq!(observe(30, size - 5, size).eta, None);
        fs::remove_file(path).unwrap();
        fs::remove_dir(apps).unwrap();
        fs::remove_dir(root).unwrap();
    }

    #[test]
    fn two_libraries_pause_staging_removal_and_bad_manifest() {
        let temp = std::env::temp_dir().join(format!("gj-transfers-{}", std::process::id()));
        fs::create_dir(&temp).unwrap();
        let roots = [temp.join("A"), temp.join("B")];
        for root in &roots {
            fs::create_dir_all(root.join("steamapps/common/Test")).unwrap();
        }
        let first = roots[0].join("steamapps/appmanifest_10.acf");
        let second = roots[1].join("steamapps/appmanifest_20.acf");
        let write = |flags, bytes| {
            fs::write(
                &second,
                format!(
                    r#""AppState" {{
                "appid" "20" "installdir" "Test" "StateFlags" "{flags}"
                "BytesDownloaded" "{bytes}" "BytesToDownload" "1001"
                "BytesStaged" "40" "BytesToStage" "5000"
            }}"#
                ),
            )
            .unwrap();
        };
        fs::write(
            &first,
            r#""AppState" { "appid" "10" "StateFlags" "4" "installdir" "Test" }"#,
        )
        .unwrap();
        let mut m = Monitor::default();
        let now = Instant::now();
        let at = |n| now + Duration::from_secs(n);
        assert_eq!(m.installed(10), None);
        write(STARTED, 1);
        m.poll_at(&roots, at(0));
        assert!(m.fully_read());
        assert!(active(&m.items));
        assert_eq!(m.installed(10), Some(true));
        assert_eq!(m.installed(20), None);
        assert_eq!(m.items[0].speed, None);
        write(STARTED, 301);
        m.poll_at(&roots, at(3));
        assert_eq!(m.items[0].speed, Some(100));
        assert_eq!(m.items[0].eta, Some(7));
        write(PAUSED | STARTED, 301);
        m.poll_at(&roots, at(4));
        assert_eq!(m.items[0].phase, Phase::Paused);
        assert!(!active(&m.items));
        assert_eq!(m.items[0].speed, None);
        write(DOWNLOADING, 501);
        m.poll_at(&roots, at(6));
        assert_eq!(m.items[0].speed, None);
        write(STAGING, 1001);
        m.poll_at(&roots, at(7));
        assert!(active(&m.items));
        assert_eq!((m.items[0].done, m.items[0].total), (40, Some(5000)));
        assert_eq!(m.items[0].eta, None);
        write(INSTALLED, 1001);
        m.poll(&roots);
        assert_eq!(m.installed(20), Some(true));
        assert!(m.items.is_empty());
        write(REMOVING, 1001);
        m.poll(&roots);
        assert!(active(&m.items));
        assert_eq!(m.installed(20), None);
        fs::remove_file(&second).unwrap();
        m.poll(&roots);
        assert_eq!(m.installed(20), None);
        m.poll(&roots);
        assert_eq!(m.installed(20), Some(false));
        for bad in [
            r#""AppState" {"#,
            r#""AppState" { "appid" "10" "StateFlags" "1" }"#,
        ] {
            fs::write(&second, bad).unwrap();
            m.poll(&roots);
            assert!(!m.fully_read());
            assert_eq!(m.installed(20), None);
            assert_eq!(m.installed(10), Some(true));
        }
        m.poll(&[temp.join("unavailable")]);
        assert!(!m.fully_read());
        assert_eq!(m.installed(20), None);
        assert_eq!(m.installed(100), None);
        fs::remove_dir_all(&temp).unwrap();
    }
}
