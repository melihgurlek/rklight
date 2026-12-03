//! Profiles, effect names and the first-run backup, in
//! ~/.config/rklight/config.toml (%APPDATA%\rklight on Windows).

use std::{collections::BTreeMap, fs, path::PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::device::Lighting;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Config {
    /// What the keyboard held the first time rklight saw it.
    pub original: Option<Lighting>,
    #[serde(default)]
    pub profiles: BTreeMap<String, Lighting>,
    /// Effect number -> user's name for it. RK's effect order is unknown.
    #[serde(default)]
    pub effect_names: BTreeMap<u8, String>,
    /// Effect number -> whether it shows the colour setting (from `rklight catalogue`).
    #[serde(default)]
    pub effect_follows_colour: BTreeMap<u8, bool>,
    /// Effect number -> what it looks like: static, breathing, wave, ripple, reactive, other.
    #[serde(default)]
    pub effect_kind: BTreeMap<u8, String>,
}

fn path() -> Result<PathBuf> {
    let dirs = directories::ProjectDirs::from("", "", "rklight")
        .context("no home directory to keep the config in")?;
    Ok(dirs.config_dir().join("config.toml"))
}

impl Config {
    pub fn load() -> Result<Self> {
        let p = path()?;
        match fs::read_to_string(&p) {
            Ok(s) => toml::from_str(&s).with_context(|| format!("bad config at {}", p.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e).with_context(|| format!("reading {}", p.display())),
        }
    }

    pub fn save(&self) -> Result<()> {
        let p = path()?;
        fs::create_dir_all(p.parent().unwrap())?;
        let tmp = p.with_extension("toml.tmp");
        fs::write(&tmp, toml::to_string_pretty(self)?)?;
        fs::rename(&tmp, &p).with_context(|| format!("writing {}", p.display()))
    }

    /// Stores `current` as the original settings if none are stored yet.
    /// Returns true when it did.
    pub fn backup_once(&mut self, current: Lighting) -> Result<bool> {
        if self.original.is_some() {
            return Ok(false);
        }
        self.original = Some(current);
        self.save()?;
        Ok(true)
    }

    pub fn effect_label(&self, n: u8) -> String {
        match self.effect_names.get(&n) {
            Some(name) => format!("{n} · {name}"),
            None => format!("Effect {n}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effect_tables_round_trip_through_toml() {
        let mut c = Config::default();
        c.effect_names.insert(1, "Solid".into());
        c.effect_follows_colour.insert(13, false);
        c.effect_kind.insert(2, "breathing".into());
        let text = toml::to_string_pretty(&c).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back.effect_names.get(&1).map(String::as_str), Some("Solid"));
        assert_eq!(back.effect_follows_colour.get(&13), Some(&false));
        assert_eq!(back.effect_kind.get(&2).map(String::as_str), Some("breathing"));
    }
}
