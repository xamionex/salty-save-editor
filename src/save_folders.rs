//! Finds the save folders of both games, including Proton prefixes on Linux.

use crate::config::SaveEditorConfig;
use directories::{BaseDirs, UserDirs};
use sas_parser::Game;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SaveSource {
    Native,
    Proton,
}

/// The base directories the search starts from, so tests can point it somewhere else.
#[derive(Clone, Debug)]
pub struct SaveEnv {
    pub home: PathBuf,
    pub data_dir: PathBuf,
    pub documents: PathBuf,
    /// Drives mounted here are searched for Steam libraries.
    pub mnt: PathBuf,
}

impl SaveEnv {
    pub fn system() -> Self {
        let base = BaseDirs::new();
        let home = base
            .as_ref()
            .map(|base| base.home_dir().to_path_buf())
            .unwrap_or_default();
        Self {
            data_dir: base
                .map(|base| base.data_dir().to_path_buf())
                .unwrap_or_default(),
            documents: UserDirs::new()
                .and_then(|dirs| dirs.document_dir().map(Path::to_path_buf))
                .unwrap_or_else(|| home.join("Documents")),
            mnt: PathBuf::from("/mnt"),
            home,
        }
    }
}

/// A folder that holds at least one save.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SaveFolder {
    pub source: SaveSource,
    pub dir: PathBuf,
    pub count: usize,
    pub newest: SystemTime,
}

fn game_title(game: Game) -> &'static str {
    match game {
        Game::Sas1 => "Salt and Sanctuary",
        Game::Sas2 => "Salt and Sacrifice",
    }
}

fn app_id(game: Game) -> &'static str {
    match game {
        Game::Sas1 => "283640",
        Game::Sas2 => "1437400",
    }
}

fn native_dir(game: Game, env: &SaveEnv) -> PathBuf {
    let documents = || env.documents.join(game_title(game)).join("savedata");
    match game {
        Game::Sas1 if cfg!(windows) => documents(),
        Game::Sas1 => env.data_dir.join("SaltAndSanctuary"),
        Game::Sas2 if cfg!(target_os = "macos") => env
            .data_dir
            .join("com.Ska-Studios-LLC.Salt-and-Sacrifice")
            .join("Salt and Sacrifice")
            .join("savedata"),
        Game::Sas2 => documents(),
    }
}

/// Every `.slv` file in `dir`. Backups use other extensions and are not listed.
pub fn save_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("slv"))
                && path
                    .metadata()
                    .is_ok_and(|meta| meta.is_file() && meta.len() > 0)
        })
        .collect()
}

pub fn modified(path: &Path) -> SystemTime {
    path.metadata()
        .and_then(|meta| meta.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH)
}

fn folder(source: SaveSource, dir: PathBuf) -> Option<SaveFolder> {
    let files = save_files(&dir);
    let newest = files.iter().map(|path| modified(path)).max()?;
    Some(SaveFolder {
        source,
        count: files.len(),
        dir,
        newest,
    })
}

/// The `steamapps` folders of every Steam library on this machine.
pub fn steamapps_dirs(env: &SaveEnv) -> Vec<PathBuf> {
    let roots = [
        env.home.join(".local/share/Steam"),
        env.home.join(".steam/steam"),
        env.home
            .join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
    ];
    let mut dirs = Vec::new();
    for root in &roots {
        let steamapps = root.join("steamapps");
        let vdf = fs::read_to_string(steamapps.join("libraryfolders.vdf")).unwrap_or_default();
        dirs.push(steamapps);
        for line in vdf.lines() {
            let mut quoted = line.split('"');
            if let (Some(_), Some("path"), Some(_), Some(path)) =
                (quoted.next(), quoted.next(), quoted.next(), quoted.next())
            {
                dirs.push(PathBuf::from(path).join("steamapps"));
            }
        }
    }
    // Libraries on mounted drives that this Steam install does not list.
    for drive in fs::read_dir(&env.mnt).into_iter().flatten().flatten() {
        dirs.push(drive.path().join("steamapps"));
        dirs.push(drive.path().join("SteamLibrary/steamapps"));
    }
    let mut seen = HashSet::new();
    dirs.retain(|dir| fs::canonicalize(dir).is_ok_and(|real| seen.insert(real)));
    dirs
}

/// The Proton save folder with the newest save. Both game prefixes are searched.
fn proton_folder(game: Game, env: &SaveEnv) -> Option<SaveFolder> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    steamapps_dirs(env)
        .into_iter()
        .filter_map(|steamapps| {
            let dir = steamapps
                .join("compatdata")
                .join(app_id(game))
                .join("pfx/drive_c/users/steamuser/Documents")
                .join(game_title(game))
                .join("savedata");
            folder(SaveSource::Proton, dir)
        })
        .max_by_key(|folder| folder.newest)
}

/// The folders with saves for `game`, native first. A Proton folder that links to the native one is left out.
pub fn detect(game: Game, env: &SaveEnv) -> Vec<SaveFolder> {
    let native = folder(SaveSource::Native, native_dir(game, env));
    let proton = proton_folder(game, env).filter(|proton| {
        native.as_ref().is_none_or(|native| {
            fs::canonicalize(&native.dir).ok() != fs::canonicalize(&proton.dir).ok()
        })
    });
    native.into_iter().chain(proton).collect()
}

/// Which folder the editor lists for a game.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Resolved {
    Folder(PathBuf),
    /// Salt and Sanctuary has both native and Proton saves and none was chosen yet.
    Ask {
        native: SaveFolder,
        proton: SaveFolder,
    },
    Missing,
}

pub fn custom_dir(config: &SaveEditorConfig, game: Game) -> Option<&PathBuf> {
    match game {
        Game::Sas1 => config.sas1_save_dir.as_ref(),
        Game::Sas2 => config.sas2_save_dir.as_ref(),
    }
}

pub fn resolve(config: &SaveEditorConfig, game: Game, env: &SaveEnv) -> Resolved {
    if let Some(dir) = custom_dir(config, game) {
        return Resolved::Folder(dir.clone());
    }
    let found = detect(game, env);
    let get = |source| found.iter().find(|folder| folder.source == source);
    let (native, proton) = (get(SaveSource::Native), get(SaveSource::Proton));
    match (native, proton) {
        // Salt and Sacrifice only runs through Proton on Linux, so its prefix is what the game uses.
        (_, Some(proton)) if game == Game::Sas2 => Resolved::Folder(proton.dir.clone()),
        (Some(native), Some(proton)) => match config.sas1_save_source {
            Some(SaveSource::Native) => Resolved::Folder(native.dir.clone()),
            Some(SaveSource::Proton) => Resolved::Folder(proton.dir.clone()),
            None => Resolved::Ask {
                native: native.clone(),
                proton: proton.clone(),
            },
        },
        (Some(only), None) | (None, Some(only)) => Resolved::Folder(only.dir.clone()),
        (None, None) => Resolved::Missing,
    }
}

/// Where the open dialog starts: next to the open save, or in the save folder with the newest save of either game.
pub fn start_dir(
    config: &SaveEditorConfig,
    env: &SaveEnv,
    open_save: Option<&Path>,
) -> Option<PathBuf> {
    // Dialogs need an absolute folder, and a save given on the command line can be relative.
    let beside_open = open_save
        .and_then(|path| std::path::absolute(path).ok())
        .and_then(|path| path.parent().map(Path::to_path_buf))
        .filter(|dir| dir.is_dir());
    beside_open.or_else(|| {
        [Game::Sas1, Game::Sas2]
            .into_iter()
            .filter_map(|game| match resolve(config, game, env) {
                Resolved::Folder(dir) if dir.is_dir() => Some(dir),
                _ => None,
            })
            .max_by_key(|dir| save_files(dir).iter().map(|path| modified(path)).max())
    })
}
