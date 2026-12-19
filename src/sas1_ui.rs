//! Salt and Sanctuary mode for the save editor.
use crate::app::SaveEditor;
use eframe::egui;
use egui::{ColorImage, Rect, TextureHandle, TextureOptions, Ui, pos2};
use image::RgbaImage;
use sas_parser::Game;
use sas_parser::sas1::{
    self, LootCatalog, MonsterCatalog, SkillTreeCatalog, TextureSheetCatalog, cosmetics,
    sprite::{self, SpriteRenderer},
};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sas1Tab {
    Stats,
    Equipment,
    SkillTree,
    Cosmetics,
    Flags,
    Bestiary,
    Creeds,
    Sanctuaries,
    Salt,
    Randomizer,
    ConvertSave,
}

fn face_crop(image: RgbaImage) -> RgbaImage {
    let (width, height) = image.dimensions();
    if width == 0 || height == 0 {
        return image;
    }
    let x = ((width as f32) * 0.06).round() as u32;
    let y = ((height as f32) * 0.20).round() as u32;
    let w = ((width as f32) * 0.88).round().min((width - x) as f32) as u32;
    let h = ((height as f32) * 0.70).round().min((height - y) as f32) as u32;
    image::imageops::crop_imm(&image, x, y, w.max(1), h.max(1)).to_image()
}

fn upscale_nearest(image: &RgbaImage, factor: u32) -> RgbaImage {
    if factor <= 1 {
        return image.clone();
    }
    image::imageops::resize(
        image,
        image.width() * factor,
        image.height() * factor,
        image::imageops::FilterType::Nearest,
    )
}

/// UV rect of one sanctuary preview in `Content/gfx/fasttravel.xnb`.
/// The atlas has five columns of 192x128 cells, and each preview is a 190x126 image inset by
/// one pixel. This is the same source rect the game's fast travel menu uses.
fn fast_travel_preview_uv(index: usize, texture_size: egui::Vec2) -> Option<Rect> {
    const COLUMNS: usize = 5;
    const CELL_W: f32 = 192.0;
    const CELL_H: f32 = 128.0;
    const IMAGE_W: f32 = 190.0;
    const IMAGE_H: f32 = 126.0;

    if texture_size.x <= 0.0 || texture_size.y <= 0.0 {
        return None;
    }
    let x = (index % COLUMNS) as f32 * CELL_W + 1.0;
    let y = (index / COLUMNS) as f32 * CELL_H + 1.0;
    if x + IMAGE_W > texture_size.x || y + IMAGE_H > texture_size.y {
        return None;
    }
    Some(Rect::from_min_max(
        pos2(x / texture_size.x, y / texture_size.y),
        pos2(
            (x + IMAGE_W) / texture_size.x,
            (y + IMAGE_H) / texture_size.y,
        ),
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sas1PreviewView {
    Full,
    Head,
    Face,
}

impl Sas1PreviewView {
    pub fn label(self) -> &'static str {
        match self {
            Sas1PreviewView::Full => "Full",
            Sas1PreviewView::Head => "Head",
            Sas1PreviewView::Face => "Face",
        }
    }

    pub fn key(self) -> u8 {
        match self {
            Sas1PreviewView::Full => 0,
            Sas1PreviewView::Head => 1,
            Sas1PreviewView::Face => 2,
        }
    }
}

/// Cache key of a composed player preview: the seven cosmetic fields, the view, and the upscale.
pub type PlayerKey = (i32, i32, i32, i32, i32, i32, i32, u8, u8);

pub struct Sas1State {
    pub active_tab: Sas1Tab,
    pub loot: Option<LootCatalog>,
    pub monsters: Option<MonsterCatalog>,
    pub skilltree: Option<SkillTreeCatalog>,
    pub skilltree_ext: sas_parser::sas1::SkillTreeExtFile,
    pub skilltree_ext_error: Option<String>,
    pub charclasses: sas_parser::sas1::charclass::CharacterClassesFile,
    pub sheets: Option<TextureSheetCatalog>,
    pub renderer: Option<SpriteRenderer>,
    /// Loot name to (category, position) so inventory stacks resolve without scanning the catalog.
    pub loot_names: HashMap<String, (usize, usize)>,
    pub interface_texture: Option<TextureHandle>,
    pub logosegs_texture: Option<TextureHandle>,
    pub monster_textures: HashMap<String, TextureHandle>,
    /// Monsters whose sprite could not be built, so the bestiary does not retry them every frame.
    pub monster_texture_failed: HashSet<String>,
    pub creed_icons: HashMap<i32, (TextureHandle, Rect)>,
    pub sheet_textures: HashMap<String, TextureHandle>,
    pub player_textures: HashMap<PlayerKey, TextureHandle>,
    /// Player previews that could not be composed, so they are not retried every frame.
    pub player_tile_failed: HashSet<PlayerKey>,
    pub root: Option<PathBuf>,
    pub enhanced: bool,
    pub status: String,
    pub selected_starting_class: Option<usize>,
    pub config_dirty: bool,
    pub new_flag: String,
    /// Vanilla catalogs for the game's data set (never the loader overrides), used by conversion.
    pub vanilla_limits: Option<crate::convert::Sas1VanillaLimits>,
    pub vanilla_limits_error: Option<String>,
}

impl Default for Sas1State {
    fn default() -> Self {
        Sas1State {
            active_tab: Sas1Tab::Stats,
            loot: None,
            monsters: None,
            skilltree: None,
            skilltree_ext: sas_parser::sas1::SkillTreeExtFile::default(),
            skilltree_ext_error: None,
            charclasses: sas_parser::sas1::charclass::CharacterClassesFile::default(),
            sheets: None,
            renderer: None,
            loot_names: HashMap::new(),
            interface_texture: None,
            logosegs_texture: None,
            monster_textures: HashMap::new(),
            monster_texture_failed: HashSet::new(),
            creed_icons: HashMap::new(),
            sheet_textures: HashMap::new(),
            player_textures: HashMap::new(),
            player_tile_failed: HashSet::new(),
            root: None,
            enhanced: false,
            status: "Open a Salt and Sanctuary or Sacrifice .slv save.".to_string(),
            selected_starting_class: None,
            config_dirty: false,
            new_flag: String::new(),
            vanilla_limits: None,
            vanilla_limits_error: None,
        }
    }
}

impl Sas1State {
    pub fn load_catalogs(&mut self, root: &Path, enhanced: bool) -> Result<(), String> {
        let variant = if enhanced { "enhanced" } else { "classic" };
        let loot_path = root
            .join("loot")
            .join("data")
            .join(variant)
            .join("loot.zlx");
        let monster_path = root
            .join("monsters")
            .join("data")
            .join(variant)
            .join("monsters.zox");
        let game_skill_path = root
            .join("skilltree")
            .join("data")
            .join(variant)
            .join("skilltree.zsx");
        let override_root = root
            .join("BepInEx")
            .join("config")
            .join("amione.SaS1Resalter");
        let override_skill_path = override_root
            .join("skilltree")
            .join("data")
            .join(variant)
            .join("skilltree.zsx");
        let using_override = override_skill_path.exists();
        let skill_path = if using_override {
            override_skill_path.clone()
        } else {
            game_skill_path.clone()
        };

        let loot =
            LootCatalog::load(&loot_path).map_err(|e| format!("{}: {e}", loot_path.display()))?;
        let loot_index = loot.name_index();
        self.loot_names = loot_index.clone();
        self.loot = Some(loot);
        let monsters =
            MonsterCatalog::load(&monster_path).map_err(|e| format!("{}: {e}", monster_path.display()))?;
        let monster_names: HashSet<String> =
            monsters.monsters.iter().map(|monster| monster.name.clone()).collect();
        self.monsters = Some(monsters);
        self.skilltree = SkillTreeCatalog::load(&skill_path).ok();
        if self.skilltree.is_none() && using_override {
            self.skilltree = SkillTreeCatalog::load(&game_skill_path).ok();
        }
        // Vanilla conversion limits always use the game's own skill tree file, not the override.
        match SkillTreeCatalog::load(&game_skill_path) {
            Ok(tree) => {
                self.vanilla_limits = Some(crate::convert::Sas1VanillaLimits::new(
                    enhanced,
                    loot_index
                        .into_iter()
                        .map(|(name, (category, position))| {
                            (name, (category as i32, position as i32))
                        })
                        .collect(),
                    tree.nodes.len(),
                    Some(monster_names),
                ));
                self.vanilla_limits_error = None;
            }
            Err(error) => {
                self.vanilla_limits = None;
                self.vanilla_limits_error =
                    Some(format!("{}: {error}", game_skill_path.display()));
            }
        }
        self.skilltree_ext = sas_parser::sas1::SkillTreeExtFile::default();
        self.skilltree_ext_error = None;
        self.charclasses = sas_parser::sas1::charclass::CharacterClassesFile::default();
        let charclass_path = override_root.join(sas_parser::sas1::charclass::CHARCLASS_FILE);
        if charclass_path.exists() {
            if let Ok(data) = std::fs::read(&charclass_path) {
                if let Ok(file) =
                    sas_parser::sas1::charclass::CharacterClassesFile::parse(&data)
                {
                    self.charclasses = file;
                }
            }
        }
        let ext_path = override_root.join("skilltree_ext.json");
        match std::fs::read(&ext_path) {
            Ok(data) => match sas_parser::sas1::SkillTreeExtFile::parse(&data) {
                Ok(ext) => self.skilltree_ext = ext,
                Err(error) => {
                    self.skilltree_ext_error =
                        Some(format!("skilltree_ext.json could not be read: {error}"));
                }
            },
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                self.skilltree_ext_error =
                    Some(format!("skilltree_ext.json could not be read: {error}"));
            }
            Err(_) => {}
        }
        let sheets = sprite::load_sheets(root)?;
        self.sheets = Some(sheets.clone());
        self.renderer = Some(SpriteRenderer::new(root, sheets));
        self.interface_texture = None;
        self.logosegs_texture = None;
        self.monster_textures.clear();
        self.monster_texture_failed.clear();
        self.creed_icons.clear();
        self.sheet_textures.clear();
        self.player_textures.clear();
        self.player_tile_failed.clear();
        self.root = Some(root.to_path_buf());
        self.enhanced = enhanced;
        self.status.clear();
        Ok(())
    }

    pub fn ensure_interface(&mut self, ctx: &egui::Context) {
        if self.interface_texture.is_some() && self.logosegs_texture.is_some() {
            return;
        }
        let Some(root) = &self.root else {
            return;
        };
        if self.interface_texture.is_none() {
            let path = root.join("Content").join("gfx").join("interface.xnb");
            if let Ok(image) =
                sas_parser::xnb_loader::load_texture_from_path(&path.display().to_string())
            {
                let width = image.width();
                let height = image.height();
                let color = ColorImage::from_rgba_unmultiplied(
                    [width as usize, height as usize],
                    &image.into_vec(),
                );
                self.interface_texture =
                    Some(ctx.load_texture("sas1_interface", color, TextureOptions::LINEAR));
            }
        }
        if self.logosegs_texture.is_none() {
            let path = root.join("Content").join("gfx").join("logosegs.xnb");
            if let Ok(image) =
                sas_parser::xnb_loader::load_texture_from_path(&path.display().to_string())
            {
                let width = image.width();
                let height = image.height();
                let color = ColorImage::from_rgba_unmultiplied(
                    [width as usize, height as usize],
                    &image.into_vec(),
                );
                self.logosegs_texture =
                    Some(ctx.load_texture("sas1_logosegs", color, TextureOptions::LINEAR));
            }
        }
    }

    pub fn monster_texture(
        &mut self,
        ctx: &egui::Context,
        cache_key: &str,
        def_name: &str,
        texture_name: &str,
    ) -> Option<TextureHandle> {
        if let Some(handle) = self.monster_textures.get(cache_key) {
            return Some(handle.clone());
        }
        let root = self.root.clone()?;
        let def = sprite::load_char_def(&root, def_name, self.enhanced).ok()?;
        let renderer = self.renderer.as_mut()?;
        let image = renderer.monster_preview(
            &def,
            if texture_name.is_empty() {
                None
            } else {
                Some(texture_name)
            },
            2.0,
        )?;
        let width = image.width();
        let height = image.height();
        let color = ColorImage::from_rgba_unmultiplied(
            [width as usize, height as usize],
            &image.into_vec(),
        );
        let handle = ctx.load_texture(
            format!("sas1_monster_{cache_key}"),
            color,
            TextureOptions::LINEAR,
        );
        self.monster_textures
            .insert(cache_key.to_string(), handle.clone());
        Some(handle)
    }

    fn render_player_image(
        &mut self,
        overrides: [i32; 7],
        scale: f32,
        view: Sas1PreviewView,
    ) -> Option<image::RgbaImage> {
        let root = self.root.clone()?;
        let def = sprite::load_char_def(&root, "skin", self.enhanced).ok()?;
        let skin = cosmetics::skin(overrides[0])?;
        let renderer = self.renderer.as_mut()?;
        let image = if view == Sas1PreviewView::Full {
            renderer.player_preview(
                &def,
                skin,
                overrides[1] == 1,
                overrides[2],
                overrides[4],
                overrides[3],
                overrides[5],
                overrides[6],
                scale,
            )?
        } else {
            renderer.player_head_preview(
                &def,
                skin,
                overrides[1] == 1,
                overrides[2],
                overrides[4],
                overrides[3],
                overrides[5],
                overrides[6],
                scale,
            )?
        };
        Some(if view == Sas1PreviewView::Face {
            face_crop(image)
        } else {
            image
        })
    }

    fn upload_preview(
        &mut self,
        ctx: &egui::Context,
        key: PlayerKey,
        view: Sas1PreviewView,
        zoom: u32,
    ) -> Option<TextureHandle> {
        if let Some(handle) = self.player_textures.get(&key) {
            return Some(handle.clone());
        }
        if self.player_textures.len() > 512 {
            self.player_textures.clear();
        }
        let overrides = [key.0, key.1, key.2, key.3, key.4, key.5, key.6];
        // Compose at native size, then nearest-upscale once. This matches the SaS2
        // preview pipeline and is much faster than rendering every tile at a float
        // scale with bilinear sampling.
        let image = self.render_player_image(overrides, 1.0, view)?;
        let image = upscale_nearest(&image, zoom);
        let width = image.width();
        let height = image.height();
        let color = ColorImage::from_rgba_unmultiplied(
            [width as usize, height as usize],
            &image.into_vec(),
        );
        let handle = ctx.load_texture(
            format!(
                "sas1_player_{}_{}_{}_{}_{}_{}_{}_{}_{}",
                key.0, key.1, key.2, key.3, key.4, key.5, key.6, key.7, key.8
            ),
            color,
            TextureOptions::LINEAR,
        );
        self.player_textures.insert(key, handle.clone());
        Some(handle)
    }

    pub fn player_view_texture(
        &mut self,
        ctx: &egui::Context,
        save: &sas1::SaveData,
        view: Sas1PreviewView,
    ) -> Option<TextureHandle> {
        let key = (
            save.cosmetics.skin_idx,
            save.cosmetics.skin_class,
            save.cosmetics.hair,
            save.cosmetics.hair_color,
            save.cosmetics.beard,
            save.cosmetics.beard_color,
            save.cosmetics.eye_color,
            view.key(),
            0,
        );
        self.upload_preview(ctx, key, view, 3)
    }

    pub fn tile_key(overrides: [i32; 7], view: Sas1PreviewView, scale_tag: u8) -> PlayerKey {
        (
            overrides[0],
            overrides[1],
            overrides[2],
            overrides[3],
            overrides[4],
            overrides[5],
            overrides[6],
            view.key(),
            scale_tag,
        )
    }

    pub fn player_tile_texture(
        &mut self,
        ctx: &egui::Context,
        overrides: [i32; 7],
        view: Sas1PreviewView,
        scale_tag: u8,
    ) -> Option<TextureHandle> {
        let key = Self::tile_key(overrides, view, scale_tag);
        self.upload_preview(ctx, key, view, 2)
    }

    fn sheet_texture(&mut self, ctx: &egui::Context, name: &str) -> Option<TextureHandle> {
        if let Some(handle) = self.sheet_textures.get(name) {
            return Some(handle.clone());
        }
        let root = self.root.clone()?;
        let path = root.join("Content").join("gfx").join(format!("{name}.xnb"));
        let image =
            sas_parser::xnb_loader::load_texture_from_path(&path.display().to_string()).ok()?;
        let width = image.width();
        let height = image.height();
        let color = ColorImage::from_rgba_unmultiplied(
            [width as usize, height as usize],
            &image.into_vec(),
        );
        let handle = ctx.load_texture(format!("sas1_sheet_{name}"), color, TextureOptions::LINEAR);
        self.sheet_textures.insert(name.to_string(), handle.clone());
        Some(handle)
    }

    pub fn creed_icon(&mut self, ctx: &egui::Context, creed: i32) -> Option<(TextureHandle, Rect)> {
        if creed <= 0 {
            return None;
        }
        if let Some(value) = self.creed_icons.get(&creed) {
            return Some(value.clone());
        }
        let img = {
            let loot = self.loot.as_ref()?;
            let category = loot.categories.get(4)?;
            let item = category.items.iter().find(|item| item.flags == creed)?;
            item.values.first().copied().unwrap_or(-1.0) as i32
        };
        if img < 0 {
            return None;
        }
        let handle = self.sheet_texture(ctx, "consumables")?;
        let size = handle.size_vec2();
        let uv = {
            let sheets = self.sheets.as_ref()?;
            let sheet = sheets.get("consumables")?;
            let cell = sheet.cells.get(img as usize)?.as_ref()?;
            if cell.width <= 0 || cell.height <= 0 {
                return None;
            }
            Rect::from_min_max(
                pos2(cell.x as f32 / size.x, cell.y as f32 / size.y),
                pos2(
                    (cell.x + cell.width) as f32 / size.x,
                    (cell.y + cell.height) as f32 / size.y,
                ),
            )
        };
        let value = (handle, uv);
        self.creed_icons.insert(creed, value.clone());
        Some(value)
    }

    /// A sanctuary preview from the game's fast travel atlas.
    pub fn sanctuary_preview(
        &mut self,
        ctx: &egui::Context,
        index: usize,
    ) -> Option<(TextureHandle, Rect)> {
        let handle = self.sheet_texture(ctx, "fasttravel")?;
        let uv = fast_travel_preview_uv(index, handle.size_vec2())?;
        Some((handle, uv))
    }
}

impl SaveEditor {
    /// Update the stored Salt and Sanctuary game path, persist it, and reload everything.
    pub fn set_sas1_game_path(&mut self, folder: PathBuf) {
        if sas_parser::detect_game_folder(&folder) != Some(Game::Sas1) {
            self.error_message =
                Some("This folder is not a Salt and Sanctuary game folder.".into());
            return;
        }
        self.config.sas1_game_path = Some(folder.clone());
        self.config.save(self.edition);
        if self.file_path.is_none() {
            self.active_game = Some(Game::Sas1);
        }
        let enhanced = self
            .sas1_slot
            .as_ref()
            .map(|slot| slot.save.is_enhanced)
            .unwrap_or(false);
        if let Err(error) = self.sas1.load_catalogs(&folder, enhanced) {
            self.sas1.status = error;
        }
    }

    pub fn choose_sas1_game_folder(&mut self) {
        if let Some(folder) = rfd::FileDialog::new().pick_folder() {
            self.set_sas1_game_path(folder);
        }
    }

    pub fn show_sas1_ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if self.sas1.root.is_none() {
            if let Some(path) = self.config.sas1_game_path.clone() {
                let enhanced = self
                    .sas1_slot
                    .as_ref()
                    .map(|slot| slot.save.is_enhanced)
                    .unwrap_or(false);
                let _ = self.sas1.load_catalogs(&path, enhanced);
            }
        }
        self.sas1.ensure_interface(&ctx);

        let Some(mut slot) = self.sas1_slot.take() else {
            ui.label("Open a Salt and Sanctuary or Sacrifice .slv save.");
            if ui.button("Open Save File").clicked() {
                self.load_requested = true;
            }
            return;
        };
        let mut save = slot.save;

        egui::Panel::top("tabs")
            .show_separator_line(false)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if let Some(tab) = self
                        .sas1_tab_history
                        .buttons(ui, self.config.tabs_font_size)
                    {
                        self.sas1.active_tab = tab;
                    }
                    crate::tabs::tab_bar(
                        ui,
                        self.config.tabs_font_size,
                        &mut self.sas1.active_tab,
                        &[
                            (Sas1Tab::Stats, "Stats"),
                            (Sas1Tab::Equipment, "Equipment"),
                            (Sas1Tab::SkillTree, "Skill Tree"),
                            (Sas1Tab::Cosmetics, "Cosmetics"),
                            (Sas1Tab::Flags, "Flags"),
                            (Sas1Tab::Bestiary, "Bestiary"),
                            (Sas1Tab::Creeds, "Creeds"),
                            (Sas1Tab::Sanctuaries, "Sanctuaries"),
                            (Sas1Tab::Salt, "Salt"),
                            (Sas1Tab::Randomizer, "Randomizer"),
                            (Sas1Tab::ConvertSave, "Convert modded to vanilla save"),
                        ],
                    );
                });
            });
        if !self.sas1.status.is_empty() {
            ui.label(&self.sas1.status);
        }
        ui.separator();

        match self.sas1.active_tab {
            Sas1Tab::Stats => {
                if crate::tabs::stats::sas1::stats(
                    ui,
                    &mut save,
                    self.sas1.skilltree.as_ref(),
                    &mut self.config,
                ) {
                    self.config_save_timer = 0.1;
                }
            }
            Sas1Tab::Equipment => {
                let mut backend = crate::items::sas1::Sas1Items {
                    save: &mut save,
                    catalog: self.sas1.loot.as_ref(),
                    names: &self.sas1.loot_names,
                    atlas: self.item_atlas.as_ref(),
                };
                if let Some(delay) = crate::tabs::equipment::show(
                    ui,
                    &mut self.equipment_ui,
                    &mut self.config,
                    &mut backend,
                ) {
                    self.config_save_timer = delay;
                }
            }
            Sas1Tab::SkillTree => {
                let mut backend = crate::skills::sas1::Sas1Tree {
                    save: &mut save,
                    state: &mut self.sas1,
                    atlas: self.item_atlas.as_ref(),
                };
                let outcome = crate::tabs::skilltree::show(
                    ui,
                    &mut self.skilltree_ui,
                    &mut self.config,
                    &mut backend,
                );
                if let Some(delay) = outcome.config_delay {
                    self.config_save_timer = delay;
                }
            }
            Sas1Tab::Cosmetics => {
                let mut backend = crate::looks::sas1::Sas1Looks::new(&mut save, &mut self.sas1);
                crate::tabs::cosmetics::show(ui, &self.config, &mut backend);
            }
            Sas1Tab::Flags => crate::tabs::flags::sas1::flags(ui, &mut save, &mut self.sas1),
            Sas1Tab::Bestiary => {
                let mut backend = crate::beasts::sas1::Sas1Beasts::new(&mut save, &mut self.sas1);
                if let Some(delay) = crate::tabs::bestiary::show(
                    ui,
                    &mut self.bestiary_ui,
                    &mut self.config,
                    &mut backend,
                    None,
                ) {
                    self.config_save_timer = delay;
                }
            }
            Sas1Tab::Creeds => crate::tabs::misc::sas1::creeds(ui, &mut save, &self.sas1),
            Sas1Tab::Sanctuaries => {
                crate::tabs::misc::sas1::sanctuaries(ui, &mut save, &mut self.sas1)
            }
            Sas1Tab::Salt => crate::tabs::misc::sas1::salt(ui, &mut save),
            Sas1Tab::Randomizer => crate::tabs::misc::sas1::randomizer(ui, &slot.randomizer),
            Sas1Tab::ConvertSave => {
                self.show_sas1_convert_save_ui(ui, &mut save, &mut slot.randomizer)
            }
        }

        if self.sas1.config_dirty {
            self.config_save_timer = 0.1;
            self.sas1.config_dirty = false;
        }
        slot.save = save;
        self.sas1_slot = Some(slot);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_travel_preview_uv_matches_the_game_atlas() {
        let size = egui::vec2(960.0, 1024.0);

        let first = fast_travel_preview_uv(0, size).unwrap();
        assert_eq!(first.min, egui::pos2(1.0 / 960.0, 1.0 / 1024.0));
        assert_eq!(first.max, egui::pos2(191.0 / 960.0, 127.0 / 1024.0));

        let second_row = fast_travel_preview_uv(5, size).unwrap();
        assert_eq!(second_row.min, egui::pos2(1.0 / 960.0, 129.0 / 1024.0));
        assert_eq!(second_row.max, egui::pos2(191.0 / 960.0, 255.0 / 1024.0));

        let last = fast_travel_preview_uv(39, size).unwrap();
        assert_eq!(last.min, egui::pos2(769.0 / 960.0, 897.0 / 1024.0));
        assert_eq!(last.max, egui::pos2(959.0 / 960.0, 1023.0 / 1024.0));

        assert_eq!(fast_travel_preview_uv(40, size), None);
        assert_eq!(fast_travel_preview_uv(0, egui::vec2(0.0, 0.0)), None);
    }
}
