//! Session-only diagnostics. Never retain error strings, paths or identities.
use crate::{App, Msg, autosync::Event, launch, licenses::ImportError, tr};
use std::sync::{
    OnceLock,
    atomic::{AtomicU8, Ordering},
};

static GRAPHICS: AtomicU8 = AtomicU8::new(0);

pub(crate) fn renderer(renderer: &iced::Renderer) {
    let kind = match renderer {
        iced::Renderer::Primary(_) => 1,
        iced::Renderer::Secondary(_) => 2,
    };
    if GRAPHICS.load(Ordering::Relaxed) != kind {
        GRAPHICS.store(kind, Ordering::Relaxed);
    }
}

fn windows() -> &'static str {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| {
        let build = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
            .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
            .and_then(|key| key.get_value::<String, _>("CurrentBuildNumber"))
            .ok()
            .and_then(|v| v.parse::<u32>().ok());
        match build {
            Some(n) => format!("Windows {} · {n} · x64", if n >= 22000 { 11 } else { 10 }),
            None => "Windows x64".into(),
        }
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Issue {
    Partial,
    Account,
    Storage,
    Library,
    Switch,
    Launch,
    Backup,
    Setup,
    Network,
    Tray,
    Artwork,
    Transfer,
}
impl Issue {
    pub(crate) fn label(self) -> (&'static str, &'static str) {
        match self {
            Self::Partial => (
                "GJ-IMPORT-PARTIAL",
                tr!("Неполный ответ Steam", "Incomplete Steam response"),
            ),
            Self::Account => (
                "GJ-ACCOUNT",
                tr!("Сеанс Steam изменился", "Steam session changed"),
            ),
            Self::Storage => ("GJ-SAVE", tr!("Ошибка сохранения", "Could not save data")),
            Self::Library => (
                "GJ-LIBRARY",
                tr!("Не все данные прочитаны", "Could not read all library data"),
            ),
            Self::Switch => (
                "GJ-STEAM",
                tr!("Проверьте вход в Steam", "Check your Steam sign-in"),
            ),
            Self::Launch => (
                "GJ-ACTION",
                tr!("Steam не выполнил действие", "Steam action failed"),
            ),
            Self::Backup => (
                "GJ-BACKUP",
                tr!("Сбой резервного копирования", "Backup or restore failed"),
            ),
            Self::Setup => (
                "GJ-UPDATE",
                tr!("Обновление не установлено", "Update not installed"),
            ),
            Self::Network => (
                "GJ-CHECK",
                tr!("Не удалось проверить версию", "Version check failed"),
            ),
            Self::Tray => ("GJ-TRAY", tr!("Трей недоступен", "System tray unavailable")),
            Self::Artwork => (
                "GJ-ART",
                tr!("Не удалось сохранить обложку", "Could not save artwork"),
            ),
            Self::Transfer => (
                "GJ-DOWNLOAD",
                tr!("Проверьте загрузки Steam", "Check Steam downloads"),
            ),
        }
    }
}

#[derive(Default)]
pub(crate) struct Diagnostics {
    pub(crate) recent: Vec<Issue>,
    pub(crate) copied: bool,
}
impl Diagnostics {
    pub(crate) fn add(&mut self, issue: Issue) {
        self.copied = false;
        self.recent.retain(|v| *v != issue);
        if self.recent.len() >= 5 {
            self.recent.remove(0);
        }
        self.recent.push(issue)
    }
    pub(crate) fn observe(&mut self, msg: &Msg) {
        let issue = match msg {
            Msg::ActiveImported(_, Err(e))
            | Msg::Imported(_, Err(e))
            | Msg::SyncEvent(Event::Read(_, Err(e))) => match e {
                ImportError::Incomplete => Issue::Partial,
                ImportError::AccountChanged => Issue::Account,
                ImportError::Save => Issue::Storage,
            },
            Msg::LaunchPhase(launch::Phase::Failed(_), _) => Issue::Launch,
            Msg::SteamOpened(Err(_)) => Issue::Switch,
            Msg::BackupResult(_, Err(_)) => Issue::Backup,
            Msg::Checked(Err(_)) => Issue::Network,
            Msg::ImageSaved(_, _, Err(_)) => Issue::Artwork,
            Msg::Show(_) | Msg::Scanned(_) => {
                self.copied = false;
                return;
            }
            _ => return,
        };
        self.add(issue);
    }
}

impl App {
    pub(crate) fn diagnostic_rows(&self) -> [(&'static str, &'static str); 6] {
        let steam = match &self.local {
            None => tr!("Деморежим", "Demo"),
            Some(l) if l.scanning => tr!("Сканирование", "Scanning"),
            Some(l) if l.stale => tr!("Список устарел", "Snapshot out of date"),
            Some(l) if !l.info.found => tr!("Не найден", "Not found"),
            Some(l) if l.importing || self.sync.refreshing() => tr!("Импорт", "Importing"),
            Some(l) if l.info.active.is_some() => tr!("Вход выполнен", "Signed in"),
            _ => tr!("Нет активного профиля", "No active profile"),
        };
        let graphics = match GRAPHICS.load(Ordering::Relaxed) {
            1 => "wgpu",
            2 => tr!("Программный · tiny-skia", "Software · tiny-skia"),
            _ => tr!("Определяется", "Pending"),
        };
        let storage = if self.save_error || self.library_error {
            tr!("Ошибка", "Error")
        } else if self.file.is_none() {
            tr!("Без записи", "Read only")
        } else {
            tr!("Доступно", "Available")
        };
        [
            ("GameJetty", concat!("v", env!("CARGO_PKG_VERSION"))),
            (tr!("Система", "System"), windows()),
            (tr!("Отрисовка", "Renderer"), graphics),
            ("Steam", steam),
            (tr!("Хранилище", "Storage"), storage),
            (
                tr!("Системный трей", "System tray"),
                if self.desktop.bridge.is_some() {
                    tr!("Доступен", "Available")
                } else {
                    tr!("Недоступен", "Unavailable")
                },
            ),
        ]
    }
    pub(crate) fn diagnostic_text(&self) -> String {
        let mut lines: Vec<_> = self
            .diagnostic_rows()
            .into_iter()
            .map(|(k, v)| format!("{k} · {v}"))
            .collect();
        for issue in self.diagnostics.recent.iter().rev() {
            let (code, label) = issue.label();
            lines.push(format!("{code} · {label}"));
        }
        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Local, Panel};

    #[test]
    fn report_only_contains_fixed_fields_even_on_errors() {
        let mut app = App {
            local: Some(Local::default()),
            ..App::default()
        };
        let local = app.local.as_mut().unwrap();
        local.info.found = true;
        local.info.active = Some(9999999999);
        local.info.folders.push("C:/private-folder".into());
        app.query = "private-query".into();
        app.prefs.aliases.insert(9999999999, "private-alias".into());
        app.panel = Panel::Diagnostics;
        let _ = app.update(Msg::ActiveImported(
            9999999999,
            Err(ImportError::Incomplete),
        ));
        let report = app.diagnostic_text();
        for secret in [
            "9999999999",
            "private-alias",
            "private-folder",
            "private-query",
        ] {
            assert!(!report.contains(secret));
        }
        assert!(report.contains("GJ-IMPORT-PARTIAL"));
        assert!(report.contains(env!("CARGO_PKG_VERSION")));
        assert!(report.contains("Steam"));
        assert!(report.contains("Windows"));
        let _ = app.update(Msg::ClearDiagnostics);
        assert!(!app.diagnostic_text().contains("GJ-IMPORT-PARTIAL"));
    }

    #[test]
    fn last_issues_are_deduplicated_and_bounded_in_memory() {
        let mut log = Diagnostics::default();
        for issue in [
            Issue::Library,
            Issue::Setup,
            Issue::Backup,
            Issue::Switch,
            Issue::Storage,
            Issue::Partial,
            Issue::Storage,
        ] {
            log.add(issue);
        }
        assert_eq!(log.recent.len(), 5);
        assert_eq!(log.recent.last(), Some(&Issue::Storage));
        assert!(!log.recent.contains(&Issue::Library));
    }
}
