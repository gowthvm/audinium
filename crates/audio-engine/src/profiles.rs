//! Named profiles stored as human-readable JSON in `<config>/profiles/`.
//!
//! Each profile is also mirrored into `config.json` so the whole configuration
//! round-trips through export/import. The per-profile files are the readable
//! copies the prompt asks for.

use std::path::Path;

use crate::config::{AppConfig, Profile};
use crate::error::{Error, Result};
use crate::journal::atomic_write;

fn validate_name(name: &str) -> Result<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(Error::Config("profile name cannot be empty".into()));
    }
    if trimmed.len() > 64 {
        return Err(Error::Config("profile name is too long (max 64)".into()));
    }
    if trimmed.chars().any(|c| {
        c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
    }) {
        return Err(Error::Config(format!(
            "profile name '{trimmed}' contains characters that are not allowed"
        )));
    }
    Ok(trimmed.to_string())
}

fn profile_file(dir: &Path, name: &str) -> std::path::PathBuf {
    dir.join("profiles").join(format!("{name}.json"))
}

fn write_profile_file(dir: &Path, name: &str, profile: &Profile) -> Result<()> {
    let path = profile_file(dir, name);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(profile)
        .map_err(|e| Error::Config(format!("cannot serialize profile: {e}")))?;
    atomic_write(&path, json.as_bytes())
}

fn remove_profile_file(dir: &Path, name: &str) -> Result<()> {
    let path = profile_file(dir, name);
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(Error::Io(error)),
    }
}

/// Create a new profile. Errors when the name already exists.
pub fn create(dir: &Path, name: &str) -> Result<AppConfig> {
    let name = validate_name(name)?;
    let mut config = AppConfig::load(dir)?;
    if config.profiles.contains_key(&name) {
        return Err(Error::Config(format!("profile '{name}' already exists")));
    }
    config.profiles.insert(name.clone(), Profile::default());
    config.validate()?;
    write_profile_file(dir, &name, &config.profiles[&name])?;
    config.save(dir)?;
    Ok(config)
}

/// Rename a profile. Errors when the new name exists or the old one does not.
pub fn rename(dir: &Path, old: &str, new: &str) -> Result<AppConfig> {
    let old = old.trim();
    let new = validate_name(new)?;
    let mut config = AppConfig::load(dir)?;
    if !config.profiles.contains_key(old) {
        return Err(Error::Config(format!("profile '{old}' does not exist")));
    }
    if config.profiles.contains_key(&new) {
        return Err(Error::Config(format!("profile '{new}' already exists")));
    }
    let profile = config
        .profiles
        .remove(old)
        .ok_or_else(|| Error::Config(format!("profile '{old}' does not exist")))?;
    config.profiles.insert(new.clone(), profile);
    if config.active_profile.as_deref() == Some(old) {
        config.active_profile = Some(new.clone());
    }
    for schedule in &mut config.schedules {
        if schedule.profile == old {
            schedule.profile = new.clone();
        }
    }
    for switch in &mut config.auto_switches {
        if switch.profile == old {
            switch.profile = new.clone();
        }
    }
    config.validate()?;
    remove_profile_file(dir, old)?;
    write_profile_file(dir, &new, &config.profiles[&new])?;
    config.save(dir)?;
    Ok(config)
}

/// Duplicate a profile under a new name.
pub fn duplicate(dir: &Path, source: &str, target: &str) -> Result<AppConfig> {
    let source = source.trim();
    let target = validate_name(target)?;
    let mut config = AppConfig::load(dir)?;
    let profile = config
        .profiles
        .get(source)
        .cloned()
        .ok_or_else(|| Error::Config(format!("profile '{source}' does not exist")))?;
    if config.profiles.contains_key(&target) {
        return Err(Error::Config(format!("profile '{target}' already exists")));
    }
    config.profiles.insert(target.clone(), profile);
    config.validate()?;
    write_profile_file(dir, &target, &config.profiles[&target])?;
    config.save(dir)?;
    Ok(config)
}

/// Delete a profile. The active profile reverts to ad-hoc routes when deleted.
pub fn delete(dir: &Path, name: &str) -> Result<AppConfig> {
    let name = name.trim();
    let mut config = AppConfig::load(dir)?;
    if config.profiles.remove(name).is_none() {
        return Err(Error::Config(format!("profile '{name}' does not exist")));
    }
    if config.active_profile.as_deref() == Some(name) {
        config.active_profile = None;
    }
    config.schedules.retain(|s| s.profile != name);
    config.auto_switches.retain(|s| s.profile != name);
    config.validate()?;
    remove_profile_file(dir, name)?;
    config.save(dir)?;
    Ok(config)
}

/// Switch to a profile in one action.
pub fn switch(dir: &Path, name: &str) -> Result<AppConfig> {
    let name = name.trim();
    let mut config = AppConfig::load(dir)?;
    if !config.profiles.contains_key(name) {
        return Err(Error::Config(format!("profile '{name}' does not exist")));
    }
    config.active_profile = Some(name.to_string());
    config.save(dir)?;
    Ok(config)
}

/// List profiles with their route counts.
pub fn list(dir: &Path) -> Result<Vec<(String, usize)>> {
    let config = AppConfig::load(dir)?;
    Ok(config
        .profiles
        .iter()
        .map(|(name, profile)| (name.clone(), profile.routes.len()))
        .collect())
}

/// Switch active profile or return to ad-hoc routes when `name` is None.
pub fn switch_optional(dir: &Path, name: Option<&str>) -> Result<AppConfig> {
    let mut config = AppConfig::load(dir)?;
    match name {
        Some(name) => {
            let name = name.trim();
            if !config.profiles.contains_key(name) {
                return Err(Error::Config(format!("profile '{name}' does not exist")));
            }
            config.active_profile = Some(name.to_string());
        }
        None => config.active_profile = None,
    }
    config.save(dir)?;
    Ok(config)
}
