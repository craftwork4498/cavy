//! Settings from `cavy.toml` in the current folder, and from the person's own file.

use std::path::{Path, PathBuf};

use cavy_core::spell::ENGLISH;
use serde::Deserialize;

use crate::BYTE_ORDER_MARK;

const NAME: &str = "cavy.toml";

/// Unknown names are errors, as they are most likely misspelt.
#[derive(Debug, Default, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default)]
    pub check: Check,
}

#[derive(Debug, Default, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Check {
    /// Words to accept, whatever their capitals.
    #[serde(default)]
    pub words: Vec<String>,
    /// Which English to expect.
    pub english: Option<String>,
    /// Rules or kinds of problem to leave out.
    #[serde(default)]
    pub ignore: Vec<String>,
}

impl Config {
    /// Read the file given, or else both of the usual ones that exist.
    pub fn load(given: Option<&Path>) -> Result<Config, String> {
        if let Some(path) = given {
            return Config::read(path)?.ok_or_else(|| format!("couldn't find {}", path.display()));
        }
        let own = match own_folder(|name| std::env::var_os(name).map(PathBuf::from)) {
            Some(folder) => Config::read(&folder.join("cavy").join("config.toml"))?.unwrap_or_default(),
            None => Config::default(),
        };
        Ok(own.with(Config::read(Path::new(NAME))?.unwrap_or_default()))
    }

    fn read(path: &Path) -> Result<Option<Config>, String> {
        let text = match std::fs::read_to_string(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            text => text.map_err(|e| format!("couldn't read {}: {e}", path.display()))?,
        };
        let config: Config = toml::from_str(text.trim_start_matches(BYTE_ORDER_MARK))
            .map_err(|e| format!("in {}: {}", path.display(), e.to_string().trim_end()))?;
        if let Some(english) = config.check.english.as_deref().filter(|e| !ENGLISH.contains(e)) {
            let known = ENGLISH.join(", ");
            return Err(format!("in {}: english is \"{english}\", but can only be one of {known}", path.display()));
        }
        Ok(Some(config))
    }

    /// Add the settings of a nearer file: lists add up, and otherwise it wins.
    fn with(mut self, nearer: Config) -> Config {
        self.check.words.extend(nearer.check.words);
        self.check.ignore.extend(nearer.check.ignore);
        self.check.english = nearer.check.english.or(self.check.english);
        self
    }
}

/// The folder for a person's settings. On a Mac too this is `~/.config`, where people look
/// for those of commands.
fn own_folder(var: impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    // The standard says to ignore relative ones.
    let set = |name| var(name).filter(|p: &PathBuf| p.is_absolute());
    set("XDG_CONFIG_HOME")
        .or_else(|| if cfg!(windows) { set("APPDATA") } else { None })
        .or_else(|| Some(set("HOME")?.join(".config")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(unix)]
    fn finds_the_persons_folder() {
        let with = |vars: &[(&str, &str)]| {
            own_folder(|name| vars.iter().find(|(n, _)| *n == name).map(|(_, v)| PathBuf::from(v)))
        };
        assert_eq!(with(&[("HOME", "/h")]), Some("/h/.config".into()));
        assert_eq!(with(&[("HOME", "/h"), ("XDG_CONFIG_HOME", "/x")]), Some("/x".into()));
        assert_eq!(with(&[("HOME", "/h"), ("XDG_CONFIG_HOME", "x")]), Some("/h/.config".into()));
        assert_eq!(with(&[]), None);
    }
}
