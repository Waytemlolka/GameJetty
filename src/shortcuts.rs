//! In-app shortcuts only. Physical keys make bindings independent of the current text layout.
use crate::{App, Msg, Panel, library::Filter, tr};
use iced::{
    Task,
    keyboard::{Modifiers, key::Code},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
pub(crate) enum Action {
    Find,
    Refresh,
    All,
    Installed,
    Favorites,
    Missing,
    Downloads,
    Settings,
    View,
    HideNames,
}
impl Action {
    pub const ALL: [Action; 10] = [
        Self::Find,
        Self::Refresh,
        Self::All,
        Self::Installed,
        Self::Favorites,
        Self::Missing,
        Self::Downloads,
        Self::Settings,
        Self::View,
        Self::HideNames,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Find => tr!("Найти игру", "Find a game"),
            Self::Refresh => tr!("Обновить библиотеку", "Refresh library"),
            Self::All => tr!("Все игры", "All games"),
            Self::Installed => tr!("Установлено", "Installed"),
            Self::Favorites => tr!("Избранное", "Favorites"),
            Self::Missing => tr!("Не установлено", "Not installed"),
            Self::Downloads => tr!("Загрузки", "Downloads"),
            Self::Settings => tr!("Настройки", "Settings"),
            Self::View => tr!("Сетка или список", "Switch between grid and list"),
            Self::HideNames => tr!("Режим приватности", "Privacy mode"),
        }
    }
    fn default_key(self) -> &'static str {
        match self {
            Self::Find => "Ctrl+K",
            Self::Refresh => "F5",
            Self::All => "Ctrl+1",
            Self::Installed => "Ctrl+2",
            Self::Favorites => "Ctrl+3",
            Self::Missing => "Ctrl+4",
            Self::Downloads => "Ctrl+D",
            Self::Settings => "Ctrl+,",
            Self::View => "Ctrl+L",
            Self::HideNames => "Ctrl+Shift+P",
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Failure {
    Reserved,
    Conflict(Action),
}
#[derive(Default, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct Bindings(BTreeMap<Action, String>);
impl Bindings {
    pub fn get(&self, act: Action) -> &str {
        self.0
            .get(&act)
            .map(String::as_str)
            .unwrap_or_else(|| act.default_key())
    }
    pub fn owner(&self, key: &str) -> Option<Action> {
        Action::ALL
            .into_iter()
            .find(|&action| !key.is_empty() && self.get(action) == key)
    }
    pub fn unbind(&mut self, act: Action) {
        self.0.insert(act, String::new());
    }
    pub fn sanitize(&mut self) {
        let mut used = BTreeSet::new();
        if Action::ALL.into_iter().any(|a| {
            let s = self.get(a);
            !s.is_empty() && (!valid(s) || !used.insert(s))
        }) {
            self.0.clear()
        }
    }
    fn assign(&mut self, act: Action, key: &str) -> Result<(), Failure> {
        if !key.is_empty() && !valid(key) {
            return Err(Failure::Reserved);
        }
        if let Some(other) = self.owner(key)
            && other != act
        {
            return Err(Failure::Conflict(other));
        }
        if key == act.default_key() {
            self.0.remove(&act);
        } else {
            self.0.insert(act, key.to_string());
        }
        Ok(())
    }
}
fn valid(key: &str) -> bool {
    if matches!(
        key,
        "F1" | "F2" | "F3" | "F4" | "F5" | "F6" | "F7" | "F8" | "F9" | "F11" | "F12"
    ) {
        return true;
    }
    let Some(rest) = key.strip_prefix("Ctrl+") else {
        return false;
    };
    let letter = rest.strip_prefix("Shift+").unwrap_or(rest);
    if !rest.starts_with("Shift+") && matches!(letter, "A" | "C" | "V" | "X" | "Y" | "Z") {
        return false;
    }
    letter.len() == 1
        && (letter.as_bytes()[0].is_ascii_uppercase()
            || letter.as_bytes()[0].is_ascii_digit()
            || letter == ",")
}
pub(crate) fn chord(key: Code, m: Modifiers) -> Option<String> {
    use Code::*;
    if m.logo() || m.alt() {
        return None;
    }
    let letter = match key {
        F1 | F2 | F3 | F4 | F5 | F6 | F7 | F8 | F9 | F11 | F12 if m.is_empty() => {
            return Some(format!("{key:?}"));
        }
        _ if !m.control() => return None,
        KeyA => "A",
        KeyB => "B",
        KeyC => "C",
        KeyD => "D",
        KeyE => "E",
        KeyF => "F",
        KeyG => "G",
        KeyH => "H",
        KeyI => "I",
        KeyJ => "J",
        KeyK => "K",
        KeyL => "L",
        KeyM => "M",
        KeyN => "N",
        KeyO => "O",
        KeyP => "P",
        KeyQ => "Q",
        KeyR => "R",
        KeyS => "S",
        KeyT => "T",
        KeyU => "U",
        KeyV => "V",
        KeyW => "W",
        KeyX => "X",
        KeyY => "Y",
        KeyZ => "Z",
        Digit0 => "0",
        Digit1 => "1",
        Digit2 => "2",
        Digit3 => "3",
        Digit4 => "4",
        Digit5 => "5",
        Digit6 => "6",
        Digit7 => "7",
        Digit8 => "8",
        Digit9 => "9",
        Comma => ",",
        _ => return None,
    };
    let prefix = if m.shift() { "Ctrl+Shift+" } else { "Ctrl+" };
    let key = format!("{prefix}{letter}");
    valid(&key).then_some(key)
}

impl App {
    pub(crate) fn shortcut(&mut self, key: String) -> Task<Msg> {
        if let Some(action) = self.capture.take()
            && self.panel == Panel::Keys
        {
            match self.prefs.keys.assign(action, &key) {
                Ok(()) => {
                    self.key_error = None;
                    self.save_preferences();
                }
                Err(e) => {
                    self.key_error = Some(e);
                    self.capture = Some(action);
                }
            }
            return Task::none();
        }
        let Some(act) = self.prefs.keys.owner(&key) else {
            return Task::none();
        };
        if self.panel != Panel::Closed {
            if act == Action::Refresh && matches!(self.panel, Panel::Welcome(crate::Step::Profiles))
            {
                return self.update(Msg::ShortcutRefresh);
            }
            return Task::none();
        }
        let action = match act {
            Action::Find => Msg::Focus,
            Action::Refresh => Msg::ShortcutRefresh,
            Action::Installed => Msg::Filter(Filter::Installed),
            Action::Favorites => Msg::Filter(Filter::Starred),
            Action::Missing => Msg::Filter(Filter::Missing),
            Action::All => Msg::Filter(Filter::All),
            Action::Downloads => Msg::Show(Panel::Downloads),
            Action::Settings => Msg::Show(Panel::Options),
            Action::View => Msg::Layout(!self.prefs.list),
            Action::HideNames => Msg::StreamPrivacy(!self.prefs.private),
        };
        self.update(action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{App, Msg, Panel, library::Filter};
    #[test]
    fn shortcut_defaults_and_conflicts_are_stable_across_layouts() {
        let mut bindings = Bindings::default();
        for action in Action::ALL {
            assert!(valid(action.default_key()));
            assert_eq!(bindings.owner(action.default_key()), Some(action));
        }
        let ctrl = Modifiers::CTRL;
        assert_eq!(chord(Code::KeyK, ctrl).as_deref(), Some("Ctrl+K"));
        assert_eq!(chord(Code::Comma, ctrl).as_deref(), Some("Ctrl+,"));
        assert_eq!(
            chord(Code::Digit3, ctrl | Modifiers::SHIFT).as_deref(),
            Some("Ctrl+Shift+3")
        );
        for code in [
            Code::KeyX,
            Code::KeyZ,
            Code::KeyV,
            Code::KeyC,
            Code::KeyA,
            Code::ArrowDown,
            Code::F10,
        ] {
            assert!(chord(code, ctrl).is_none());
        }
        assert!(chord(Code::KeyK, Modifiers::empty()).is_none());
        assert!(chord(Code::F4, Modifiers::ALT).is_none());
        assert!(chord(Code::F10, Modifiers::empty()).is_none());
        assert_eq!(
            bindings.assign(Action::Find, "Ctrl+D"),
            Err(Failure::Conflict(Action::Downloads))
        );
        assert_eq!(bindings.assign(Action::Find, "x"), Err(Failure::Reserved));
        assert_eq!(bindings.get(Action::Find), "Ctrl+K");
        bindings.assign(Action::Find, "Ctrl+J").unwrap();
        assert_eq!(bindings.owner("Ctrl+K"), None);
        let text = serde_json::to_string(&bindings).unwrap();
        let recovered: Bindings = serde_json::from_str(&text).unwrap();
        assert_eq!(recovered.get(Action::Find), "Ctrl+J");
        bindings.assign(Action::Find, "").unwrap();
        assert!(bindings.owner("").is_none());
    }
    #[test]
    fn invalid_or_duplicate_saved_shortcuts_restore_valid_defaults() {
        let mut keys = Bindings::default();
        keys.0.insert(Action::View, "Ctrl+1".into());
        keys.sanitize();
        assert_eq!(keys.get(Action::View), "Ctrl+L");
        keys.0.insert(Action::All, "Ctrl+Shift+F2".into());
        keys.sanitize();
        assert_eq!(keys.get(Action::All), "Ctrl+1");
        keys.unbind(Action::Find);
        keys.assign(Action::View, "Ctrl+K").unwrap();
        keys.sanitize();
        assert_eq!(keys.owner("Ctrl+K"), Some(Action::View));
    }

    #[test]
    fn shortcut_capture_never_launches_an_action_or_closes_unsaved_form() {
        let mut app = App::default();
        let _ = app.update(Msg::Show(Panel::Keys));
        let _ = app.update(Msg::Capture(Action::Favorites));
        let _ = app.update(Msg::Shortcut("Ctrl+J".into()));
        assert_eq!(app.db.filter, Filter::All);
        assert!(app.capture.is_none());
        let _ = app.update(Msg::Show(Panel::New(None)));
        app.draft = "new name".into();
        let _ = app.update(Msg::Shortcut("Ctrl+J".into()));
        assert_eq!(app.panel, Panel::New(None));
        assert_eq!(app.draft, "new name");
        let _ = app.update(Msg::Show(Panel::Closed));
        let _ = app.update(Msg::Shortcut("Ctrl+J".into()));
        assert_eq!(app.db.filter, Filter::Starred);
        let _ = app.update(Msg::Shortcut("Ctrl+1".into()));
        let _ = app.update(Msg::Show(Panel::Keys));
        let _ = app.update(Msg::Capture(Action::Find));
        let _ = app.update(Msg::Shortcut("Ctrl+J".into()));
        assert_eq!(app.key_error, Some(Failure::Conflict(Action::Favorites)));
        let _ = app.update(Msg::Escape);
        assert_eq!(app.panel, Panel::Keys);
        assert!(app.capture.is_none());
        let _ = app.update(Msg::ResetKeys);
        assert_eq!(app.prefs.keys.get(Action::Favorites), "Ctrl+3");
    }
}
