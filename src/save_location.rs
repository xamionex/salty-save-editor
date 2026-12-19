//! Finds the default save folder for an edition, used by the `--test` startup flag.
//!
//! The candidates are the platform folders the games write to. The Proton prefix symlinks
//! `Documents` to the Linux home folder, so Salt and Sacrifice saves are found through the
//! regular documents directory instead of scanning Steam libraries.

use directories::{BaseDirs, UserDirs};
use sas_parser::Edition;
use std::fs;
use std::path::{Path, PathBuf};

/// Candidate save folders for the edition, in priority order.
pub fn candidate_dirs(edition: Edition) -> Vec<PathBuf> {
    match edition {
        Edition::Sas1 => sas1_dirs(),
        Edition::Sas2 => sas2_dirs(),
    }
}

/// Load the first save from the edition's default folders.
pub fn find_first_save(edition: Edition) -> Option<PathBuf> {
    find_first_save_in(&candidate_dirs(edition))
}

/// Load the first save from the given folders, stopping at the first one that has a save.
pub fn find_first_save_in(dirs: &[PathBuf]) -> Option<PathBuf> {
    dirs.iter().find_map(|dir| first_save_in(dir))
}

fn sas1_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if cfg!(windows) {
        if let Some(documents) = documents_dir() {
            dirs.push(documents.join("Salt and Sanctuary").join("savedata"));
        }
    } else if let Some(base) = BaseDirs::new() {
        dirs.push(base.data_dir().join("SaltAndSanctuary"));
    }
    dirs
}

fn sas2_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if cfg!(target_os = "macos") {
        if let Some(base) = BaseDirs::new() {
            dirs.push(
                base.data_dir()
                    .join("com.Ska-Studios-LLC.Salt-and-Sacrifice")
                    .join("Salt and Sacrifice")
                    .join("savedata"),
            );
        }
    } else if let Some(documents) = documents_dir() {
        dirs.push(documents.join("Salt and Sacrifice").join("savedata"));
    }
    dirs
}

fn documents_dir() -> Option<PathBuf> {
    UserDirs::new()
        .and_then(|dirs| dirs.document_dir().map(Path::to_path_buf))
        .or_else(|| BaseDirs::new().map(|base| base.home_dir().join("Documents")))
}

fn first_save_in(dir: &Path) -> Option<PathBuf> {
    let mut saves: Vec<PathBuf> = fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| is_save_file(path))
        .collect();
    saves.sort_by_key(|path| save_sort_key(path));
    saves.into_iter().next()
}

fn is_save_file(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("slv"))
        && path
            .metadata()
            .is_ok_and(|meta| meta.is_file() && meta.len() > 0)
}

/// Slots are named `datN.slv`, so sort by the slot number before the name.
/// Other `.slv` files sort after the numbered slots.
pub(crate) fn save_sort_key(path: &Path) -> (u64, String) {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let slot = name
        .strip_prefix("dat")
        .and_then(|rest| rest.strip_suffix(".slv"))
        .and_then(|digits| digits.parse().ok());
    (slot.unwrap_or(u64::MAX), name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT_TEMP_DIR: AtomicUsize = AtomicUsize::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let unique = NEXT_TEMP_DIR.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join(format!("sas-save-location-{}-{unique}", std::process::id()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn write_file(dir: &Path, name: &str) {
        fs::write(dir.join(name), b"x").unwrap();
    }

    #[test]
    fn picks_the_lowest_numeric_slot_and_skips_backups_and_empty_files() {
        let dir = TempDir::new();
        write_file(dir.path(), "dat10.slv");
        write_file(dir.path(), "dat2.slv");
        write_file(dir.path(), "dat0.slvb");
        write_file(dir.path(), "dat3.slv");
        fs::write(dir.path().join("dat3.slv"), b"").unwrap();
        fs::create_dir(dir.path().join("dat4.slv")).unwrap();
        write_file(dir.path(), "notes.txt");

        let found = first_save_in(dir.path()).expect("a save should be found");
        assert_eq!(found.file_name().unwrap(), "dat2.slv");
    }

    #[test]
    fn candidate_folders_are_tried_in_order() {
        let empty = TempDir::new();
        let first = TempDir::new();
        let second = TempDir::new();
        write_file(first.path(), "dat9.slv");
        write_file(second.path(), "dat0.slv");

        let found = find_first_save_in(&[
            empty.path().to_path_buf(),
            first.path().to_path_buf(),
            second.path().to_path_buf(),
        ])
        .expect("a save should be found");
        assert_eq!(found, first.path().join("dat9.slv"));
    }

    #[test]
    fn candidate_dirs_use_the_platform_save_folders() {
        let sas1 = candidate_dirs(Edition::Sas1);
        let sas2 = candidate_dirs(Edition::Sas2);

        #[cfg(target_os = "windows")]
        {
            assert!(
                sas1.iter().any(|path| {
                    path.ends_with(Path::new("Salt and Sanctuary").join("savedata"))
                })
            );
            assert!(
                sas2.iter().any(|path| {
                    path.ends_with(Path::new("Salt and Sacrifice").join("savedata"))
                })
            );
        }

        #[cfg(target_os = "macos")]
        {
            assert!(sas1.iter().any(|path| path.ends_with("SaltAndSanctuary")));
            assert!(sas2.iter().any(|path| {
                path.ends_with(
                    Path::new("com.Ska-Studios-LLC.Salt-and-Sacrifice")
                        .join("Salt and Sacrifice")
                        .join("savedata"),
                )
            }));
        }

        #[cfg(target_os = "linux")]
        {
            assert!(sas1.iter().any(|path| path.ends_with("SaltAndSanctuary")));
            assert!(
                sas2.iter().any(|path| {
                    path.ends_with(Path::new("Salt and Sacrifice").join("savedata"))
                })
            );
        }
    }
}
