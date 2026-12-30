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
    Small,
    #[default]
    Normal,
    Large,
}

#[derive(Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub language: crate::i18n::Language,
    pub welcome_done: bool,
    pub auto_updates: bool,
    pub last_update_check: u64,
    pub appearance: Appearance,
    pub typeface: Typeface,
    pub density: Density,
    pub sidebar: bool,
    pub steam_tray: bool,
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
            language: crate::i18n::Language::default(),
            // Existing settings were written before the first-run guide.
            welcome_done: true,
            auto_updates: false,
            last_update_check: 0,
            appearance: Appearance::default(),
            typeface: Typeface::default(),
            density: Density::default(),
            sidebar: true,
            steam_tray: true,
            local_only: false,
            _legacy_minimize_tray: false,
            close_to_tray: true,
            minimize_after_game: true,
            quick_storage: true,
            list: false,
            cover_size: CoverSize::default(),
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
                if prefs.resume > 2 {
                    prefs.resume = 1
                }
                prefs
                    .aliases
                    .retain(|_, name| !name.trim().is_empty() && name.chars().count() <= 32);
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
        hidden || aliased || before != self.preferred.len()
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
        assert!(!fresh.welcome_done && !fresh.auto_updates);
        let old: Settings = serde_json::from_str(r#"{"sidebar":false}"#).unwrap();
        assert!(old.welcome_done && !old.auto_updates && !old.sidebar);
        assert_eq!(old.language, crate::i18n::Language::Russian);
        fresh.welcome_done = true;
        fresh.language = crate::i18n::Language::English;
        fresh.auto_updates = true;
        fresh.last_update_check = 123;
        fresh.save(&path).unwrap();
        let restored = Settings::load(&path).unwrap();
        assert!(restored.welcome_done && restored.auto_updates);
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
