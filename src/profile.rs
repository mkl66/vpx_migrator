//! Profiles: each has its own set of paths and switches, so that several collections (EM, SS, Original ...) need no
//! new setup when changing between them. They are kept in the settings file as
//! `profile=<number>` (the one in use) and `profile.<number>.<key>=...`.
//! The paths and switches of the profile in use are also there without a prefix, as before there were profiles.

use crate::plan::Options;
use std::path::Path;

/// The paths of a profile, in the order of the setup window: their names in the settings file
pub const KEYS: [&str; 9] = ["source", "target", "vpx_exe", "popper_db", "media", "pinmame", "pupvideos", "vpin_studio", "vpmu_roms"];

pub type Paths = [String; KEYS.len()];

/// What belongs to a profile
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Settings {
    pub paths: Paths,
    /// The switches: what is migrated
    pub opts: Options,
}

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Profile {
    pub name: String,
    pub settings: Settings,
}

/// All profiles; there is always one
pub struct Profiles {
    pub list: Vec<Profile>,
    pub active: usize,
}

impl Profiles {
    /// Reads the profiles from the text of the settings file; 'current' is what is there without a prefix, which counts
    /// for the profile in use. A switch that a profile does not have yet is as in 'current'
    pub fn read(text: &str, current: Settings) -> Self {
        let mut list: Vec<(usize, Profile)> = Vec::new();
        let mut active = 0;
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            if k == "profile" {
                active = v.trim().parse().unwrap_or(0);
            }
            let Some((number, key)) = k.strip_prefix("profile.").and_then(|k| k.split_once('.')) else { continue };
            let Ok(number) = number.parse::<usize>() else { continue };
            let at = list.iter().position(|(n, _)| *n == number).unwrap_or_else(|| {
                list.push((number, Profile { name: String::new(), settings: Settings { paths: Paths::default(), opts: current.opts.clone() } }));
                list.len() - 1
            });
            let p = &mut list[at].1;
            if key == "name" {
                p.name = v.trim().into();
            } else if let Some(i) = KEYS.iter().position(|k| *k == key) {
                p.settings.paths[i] = v.into();
            } else if let Some((_, on)) = p.settings.opts.fields().into_iter().find(|(k, _)| *k == key) {
                *on = v.trim() == "1";
            }
        }
        list.sort_by_key(|(n, _)| *n);
        let active = list.iter().position(|(n, _)| *n == active).unwrap_or(0);
        let mut list: Vec<Profile> = list.into_iter().map(|(_, p)| p).collect();
        if list.is_empty() {
            // settings without profiles: "SS" for D:\Tables\SS
            let name = Path::new(current.paths[0].trim()).file_name().map(|n| n.to_string_lossy().into_owned());
            list.push(Profile { name: name.unwrap_or_else(|| "Standard".into()), settings: Settings::default() });
        }
        list[active].settings = current;
        Self { list, active }
    }

    /// The lines for the settings file
    pub fn text(&self, current: &Settings) -> String {
        let mut text = format!("profile={}\n", self.active);
        for (i, p) in self.list.iter().enumerate() {
            text += &format!("profile.{i}.name={}\n", p.name.trim());
            let settings = if i == self.active { current } else { &p.settings };
            for (k, v) in KEYS.iter().zip(&settings.paths) {
                text += &format!("profile.{i}.{k}={}\n", v.trim());
            }
            for (k, v) in settings.opts.clone().fields() {
                text += &format!("profile.{i}.{k}={}\n", if *v { 1 } else { 0 });
            }
        }
        text
    }

    /// The name to show; a profile whose name was deleted gets its number
    pub fn name(&self, i: usize) -> String {
        match self.list.get(i).map(|p| p.name.trim()).filter(|n| !n.is_empty()) {
            Some(n) => n.to_string(),
            None => trf!("Profile {}", "Profil {}", i + 1),
        }
    }

    /// Changes to profile 'i': notes the settings of the one in use and returns those of the new one
    pub fn switch(&mut self, i: usize, current: Settings) -> Settings {
        self.list[self.active].settings = current;
        self.active = i.min(self.list.len() - 1);
        self.list[self.active].settings.clone()
    }

    /// Adds a copy of the profile in use and changes to it: collections usually share most paths
    pub fn add(&mut self, current: Settings) {
        self.list[self.active].settings = current.clone();
        let base = self.name(self.active);
        let name = (2..).map(|n| format!("{base} {n}")).find(|n| self.list.iter().all(|p| p.name != *n)).unwrap_or(base);
        self.list.push(Profile { name, settings: current });
        self.active = self.list.len() - 1;
    }

    /// Removes the profile in use (not the last one) and returns the settings of the one before it
    pub fn remove(&mut self) -> Option<Settings> {
        if self.list.len() < 2 {
            return None;
        }
        self.list.remove(self.active);
        self.active = self.active.saturating_sub(1);
        Some(self.list[self.active].settings.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(source: &str, rom: bool) -> Settings {
        let mut s = Settings::default();
        s.paths[0] = source.into();
        s.paths[4] = format!("media of {source}");
        s.opts.rom = rom;
        s
    }

    #[test]
    fn profiles() {
        // settings of an older version
        let mut p = Profiles::read("source=a/SS\ntheme=dark\n", set("a/SS", true));
        assert_eq!((p.list.len(), p.name(0).as_str()), (1, "SS"));
        assert_eq!(p.list[0].settings, set("a/SS", true));
        assert_eq!(Profiles::read("", Settings::default()).name(0), "Standard");
        assert!(p.remove().is_none());

        // a new one starts as a copy, then goes its own way: no ROMs for the EM tables
        p.add(set("a/SS", true));
        assert_eq!((p.active, p.name(1).as_str()), (1, "SS 2"));
        p.list[1].name = "EM = old".into();
        assert_eq!(p.switch(0, set("a/EM", false)), set("a/SS", true));
        assert_eq!(p.switch(1, set("a/SS new", true)), set("a/EM", false));

        // and back from the file; what has no prefix wins for the one in use
        let text = p.text(&set("a/EM", false));
        let q = Profiles::read(&text, set("a/EM by hand", false));
        assert_eq!((q.active, q.name(0).as_str(), q.name(1).as_str()), (1, "SS", "EM = old"));
        assert_eq!((&q.list[0].settings, &q.list[1].settings), (&set("a/SS new", true), &set("a/EM by hand", false)));
        assert_eq!(p.remove(), Some(set("a/SS new", true)));
        assert_eq!((p.list.len(), p.active), (1, 0));
        // a number that is not there
        assert_eq!(Profiles::read("profile=7\nprofile.3.name=x\n", set("b", true)).active, 0);
        // profiles without switches take the current ones
        let q = Profiles::read("profile=0\nprofile.0.name=x\nprofile.1.name=y\nprofile.1.opt_ini=0\n", set("b", false));
        assert_eq!((q.list[1].settings.opts.rom, q.list[1].settings.opts.ini, q.list[1].settings.opts.b2s), (false, false, true));
    }
}
