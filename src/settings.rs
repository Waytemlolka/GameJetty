use crate::steam::Profile;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
pub enum Appearance {
    #[default]
    Dark,
    Oled,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
pub enum Typeface {
    #[default]
    Geist,
    Inter,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
pub enum Density {
    #[default]
    Compact,
    Standard,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
pub enum CoverSize {
    Tiny,
    Small,
    #[default]
    Normal,
    Large,
    Huge,
}
impl CoverSize {
    pub fn choices() -> [(&'static str, Self); 5] {
        [
            (crate::tr!("Мини", "Tiny"), Self::Tiny),
            (crate::tr!("Маленькие", "Small"), Self::Small),
            (crate::tr!("Обычные", "Medium"), Self::Normal),
            (crate::tr!("Крупные", "Large"), Self::Large),
            (crate::tr!("Максимум", "Extra large"), Self::Huge),
        ]
    }
    pub fn index(self) -> usize {
        Self::choices()
            .iter()
            .position(|&(_, v)| v == self)
            .unwrap_or(2)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Home {
    #[default]
    All,
    Installed,
    Missing,
    Starred,
    Last,
    Account(u64),
    Collection(String),
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum AccountMode {
    #[default]
    Remember,
    Active,
    Owned,
    Ask,
}
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Animation {
    #[default]
    System,
    On,
    Off,
}
impl Animation {
    pub(crate) fn enabled(self) -> bool {
        match self {
            Self::System => crate::motion::system_animations(),
            Self::Off => false,
            Self::On => true,
        }
    }
}
#[derive(Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub animation: Animation,
    pub home: Home,
    pub last_page: Home,
    pub language: crate::i18n::Language,
    pub welcome_done: bool,
    pub auto_updates: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub auto_import: bool,
    pub last_update_check: u64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) history: Vec<crate::history::Launch>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(crate) pause_history: bool,
    pub appearance: Appearance,
    pub typeface: Typeface,
    pub density: Density,
    pub sidebar: bool,
    pub sidebar_items: [bool; 3],
    pub context_menus: bool,
    pub avatars: bool,
    pub private: bool,
    pub keys: crate::shortcuts::Bindings,
    pub account_mode: AccountMode,
    pub steam_tray: bool,
    pub tray_rules: [bool; 8],
    pub local_only: bool,
    // Older versions used the minus button for the tray. Its preference
    // must not change the new X button or stop older settings from loading.
    #[serde(rename = "minimize_tray", skip_serializing)]
    _legacy_minimize_tray: bool,
    pub close_to_tray: bool,
    #[serde(alias = "game_tray")]
    pub minimize_after_game: bool,
    pub quick_storage: bool,
    pub list: bool,
    pub cover_size: CoverSize,
    pub show_scale: bool,
    pub resume: usize,
    pub enabled: [bool; 3],
    pub folded: [bool; 3],
    pub alphabetical: bool,
    pub hidden: BTreeSet<u64>,
    pub aliases: BTreeMap<u64, String>,
    // AppID -> SteamID64. Both game and account positions change on refresh.
    pub preferred: BTreeMap<u32, u64>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            home: Home::All,
            last_page: Home::All,
            language: crate::i18n::Language::default(),
            // Existing settings were written before the first-run guide.
            welcome_done: true,
            auto_updates: false,
            auto_import: false,
            last_update_check: 0,
            history: vec![],
            pause_history: false,
            appearance: Appearance::default(),
            animation: Animation::default(),
            typeface: Typeface::default(),
            density: Density::default(),
            sidebar: true,
            sidebar_items: [true; 3],
            context_menus: true,
            avatars: true,
            private: false,
            keys: Default::default(),
            account_mode: AccountMode::default(),
            steam_tray: true,
            tray_rules: [true; 8],
            local_only: false,
            _legacy_minimize_tray: false,
            close_to_tray: true,
            minimize_after_game: true,
            quick_storage: true,
            list: false,
            cover_size: CoverSize::default(),
            show_scale: true,
            resume: 1,
            enabled: [true; 3],
            folded: [false; 3],
            alphabetical: false,
            hidden: BTreeSet::new(),
            aliases: BTreeMap::new(),
            preferred: BTreeMap::new(),
        }
    }
}
pub fn location() -> Option<PathBuf> {
    let base = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    crate::storage::local_volume(&base).then(|| base.join("GameJetty/settings.json"))
}
impl Settings {
    pub fn load(path: &Path) -> io::Result<Self> {
        match crate::storage::read(path) {
            Ok(bytes) => {
                let mut prefs: Self = serde_json::from_slice(&bytes)?;
                prefs.keys.sanitize();
                prefs.history.truncate(crate::history::LIMIT);
                if prefs.resume > 2 {
                    prefs.resume = 1
                }
                prefs.aliases.retain(|_, name| {
                    !name.trim().is_empty()
                        && name.chars().count() <= 32
                        && name.chars().all(crate::i18n::label_char)
                });
                Ok(prefs)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self {
                welcome_done: false,
                language: crate::i18n::Language::system(),
                ..Self::default()
            }),
            Err(e) => Err(e),
        }
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        crate::storage::save(path, self)
    }
    pub fn name<'a>(&'a self, p: &'a Profile) -> &'a str {
        self.aliases.get(&p.id).unwrap_or(&p.name)
    }
    pub fn rename(&mut self, profile: &Profile, value: &str) {
        let value = value.trim();
        if !value.chars().all(crate::i18n::label_char) {
            return;
        }
        if value.is_empty() || value == profile.name {
            self.aliases.remove(&profile.id);
        } else {
            self.aliases
                .insert(profile.id, value.chars().take(32).collect());
        }
    }
    pub(crate) fn forget(&mut self, id: u64) -> bool {
        let aliased = self.aliases.remove(&id).is_some();
        let hidden = self.hidden.remove(&id);
        let before = self.preferred.len();
        self.preferred.retain(|_, user| *user != id);
        let launches = self.history.len();
        self.history.retain(|entry| entry.user != Some(id));
        let mut changed =
            hidden || aliased || before != self.preferred.len() || launches != self.history.len();
        for page in [&mut self.home, &mut self.last_page] {
            if *page == Home::Account(id) {
                *page = Home::All;
                changed = true
            }
        }
        changed
    }
    pub fn toggle(&mut self, id: u64) {
        if !self.hidden.remove(&id) {
            self.hidden.insert(id);
        }
    }
    pub fn visible<'a>(&'a self, profiles: &'a [Profile]) -> impl Iterator<Item = &'a Profile> {
        profiles.iter().filter(|p| !self.hidden.contains(&p.id))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HideSteam {
    Open,
    Login,
    Switch,
    Launch,
    Exit,
    Install,
    Uninstall,
    Sync,
}
impl HideSteam {
    pub const ALL: [Self; 8] = [
        Self::Open,
        Self::Login,
        Self::Switch,
        Self::Launch,
        Self::Exit,
        Self::Install,
        Self::Uninstall,
        Self::Sync,
    ];
    pub fn title(self) -> &'static str {
        match self {
            Self::Open => crate::tr!("При открытии GameJetty", "On GameJetty startup"),
            Self::Login => crate::tr!("При входе в Windows", "At Windows sign-in"),
            Self::Switch => crate::tr!("Смена аккаунта", "Account switch"),
            Self::Launch => crate::tr!("Запуск игры", "Game launch"),
            Self::Exit => crate::tr!("Выход из игры", "Game exit"),
            Self::Install => crate::tr!("Установка", "Installation"),
            Self::Uninstall => crate::tr!("Удаление", "Uninstallation"),
            Self::Sync => crate::tr!("Обновление игр", "Game import"),
        }
    }
}
impl Settings {
    pub fn hides(&self, event: HideSteam) -> bool {
        self.steam_tray && self.tray_rules[event as usize]
    }
    pub fn toggle_rule(&mut self, event: HideSteam) {
        if !self.steam_tray {
            self.tray_rules.fill(false)
        }
        let rule = &mut self.tray_rules[event as usize];
        *rule = !*rule;
        self.steam_tray = self.tray_rules.contains(&true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn welcome_is_first_run_only_and_update_checks_are_opt_in() {
        let path =
            std::env::temp_dir().join(format!("gj-new-settings-{}.json", std::process::id()));
        assert!(!path.exists());
        let mut fresh = Settings::load(&path).unwrap();
        assert!(!fresh.welcome_done && !fresh.auto_updates && !fresh.auto_import);
        let old: Settings = serde_json::from_str(r#"{"sidebar":false}"#).unwrap();
        assert!(old.welcome_done && !old.auto_updates && !old.sidebar && !old.auto_import);
        fresh.auto_import = true;
        assert_eq!(old.language, crate::i18n::Language::Russian);
        fresh.welcome_done = true;
        fresh.language = crate::i18n::Language::English;
        fresh.auto_updates = true;
        fresh.last_update_check = 123;
        fresh.save(&path).unwrap();
        let restored = Settings::load(&path).unwrap();
        assert!(restored.welcome_done && restored.auto_updates && restored.auto_import);
        assert_eq!(restored.language, crate::i18n::Language::English);
        assert_eq!(restored.last_update_check, 123);
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn existing_settings_keep_layout_and_gain_appearance_defaults() {
        let prefs: Settings = serde_json::from_str(
            r#"{"list":true,"cover_size":"Large","enabled":[false,true,true],"resume":2}"#,
        )
        .unwrap();
        assert!(prefs.list && !prefs.enabled[0] && prefs.resume == 2);
        assert_eq!(prefs.cover_size, CoverSize::Large);
        assert_eq!(prefs.appearance, Appearance::Dark);
        assert_eq!(prefs.typeface, Typeface::Geist);
        assert_eq!(prefs.density, Density::Compact);
        assert!(prefs.sidebar);
        assert!(prefs.steam_tray);
        assert!(prefs.minimize_after_game);
        assert!(prefs.close_to_tray);
        assert!(prefs.quick_storage);
        assert!(prefs.preferred.is_empty());
    }

    #[test]
    fn preferences_survive_restart_and_follow_ids() {
        let folder = std::env::temp_dir().join(format!("gj-prefs-{}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        let path = folder.join("settings.json");
        let p = [
            Profile {
                id: 1,
                name: "Игрок".into(),
            },
            Profile {
                id: 2,
                name: "Игрок".into(),
            },
        ];
        let mut prefs = Settings::load(&path).unwrap();
        prefs.appearance = Appearance::Oled;
        prefs.typeface = Typeface::Inter;
        prefs.density = Density::Standard;
        prefs.sidebar = false;
        prefs.steam_tray = false;
        prefs.minimize_after_game = false;
        prefs.close_to_tray = false;
        prefs.quick_storage = false;
        prefs.preferred.insert(570, 76_561_198_000_000_001);
        prefs.toggle(1);
        prefs.rename(&p[0], "  Главный 🎮  ");
        prefs.list = true;
        prefs.cover_size = CoverSize::Small;
        prefs.folded[1] = true;
        prefs.resume = 0;
        prefs.save(&path).unwrap();
        let mut restored = Settings::load(&path).unwrap();
        assert_eq!(restored.appearance, Appearance::Oled);
        assert_eq!(restored.typeface, Typeface::Inter);
        assert_eq!(restored.density, Density::Standard);
        assert!(!restored.sidebar);
        assert!(!restored.steam_tray);
        assert!(!restored.minimize_after_game && !restored.close_to_tray);
        assert!(!restored.quick_storage);
        assert_eq!(restored.preferred[&570], 76_561_198_000_000_001);
        assert_eq!(restored.visible(&p).map(|p| p.id).collect::<Vec<_>>(), [2]);
        assert!(restored.list && restored.folded[1] && restored.resume == 0);
        assert_eq!(restored.cover_size, CoverSize::Small);
        restored.toggle(1);
        assert_eq!(restored.visible(&p).count(), 2);
        assert_eq!(restored.name(&p[0]), "Главный 🎮");
        assert_eq!(restored.name(&p[1]), "Игрок");
        restored.rename(&p[0], "");
        restored.save(&path).unwrap();
        assert_eq!(Settings::load(&path).unwrap().name(&p[0]), "Игрок");
        fs::write(&path, "bad-json").unwrap();
        assert!(Settings::load(&path).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "bad-json");
        fs::remove_file(path).unwrap();
        fs::remove_dir(folder).unwrap();
    }
}

#[cfg(test)]
mod tray_rule_tests {
    use super::*;
    #[test]
    fn legacy_off_stays_off_and_each_tray_rule_is_independent() {
        let mut p: Settings = serde_json::from_str(r#"{"steam_tray":false}"#).unwrap();
        assert!(HideSteam::ALL.into_iter().all(|e| !p.hides(e)));
        p.toggle_rule(HideSteam::Launch);
        for e in HideSteam::ALL {
            assert_eq!(p.hides(e), e == HideSteam::Launch);
        }
        p.toggle_rule(HideSteam::Login);
        p.toggle_rule(HideSteam::Launch);
        assert!(!p.hides(HideSteam::Launch));
        assert!(p.hides(HideSteam::Login));
        assert!(!p.hides(HideSteam::Open));
        let json = serde_json::to_string(&p).unwrap();
        let restored: Settings = serde_json::from_str(&json).unwrap();
        assert!(restored.hides(HideSteam::Login));
        assert!(!restored.hides(HideSteam::Launch));
    }
}
#[test]
fn older_settings_follow_system_motion_until_the_user_overrides_it() {
    let mut prefs = serde_json::from_str::<Settings>(r#"{"avatars":false}"#).unwrap();
    assert_eq!(prefs.animation, Animation::System);
    for mode in [Animation::Off, Animation::On] {
        prefs.animation = mode;
        let copy: Settings = serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap();
        assert_eq!(copy.animation, mode);
        assert_eq!(copy.animation.enabled(), mode == Animation::On);
        assert!(!copy.avatars);
    }
}
