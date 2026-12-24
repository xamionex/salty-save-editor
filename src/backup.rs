//! Numbered backups of saves.

use std::fs;
use std::path::{Path, PathBuf};

/// Where backups of `save` go: `folder_name` next to a `savedata` folder, or beside any other save.
/// Steam Cloud syncs at most 50 files for Salt and Sacrifice and counts everything in `savedata`, so backups must stay out of it.
pub fn backup_dir(save: &Path, folder_name: &str) -> PathBuf {
    // The parent of a bare file name is empty, which cannot be listed.
    let dir = save
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let in_savedata = dir
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("savedata"));
    match dir.parent() {
        Some(game) if in_savedata => game.join(folder_name),
        _ => dir.to_path_buf(),
    }
}

/// Copy `save` to `<stem>.slv.<n>.bak` in its [`backup_dir`] without replacing an older backup.
/// Returns `None` when there is no file to back up yet.
pub fn create(save: &Path, folder_name: &str) -> Result<Option<PathBuf>, String> {
    if !save.exists() {
        return Ok(None);
    }
    let failed =
        |reason: String| format!("Failed to create a backup of {}: {reason}", save.display());

    // A relative path like `dat0.slv` can still be inside a `savedata` folder.
    let save = std::path::absolute(save).map_err(|e| failed(e.to_string()))?;
    let stem = save
        .file_stem()
        .ok_or_else(|| failed("the path has no file name".into()))?
        .to_string_lossy();
    let dir = backup_dir(&save, folder_name);
    fs::create_dir_all(&dir).map_err(|e| failed(e.to_string()))?;

    // Older versions kept the backups beside the save, so the numbers continue from those too.
    let mut highest = 0u32;
    for place in [Some(dir.as_path()), save.parent()].into_iter().flatten() {
        for entry in fs::read_dir(place)
            .map_err(|e| failed(e.to_string()))?
            .flatten()
        {
            if let Some(number) = backup_number(&entry.file_name().to_string_lossy(), &stem) {
                highest = highest.max(number);
            }
        }
    }
    let next = highest
        .checked_add(1)
        .ok_or_else(|| failed("no backup number is left".into()))?;

    let backup = dir.join(format!("{stem}.slv.{next}.bak"));
    fs::copy(&save, &backup).map_err(|e| failed(e.to_string()))?;
    Ok(Some(backup))
}

/// The number in `<stem>.slv.<n>.bak`, or in `<stem>.<n>.bak` as older versions named backups.
/// Case is ignored because Windows file names ignore it too.
fn backup_number(name: &str, stem: &str) -> Option<u32> {
    let name = name.to_lowercase();
    let numbered = name
        .strip_prefix(&stem.to_lowercase())?
        .strip_prefix('.')?
        .strip_suffix(".bak")?;
    numbered
        .strip_prefix("slv.")
        .unwrap_or(numbered)
        .parse()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("sas-backup-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn write(&self, path: &Path, data: &[u8]) {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, data).unwrap();
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn savedata_only_ever_gets_the_save_itself() {
        let temp = Temp::new("savedata");
        let save = temp.0.join("savedata/dat0.slv");
        temp.write(&save, b"first");
        // Backups of older versions count, other files and other slots do not.
        temp.write(&temp.0.join("savedata/dat0.6.bak"), b"old");
        temp.write(&temp.0.join("savedata/dat0.slv.max.starter.bak"), b"mine");
        temp.write(&temp.0.join("savedata/dat01.slv.40.bak"), b"other");

        let first = create(&save, "Backups").unwrap().unwrap();
        fs::write(&save, b"second").unwrap();
        let second = create(&save, "Backups").unwrap().unwrap();
        assert_eq!(first, temp.0.join("Backups/dat0.slv.7.bak"));
        assert_eq!(second, temp.0.join("Backups/dat0.slv.8.bak"));
        assert_eq!(fs::read(first).unwrap(), b"first");
        assert_eq!(fs::read(second).unwrap(), b"second");
        assert_eq!(fs::read_dir(temp.0.join("savedata")).unwrap().count(), 4);
    }

    #[test]
    fn other_saves_get_the_backup_beside_them() {
        let temp = Temp::new("beside");
        let save = temp.0.join("mine.slv");
        assert_eq!(create(&save, "Backups"), Ok(None));
        temp.write(&save, b"x");
        assert_eq!(
            create(&save, "Backups"),
            Ok(Some(temp.0.join("mine.slv.1.bak")))
        );
    }
}
