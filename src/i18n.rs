//! A single UI language is shared by the iced window, background jobs and native tray.
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    Russian,
    English,
}

impl Language {
    pub fn system() -> Self {
        // LANGID's low ten bits identify the primary UI language.
        if unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() } & 0x03ff == 0x19
        {
            Self::Russian
        } else {
            Self::English
        }
    }
}

#[cfg(not(test))]
static ENGLISH: AtomicBool = AtomicBool::new(false);

// Running tests can change the language independently.
#[cfg(test)]
thread_local! { static ENGLISH: AtomicBool = const { AtomicBool::new(false) }; }

pub fn select(language: Language) {
    let en = language == Language::English;
    #[cfg(not(test))]
    ENGLISH.store(en, Ordering::Relaxed);
    #[cfg(test)]
    ENGLISH.with(|flag| flag.store(en, Ordering::Relaxed));
}

pub fn english() -> bool {
    #[cfg(not(test))]
    {
        ENGLISH.load(Ordering::Relaxed)
    }
    #[cfg(test)]
    {
        ENGLISH.with(|flag| flag.load(Ordering::Relaxed))
    }
}

#[macro_export]
macro_rules! tr {
    ($ru:expr, $en:expr $(,)?) => {
        if $crate::i18n::english() { $en } else { $ru }
    };
}

#[macro_export]
macro_rules! tr_format {
    ($ru:literal, $en:literal $(, $($args:tt)*)?) => {
        $crate::tr!(format!($ru $(, $($args)*)?), format!($en $(, $($args)*)?))
    }
}
