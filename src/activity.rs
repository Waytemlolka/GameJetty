//! Read-only checks. Steam's active user may disappear before the client exits.
use std::io;
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_NO_MORE_FILES, GetLastError, INVALID_HANDLE_VALUE},
    System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    },
};
use winreg::{RegKey, enums::HKEY_CURRENT_USER};

fn steam() -> io::Result<RegKey> {
    RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Valve\Steam")
}

fn running_flag(value: io::Result<u32>) -> io::Result<u32> {
    // An app may have metadata but no Running value. An unreadable value is different.
    match value {
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(0),
        result => result,
    }
}

fn activity(
    mut foreground: impl FnMut() -> io::Result<u32>,
    apps: impl IntoIterator<Item = io::Result<u32>>,
) -> io::Result<bool> {
    if foreground()? != 0 {
        return Ok(true);
    }
    for flag in apps {
        if flag? != 0 {
            return Ok(true);
        }
    }
    // A launch may have started while enumerating a large library.
    Ok(foreground()? != 0)
}

pub(crate) fn busy() -> Result<bool, &'static str> {
    fn check() -> io::Result<bool> {
        let root = steam()?;
        let apps = root.open_subkey("Apps")?;
        let flags = apps.enum_keys().map(|name| {
            let app = apps.open_subkey(name?)?;
            running_flag(app.get_value("Running"))
        });
        activity(|| root.get_value("RunningAppID"), flags)
    }
    check().map_err(|_| {
        crate::tr!(
            "Не удалось проверить запущенные игры Steam. Смена аккаунта отменена.",
            "Couldn’t check for running Steam games. Account switch cancelled."
        )
    })
}

fn matches_game(id: u32, foreground: Option<u32>, running: Option<u32>) -> bool {
    id != 0 && (foreground == Some(id) || running.is_some_and(|flag| flag != 0))
}

// Cheap idle check. The download worker verifies the Steam session only
// when this AppID changes, never on every redraw.
pub(crate) fn running_app() -> u32 {
    steam()
        .and_then(|root| root.get_value("RunningAppID"))
        .unwrap_or_default()
}

pub(crate) fn launched(app_id: u32) -> bool {
    let Ok(root) = steam() else {
        return false;
    };
    let foreground = root.get_value("RunningAppID").ok();
    let running = root
        .open_subkey(format!(r"Apps\{app_id}"))
        .and_then(|app| app.get_value("Running"))
        .ok();
    matches_game(app_id, foreground, running)
}

fn steam_exe(name: &[u16]) -> bool {
    let expected = b"steam.exe";
    name.get(expected.len()) == Some(&0)
        && name
            .iter()
            .zip(expected)
            .all(|(&unit, byte)| u8::try_from(unit).is_ok_and(|c| c.eq_ignore_ascii_case(byte)))
}

pub(crate) fn client_running() -> Result<bool, &'static str> {
    let error = crate::tr!(
        "Не удалось проверить, работает ли клиент Steam. Повторите попытку.",
        "Couldn’t check whether Steam is running. Please try again."
    );
    // SAFETY: this snapshot is read-only. The entry is a zero-initializable plain C
    // structure with the required size, and we close the valid handle once after enumeration.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return Err(error);
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let result = if Process32FirstW(snapshot, &mut entry) == 0 {
            Err(error)
        } else {
            loop {
                if steam_exe(&entry.szExeFile) {
                    break Ok(true);
                }
                if Process32NextW(snapshot, &mut entry) == 0 {
                    break if GetLastError() == ERROR_NO_MORE_FILES {
                        Ok(false)
                    } else {
                        Err(error)
                    };
                }
            }
        };
        CloseHandle(snapshot);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_background_apps_and_launch_during_enumeration() {
        assert!(!activity(|| Ok(0), [Ok(0), Ok(0)]).unwrap());
        assert!(activity(|| Ok(570), []).unwrap());
        assert!(activity(|| Ok(0), [Ok(0), Ok(1)]).unwrap());
        let mut ids = [0, 570].into_iter();
        assert!(activity(|| Ok(ids.next().unwrap()), [Ok(0)]).unwrap());
    }

    #[test]
    fn only_a_missing_individual_flag_is_optional() {
        use io::ErrorKind::{InvalidData, NotFound, PermissionDenied};
        assert_eq!(running_flag(Err(NotFound.into())).unwrap(), 0);
        assert!(activity(|| Err(NotFound.into()), []).is_err());
        assert!(activity(|| Ok(0), [Err(NotFound.into())]).is_err());
        for kind in [PermissionDenied, InvalidData] {
            assert!(activity(|| Ok(0), [running_flag(Err(kind.into()))]).is_err());
        }
    }

    #[test]
    fn only_the_requested_game_counts_as_launched() {
        assert!(matches_game(570, Some(570), None));
        assert!(matches_game(570, Some(730), Some(1)));
        assert!(!matches_game(570, Some(730), Some(0)));
        assert!(!matches_game(570, None, None));
        assert!(!matches_game(0, Some(0), Some(1)));
    }

    #[test]
    fn exact_client_process_name() {
        let matches = |s: &str| steam_exe(&s.encode_utf16().collect::<Vec<_>>());
        assert!(matches("StEaM.ExE\0"));
        assert!(!matches("steam.exe"));
        assert!(!matches("steam.exe.bak\0"));
        assert!(!matches("steamwebhelper.exe\0"));
        assert!(!matches("steamservice.exe\0"));
    }
}
