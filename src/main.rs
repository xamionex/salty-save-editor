//! Default binary. The release builds use the `sas1-save-editor` and `sas2-save-editor` binaries
//! in `src/bin/`; this one keeps `cargo run` working with the Salt and Sacrifice edition.
fn main() -> eframe::Result<()> {
    salty_save_editor::run(sas_parser::Edition::Sas2)
}
