pub mod app;
pub mod artifact;
pub mod atlas;
pub mod beasts;
pub mod catalog;
pub mod config;
pub mod convert;
pub mod export;
pub mod items;
pub mod looks;
pub mod player_preview;
pub mod portrait;
pub mod sas1_ui;
pub mod save_folders;
pub mod save_location;
pub mod save_summary;
pub mod skills;
pub mod tabs;
pub mod theme;

use crate::app::SaveEditor;
use crate::config::SaveEditorConfig;
use sas_parser::{Edition, Game};
use std::path::PathBuf;

/// Parsed command line options for the save editor startup.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StartupOptions {
    pub save: Option<PathBuf>,
    pub game_folder: Option<PathBuf>,
    pub test: bool,
    pub hide_lootdef_logging: bool,
    pub hide_monster_logging: bool,
    pub help: bool,
}

fn set_save_path(options: &mut StartupOptions, value: &str) -> Result<(), String> {
    if options.save.is_some() {
        return Err("Save path was specified more than once.".into());
    }
    if value.is_empty() {
        return Err("Save path cannot be empty.".into());
    }
    options.save = Some(PathBuf::from(value));
    Ok(())
}

fn set_game_folder(options: &mut StartupOptions, value: &str) -> Result<(), String> {
    if options.game_folder.is_some() {
        return Err("Game folder was specified more than once.".into());
    }
    if value.is_empty() {
        return Err("Game folder cannot be empty.".into());
    }
    options.game_folder = Some(PathBuf::from(value));
    Ok(())
}

/// Parse arguments excluding argv[0]. Supports the original positional save path and the
/// `--save` and `--game-folder` options.
pub fn parse_startup_args(args: &[String]) -> Result<StartupOptions, String> {
    let mut options = StartupOptions::default();
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if let Some(value) = arg.strip_prefix("--save=") {
            set_save_path(&mut options, value)?;
        } else if let Some(value) = arg.strip_prefix("--game-folder=") {
            set_game_folder(&mut options, value)?;
        } else if arg == "--save" {
            i += 1;
            let value = args
                .get(i)
                .ok_or_else(|| "--save requires a save path.".to_string())?;
            set_save_path(&mut options, value)?;
        } else if arg == "--game-folder" {
            i += 1;
            let value = args
                .get(i)
                .ok_or_else(|| "--game-folder requires a folder path.".to_string())?;
            set_game_folder(&mut options, value)?;
        } else if arg == "--test" {
            options.test = true;
        } else if arg == "--hide-lootdef-logging" {
            options.hide_lootdef_logging = true;
        } else if arg == "--hide-monster-logging" {
            options.hide_monster_logging = true;
        } else if arg == "--help" || arg == "-h" {
            options.help = true;
        } else if arg.starts_with('-') {
            return Err(format!("Unknown option: {arg}"));
        } else {
            set_save_path(&mut options, arg)?;
        }
        i += 1;
    }
    Ok(options)
}

fn print_help(prog: &str) {
    eprintln!("Usage: {prog} [options] [save.slv]");
    eprintln!();
    eprintln!("Options:");
    eprintln!("  --save <path>         Open this save file at startup.");
    eprintln!(
        "  --game-folder <path>  Use this game folder for this run without saving the config."
    );
    eprintln!("  --test                Open the first save in the default save folder.");
    eprintln!("  --hide-lootdef-logging  Silence loot definition parsing logs.");
    eprintln!("  --hide-monster-logging  Silence monster catalog parsing logs.");
    eprintln!("  -h, --help            Show this help.");
}

/// Detects if the hardware is a Steam Deck (LCD or OLED) and forces winit to ignore X11 physical dimensions to prevent massive DPI scaling.
fn apply_steam_deck_dpi_workaround() {
    #[cfg(target_os = "linux")]
    unsafe {
        use std::fs;
        if let Ok(vendor) = fs::read_to_string("/sys/devices/virtual/dmi/id/board_vendor") {
            if vendor.trim() == "Valve" {
                if let Ok(board) = fs::read_to_string("/sys/devices/virtual/dmi/id/board_name") {
                    let board_name = board.trim();
                    // "Jupiter" = LCD Deck, "Galileo" = OLED Deck
                    if board_name == "Jupiter" || board_name == "Galileo" {
                        std::env::set_var("WINIT_X11_SCALE_FACTOR", "1");
                    }
                }
            }
        }
    }
}

/// Run the save editor edition. The edition decides the default supported game and config folder.
pub fn run(edition: Edition) -> eframe::Result<()> {
    sas_ui::attach_parent_console();
    sas_ui::install_crash_log(
        log_dir(),
        format!("{} Save Editor {}", edition.short_label(), env!("CARGO_PKG_VERSION")),
    );

    unsafe {
        std::env::set_var("SAS_EDITION", edition.short_label());
    }
    apply_steam_deck_dpi_workaround();

    let args: Vec<String> = std::env::args().collect();
    let startup = match parse_startup_args(args.get(1..).unwrap_or(&[])) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("Argument error: {error}");
            print_help(args.first().map(String::as_str).unwrap_or("save-editor"));
            return Ok(());
        }
    };
    if startup.help {
        print_help(args.first().map(String::as_str).unwrap_or("save-editor"));
        return Ok(());
    }
    if startup.hide_lootdef_logging {
        sas_parser::set_loot_logging_enabled(false);
    }
    if startup.hide_monster_logging {
        sas_parser::set_monster_logging_enabled(false);
    }

    // An explicit save path wins over `--test`. Without either, the editor starts on the open screen.
    let test_mode = startup.test;
    let startup_save = startup.save.clone().or_else(|| {
        if test_mode {
            save_location::find_first_save(edition)
        } else {
            None
        }
    });
    let test_error = if test_mode && startup_save.is_none() {
        let dirs = save_location::candidate_dirs(edition);
        Some(format!(
            "No save found. Looked in: {}",
            dirs.iter()
                .map(|dir| dir.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ))
    } else {
        None
    };

    let mut config = SaveEditorConfig::load(edition);
    let mut startup_error = None;
    if let Some(folder) = startup.game_folder.clone() {
        match sas_parser::detect_game_folder(&folder) {
            Some(Game::Sas1) => config.sas1_game_path = Some(folder),
            Some(Game::Sas2) => config.sas2_game_path = Some(folder),
            None => {
                startup_error = Some(format!(
                    "Not a Salt and Sanctuary or Salt and Sacrifice game folder: {}",
                    folder.display()
                ));
            }
        }
    }
    let mut builder = egui::ViewportBuilder::default().with_title(format!(
        "{} Save Editor (v{})",
        edition.short_label(),
        env!("CARGO_PKG_VERSION")
    ));
    if config.save_window_position {
        if let Some([x, y]) = config.window_pos {
            builder = builder.with_position(egui::pos2(x, y));
        }
        if let Some([w, h]) = config.window_size {
            builder = builder.with_inner_size(egui::vec2(w, h));
        }
    }
    if config.save_window_state && config.window_maximized {
        builder = builder.with_maximized(true);
    }

    #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
    let mut options = eframe::NativeOptions {
        viewport: builder,
        renderer: if std::env::var("SAS_GL").is_ok() {
            eframe::Renderer::Glow
        } else {
            eframe::Renderer::Wgpu
        },
        ..Default::default()
    };

    // Native Wayland drops use the patched winit build. If force_x11 is on and XWayland is
    // available, use X11 instead as a fallback for compositors where native drops fail.
    #[cfg(target_os = "linux")]
    if config.force_x11
        && std::env::var("WAYLAND_DISPLAY").is_ok()
        && std::env::var("DISPLAY").is_ok()
    {
        options.event_loop_builder = Some(Box::new(|builder| {
            use winit::platform::x11::EventLoopBuilderExtX11;
            builder.with_x11();
        }));
    }

    let app_name = match edition {
        Edition::Sas1 => "SaS1 Save Editor",
        Edition::Sas2 => "SaS2 Save Editor",
    };
    let result = eframe::run_native(
        app_name,
        options,
        Box::new(move |_cc| {
            let mut app = SaveEditor::with_config(config, edition);
            if let Some(error) = startup_error {
                app.error_message = Some(error);
            }
            if let Some(path) = startup_save {
                eprintln!("Opening save: {}", path.display());
                app.open_path(path);
            } else if let Some(error) = test_error {
                eprintln!("{error}");
                app.error_message = Some(error);
            }
            Ok(Box::new(app))
        }),
    );
    // Release builds on Windows have no console, so keep a record of why the window never opened.
    if let Err(error) = &result {
        let _ = sas_ui::write_crash_log(&log_dir(), &format!("{app_name}\n{error}\n"));
    }
    result
}

fn log_dir() -> PathBuf {
    SaveEditorConfig::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("logs")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn parses_positional_and_save_flag_paths() {
        let positional = parse_startup_args(&args(&["save.slv"])).unwrap();
        assert_eq!(positional.save, Some(PathBuf::from("save.slv")));

        let flagged = parse_startup_args(&args(&["--save", "other.slv"])).unwrap();
        assert_eq!(flagged.save, Some(PathBuf::from("other.slv")));

        let joined = parse_startup_args(&args(&["--save=third.slv"])).unwrap();
        assert_eq!(joined.save, Some(PathBuf::from("third.slv")));

        assert!(parse_startup_args(&args(&["a.slv", "b.slv"])).is_err());
        assert!(parse_startup_args(&args(&["--save"])).is_err());
    }

    #[test]
    fn parses_game_folder_test_and_logging_flags() {
        let options = parse_startup_args(&args(&[
            "--game-folder",
            "/tmp/game",
            "--test",
            "--hide-lootdef-logging",
            "--hide-monster-logging",
        ]))
        .unwrap();
        assert_eq!(options.game_folder, Some(PathBuf::from("/tmp/game")));
        assert!(options.test);
        assert!(options.hide_lootdef_logging);
        assert!(options.hide_monster_logging);
        assert_eq!(
            parse_startup_args(&args(&["--game-folder=/tmp/other"]))
                .unwrap()
                .game_folder,
            Some(PathBuf::from("/tmp/other"))
        );
        assert!(parse_startup_args(&args(&["--game-folder"])).is_err());
        assert!(parse_startup_args(&args(&["--unknown"])).is_err());
        assert!(parse_startup_args(&args(&["--help"])).unwrap().help);
    }
}
