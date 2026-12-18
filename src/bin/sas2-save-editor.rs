#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use sas_parser::Edition;

fn main() -> eframe::Result<()> {
    salty_save_editor::run(Edition::Sas2)
}
