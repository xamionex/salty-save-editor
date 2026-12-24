//! Finding save folders, reading save cards and the save list screen.

mod common;

use salty_save_editor::app::SaveEditor;
use salty_save_editor::config::SaveEditorConfig;
use salty_save_editor::save_folders::{Resolved, SaveEnv, SaveSource, detect, resolve, start_dir};
use salty_save_editor::save_summary::{ago, humanize, read_cards, slot};
use sas_parser::Game;
use std::fs;
use std::path::{Path, PathBuf};

struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("sas-saves-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn env(&self) -> SaveEnv {
        SaveEnv {
            home: self.0.join("home"),
            data_dir: self.0.join("home/.local/share"),
            documents: self.0.join("home/Documents"),
            mnt: self.0.join("mnt"),
        }
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn write(path: &Path, data: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, data).unwrap();
}

const PROTON: &str = "pfx/drive_c/users/steamuser/Documents/Salt and Sanctuary/savedata";

#[cfg(target_os = "linux")]
#[test]
fn finds_native_and_proton_folders_and_asks_once() {
    let temp = Temp::new("detect");
    let env = temp.env();
    let native = env.data_dir.join("SaltAndSanctuary");
    write(&native.join("dat0.slv"), b"x");
    write(&native.join("dat0.slvb"), b"x");
    write(&native.join("dat0.slv.1.bak"), b"x");
    let library = temp.0.join("library");
    let vdf = format!(
        "\"libraryfolders\"\n{{\n\t\"path\"\t\t\"{}\"\n}}\n",
        library.display()
    );
    write(
        &env.home
            .join(".local/share/Steam/steamapps/libraryfolders.vdf"),
        vdf.as_bytes(),
    );
    let proton = library.join("steamapps/compatdata/283640").join(PROTON);
    write(&proton.join("dat1.slv"), b"x");

    let found = detect(Game::Sas1, &env);
    assert_eq!(
        found
            .iter()
            .map(|f| (f.source, f.count))
            .collect::<Vec<_>>(),
        [(SaveSource::Native, 1), (SaveSource::Proton, 1)]
    );
    let mut config = SaveEditorConfig::default();
    assert!(matches!(
        resolve(&config, Game::Sas1, &env),
        Resolved::Ask { .. }
    ));
    config.sas1_save_source = Some(SaveSource::Proton);
    assert_eq!(
        resolve(&config, Game::Sas1, &env),
        Resolved::Folder(proton.clone())
    );
    config.sas1_save_dir = Some(temp.0.join("mine"));
    assert_eq!(
        resolve(&config, Game::Sas1, &env),
        Resolved::Folder(temp.0.join("mine"))
    );

    // A prefix that links to the native folder is the same saves, so there is nothing to ask.
    fs::remove_dir_all(&proton).unwrap();
    std::os::unix::fs::symlink(&native, &proton).unwrap();
    assert_eq!(detect(Game::Sas1, &env).len(), 1);
}

#[test]
fn cards_read_both_games_and_keep_unreadable_files() {
    let temp = Temp::new("cards");
    let mut sas1 = common::sas1_save();
    sas1.playthrough_number = 2;
    write(&temp.0.join("dat0.slv"), &sas1.to_bytes().unwrap());
    write(
        &temp.0.join("dat1.slv"),
        &common::sas2_save().to_bytes().unwrap(),
    );
    write(&temp.0.join("dat2.slv"), b"broken");

    let cards = read_cards(&temp.0);
    let first = cards[0].summary.as_ref().unwrap();
    assert_eq!((first.money_name, first.ng), ("gold", 2));
    assert_eq!(cards[1].summary.as_ref().unwrap().money_name, "silver");
    assert!(cards[2].summary.is_err());
    assert_eq!(humanize(101_520.0), "1d 4h 12m");
    assert_eq!(humanize(42.9), "42s");
}

#[test]
fn a_card_opens_and_closing_returns_to_the_list() {
    let temp = Temp::new("open");
    let path = temp.0.join("dat0.slv");
    write(&path, &common::sas2_save().to_bytes().unwrap());
    let config = SaveEditorConfig {
        sas2_save_dir: Some(temp.0.clone()),
        ..Default::default()
    };
    let mut app = SaveEditor::with_config(config);
    app.save_list.env = temp.env();
    assert!(!app.has_save());
    app.open_path(path);
    assert!(app.has_save());
    app.close_save();
    assert!(!app.has_save());
    assert_eq!(app.file_path, None);
}

#[test]
fn open_dialog_starts_beside_the_open_save_or_the_newest_one() {
    let temp = Temp::new("start");
    let env = temp.env();
    let (sas1, sas2) = (temp.0.join("sas1"), temp.0.join("sas2"));
    let mut config = SaveEditorConfig {
        sas1_save_dir: Some(sas1.clone()),
        sas2_save_dir: Some(sas2.clone()),
        ..Default::default()
    };
    assert_eq!(start_dir(&config, &env, None), None);

    write(&sas1.join("dat0.slv"), b"x");
    write(&sas2.join("dat0.slv"), b"x");
    let now = std::time::SystemTime::now();
    let age = |dir: &Path, seconds| {
        let file = fs::File::options()
            .write(true)
            .open(dir.join("dat0.slv"))
            .unwrap();
        file.set_modified(now - std::time::Duration::from_secs(seconds))
            .unwrap();
    };
    age(&sas1, 10);
    age(&sas2, 100);
    assert_eq!(start_dir(&config, &env, None), Some(sas1.clone()));
    age(&sas1, 1000);
    assert_eq!(start_dir(&config, &env, None), Some(sas2.clone()));
    let open = sas1.join("dat0.slv");
    assert_eq!(start_dir(&config, &env, Some(&open)), Some(sas1.clone()));

    // A picked folder that no longer exists is skipped.
    config.sas2_save_dir = Some(temp.0.join("gone"));
    assert_eq!(start_dir(&config, &env, None), Some(sas1));
}

#[test]
fn cards_follow_slot_order_and_count_from_one() {
    let temp = Temp::new("order");
    for name in ["dat10.slv", "tester.slv", "dat2.slv", "dat0.slv"] {
        write(&temp.0.join(name), &common::sas2_save().to_bytes().unwrap());
    }
    let cards = read_cards(&temp.0);
    let slots: Vec<Option<u64>> = cards.iter().map(|card| slot(&card.path)).collect();
    assert_eq!(slots, [Some(1), Some(3), Some(11), None]);
}

#[test]
fn ages_use_the_largest_unit() {
    let now = std::time::SystemTime::now();
    let age = |seconds| ago(now - std::time::Duration::from_secs(seconds), now);
    assert_eq!(age(5), "just now");
    assert_eq!(age(60), "1 minute ago");
    assert_eq!(age(7_300), "2 hours ago");
    assert_eq!(age(3 * 86_400), "3 days ago");
    assert_eq!(age(800 * 86_400), "2 years ago");
}

#[test]
fn every_save_adds_a_backup_and_keeps_the_older_ones() {
    let sas1 = common::sas1_save().to_bytes().unwrap();
    let sas2 = common::sas2_save().to_bytes().unwrap();
    for (name, original) in [("backup1", sas1), ("backup2", sas2)] {
        let temp = Temp::new(name);
        let path = temp.0.join("dat0.slv");
        write(&path, &original);
        // The older name style counts, other files and other slots do not.
        write(&temp.0.join("dat0.6.bak"), b"old");
        write(&temp.0.join("dat0.slv.max.starter.bak"), b"mine");
        write(&temp.0.join("dat01.slv.40.bak"), b"other");

        let mut app = SaveEditor::with_config(SaveEditorConfig::default());
        app.open_path(path.clone());
        for _ in 0..3 {
            app.save_file();
            assert_eq!(app.error_message, None);
        }
        assert_eq!(fs::read(temp.0.join("dat0.slv.7.bak")).unwrap(), original);
        assert!(temp.0.join("dat0.slv.8.bak").exists());
        assert!(temp.0.join("dat0.slv.9.bak").exists());
        assert_eq!(fs::read(temp.0.join("dat0.6.bak")).unwrap(), b"old");
    }
}

#[test]
fn a_failed_backup_leaves_the_save_untouched() {
    let sas1 = common::sas1_save().to_bytes().unwrap();
    let sas2 = common::sas2_save().to_bytes().unwrap();
    for (name, original) in [("failed1", sas1), ("failed2", sas2)] {
        let temp = Temp::new(name);
        let path = temp.0.join("dat0.slv");
        write(&path, &original);
        let mut app = SaveEditor::with_config(SaveEditorConfig::default());
        app.open_path(path.clone());
        assert!(app.has_save());

        // The highest number is taken, so no backup can be made.
        write(&temp.0.join(format!("dat0.slv.{}.bak", u32::MAX)), b"x");
        write(&path, b"changed on disk");
        app.save_file();
        assert!(app.error_message.unwrap().contains("not written"));
        assert_eq!(fs::read(&path).unwrap(), b"changed on disk");
    }
}
