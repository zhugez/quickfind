use quickfind_core::roots::Options;
use std::{fs, io, path::PathBuf};

#[derive(Default, Clone)]
pub struct Settings {
    pub folders: Vec<PathBuf>,
    pub drives: bool,
    pub cache: bool,
    pub hide_to_tray: bool,
}

impl Settings {
    fn path() -> io::Result<PathBuf> {
        quickfind_core::cache::location()
            .map(|p| p.with_file_name("settings.json"))
            .ok_or_else(|| io::Error::other("Local settings directory is unavailable"))
    }

    pub fn load() -> io::Result<Self> {
        let data = match fs::read(Self::path()?) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            result => result?,
        };
        let value: serde_json::Value = serde_json::from_slice(&data)?;
        Ok(Self {
            folders: serde_json::from_value(value["folders"].clone())?,
            drives: serde_json::from_value(value["drives"].clone())?,
            cache: serde_json::from_value(value["cache"].clone())?,
            hide_to_tray: value["hide_to_tray"].as_bool().unwrap_or(false),
        })
    }

    pub fn save(&self) -> io::Result<()> {
        let data = serde_json::to_vec_pretty(&serde_json::json!({
            "folders": self.folders.iter().map(|p| p.to_str().ok_or_else(|| io::Error::other("Folder name cannot be saved as Unicode"))).collect::<io::Result<Vec<_>>>()?,
            "drives": self.drives,
            "cache": self.cache,
            "hide_to_tray": self.hide_to_tray,
        }))?;
        let path = Self::path()?;
        let tmp = path.with_extension("tmp");
        fs::create_dir_all(path.parent().expect("settings parent"))?;
        fs::write(&tmp, data)?;
        fs::rename(tmp, path)
    }

    pub fn scope(&self) -> (Options, bool) {
        let mut options = quickfind_core::roots::parse(std::env::args_os().skip(1));
        let explicit_scope = options.context || options.all_drives || !options.roots.is_empty();
        if !explicit_scope {
            options.roots.clone_from(&self.folders);
            options.all_drives = self.drives;
        }
        let cache = !options.context && (self.cache || std::env::args_os().any(|a| a == "--cache"));
        (options, cache)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_cache_and_drives_are_opt_in_and_the_file_keeps_its_location() {
        let settings = Settings::default();
        assert!(!settings.cache && !settings.drives && !settings.hide_to_tray);
        assert!(Settings::path().unwrap().ends_with("QuickFind/settings.json"));
    }
}
