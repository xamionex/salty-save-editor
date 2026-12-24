#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
fn main() -> eframe::Result<()> {
    salty_save_editor::run()
}
