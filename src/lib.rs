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
pub mod sas1_ui;
pub mod save_location;
pub mod skills;
pub mod tabs;
pub mod theme;

use crate::app::SaveEditor;
use crate::config::SaveEditorConfig;
#[cfg(not(debug_assertions))]
use hide_console::hide_console;
use sas_parser::Edition;
use std::path::PathBuf;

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
    #[cfg(not(debug_assertions))]
    hide_console();

    unsafe {
        std::env::set_var("SAS_EDITION", edition.short_label());
    }
    apply_steam_deck_dpi_workaround();

    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--hide-lootdef-logging") {
        sas_parser::set_loot_logging_enabled(false);
    }
    if args.iter().any(|a| a == "--hide-monster-logging") {
        sas_parser::set_monster_logging_enabled(false);
    }

    // A positional path wins over `--test`. Without either, the editor starts on the open screen.
    let test_mode = args.iter().any(|a| a == "--test");
    let save_arg = args
        .iter()
        .skip(1)
        .find(|arg| !arg.starts_with('-'))
        .map(PathBuf::from);
    let startup_save = save_arg.or_else(|| {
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

    let config = SaveEditorConfig::load(edition);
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
    eframe::run_native(
        app_name,
        options,
        Box::new(move |_cc| {
            let mut app = SaveEditor::with_config(config, edition);
            if let Some(path) = startup_save {
                eprintln!("Opening save: {}", path.display());
                app.open_path(path);
            } else if let Some(error) = test_error {
                eprintln!("{error}");
                app.error_message = Some(error);
            }
            Ok(Box::new(app))
        }),
    )
}
