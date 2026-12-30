//! Optional Windows sign-in setting. The default is off. Only an explicit
//! selection in General changes our own entry. Do not repair it on startup.
use std::{io, path::Path};
use winreg::{
    RegKey,
    enums::{HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE},
};

const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const ENTRY: &str = "GameJetty";

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Off,
    Window,
    Tray,
}
impl Mode {
    pub fn from_args() -> Self {
        if std::env::args_os().any(|a| a == "--login-tray") {
            Self::Tray
        } else if std::env::args_os().any(|a| a == "--login") {
            Self::Window
        } else {
            Self::Off
        }
    }
    fn line(self, exe: &Path) -> io::Result<Option<String>> {
        let flag = match self {
            Self::Off => return Ok(None),
            Self::Tray => "--login-tray",
            Self::Window => "--login",
        };
        let path = exe
            .to_str()
            .filter(|s| !s.contains(['"', '\n', '\r', '\0']))
            .ok_or_else(invalid)?;
        let line = format!(r#""{path}" {flag}"#);
        if !crate::storage::local_volume(exe) || line.encode_utf16().count() >= 260 {
            return Err(invalid());
        }
        Ok(Some(line))
    }
}
fn invalid() -> io::Error {
    io::ErrorKind::InvalidInput.into()
}
fn inspect(exe: &Path, line: Option<&str>) -> io::Result<Mode> {
    let Some(value) = line else {
        return Ok(Mode::Off);
    };
    for mode in [Mode::Window, Mode::Tray] {
        if mode
            .line(exe)?
            .is_some_and(|s| s.eq_ignore_ascii_case(value))
        {
            return Ok(mode);
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}
fn current(key: &RegKey, exe: &Path) -> io::Result<Mode> {
    let value: io::Result<String> = key.get_value(ENTRY);
    match value {
        Ok(line) => inspect(exe, Some(&line)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Mode::Off),
        Err(e) => Err(e),
    }
}
pub fn read() -> io::Result<Mode> {
    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(KEY, KEY_QUERY_VALUE)?;
    current(&key, &std::env::current_exe()?)
}
pub fn change(mode: Mode) -> io::Result<()> {
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(KEY, KEY_QUERY_VALUE | KEY_SET_VALUE)?;
    let exe = std::env::current_exe()?;
    if current(&key, &exe)? == mode {
        return Ok(());
    }
    match mode.line(&exe)? {
        Some(value) => key.set_value(ENTRY, &value),
        None => key.delete_value(ENTRY),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_matching_installation_can_manage_sign_in() {
        let path = Path::new(r"C:\Program Files\GameJetty\GameJetty.exe");
        for mode in [Mode::Window, Mode::Tray, Mode::Off] {
            let command = mode.line(path).unwrap();
            assert_eq!(inspect(path, command.as_deref()).unwrap(), mode);
            if let Some(s) = command {
                assert!(s.starts_with(r#""C:\Program Files\GameJetty\GameJetty.exe" "#));
                assert!(inspect(path, Some(&(s.clone() + " other"))).is_err());
                assert!(inspect(Path::new(r"C:\Old\GameJetty.exe"), Some(&s)).is_err());
            }
        }
        assert!(
            Mode::Tray
                .line(Path::new(r"\\server\GameJetty.exe"))
                .is_err()
        );
    }
}
