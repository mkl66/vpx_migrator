//! The language of the user interface: English or German, switched at the top right.
//! One setting for the whole program (also the background threads use it for their messages).
//!
//! `tr!("English", "Deutsch")` gives the text of the current language (&'static str),
//! `trf!("{n} tables", "{n} Tische")` formats it (String), with the same arguments in both.

use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    English,
    German,
}

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Lang::English => "en",
            Lang::German => "de",
        }
    }

    pub fn from_code(code: &str) -> Option<Lang> {
        match code.trim().to_lowercase().as_str() {
            "en" => Some(Lang::English),
            "de" => Some(Lang::German),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Lang::English => "English",
            Lang::German => "Deutsch",
        }
    }

    /// The language of the system: German for a German system, else English
    pub fn system() -> Lang {
        let german = |s: &str| s.to_lowercase().starts_with("de");
        for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Ok(v) = std::env::var(var) {
                if !v.is_empty() {
                    return if german(&v) { Lang::German } else { Lang::English };
                }
            }
        }
        #[cfg(windows)]
        {
            if windows_ui_is_german() {
                return Lang::German;
            }
        }
        Lang::English
    }
}

#[cfg(windows)]
fn windows_ui_is_german() -> bool {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    // the primary language id: LANG_GERMAN = 0x07
    (unsafe { GetUserDefaultUILanguage() } & 0x3ff) == 0x07
}

/// German is the default, as the tests check the German texts
static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn set(lang: Lang) {
    ENGLISH.store(lang == Lang::English, Ordering::Relaxed);
}

pub fn get() -> Lang {
    if ENGLISH.load(Ordering::Relaxed) { Lang::English } else { Lang::German }
}

pub fn german() -> bool {
    get() == Lang::German
}

/// The text in the current language
macro_rules! tr {
    ($en:literal, $de:literal $(,)?) => {
        if $crate::lang::german() { $de } else { $en }
    };
}

/// The formatted text in the current language
macro_rules! trf {
    ($en:literal, $de:literal $(, $arg:expr)* $(,)?) => {
        if $crate::lang::german() { format!($de $(, $arg)*) } else { format!($en $(, $arg)*) }
    };
}
