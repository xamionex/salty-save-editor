use crate::skills::BackgroundCell;
use sas_parser::loot_catalog::LootCatalog;
use sas_parser::monster_catalog::MonsterCatalog;
use sas_parser::skilltree::SkillTreeCatalog;
use sas_parser::subflags::SubFlagDefCatalog;
use sas_parser::xtexture::XTextureRaw;
use std::fs;
use std::path::Path;

pub fn load_loot_catalog(game_path: &Path) -> Result<LootCatalog, String> {
    let loot_path = game_path.join("Loot").join("data").join("loot.zls");
    if !loot_path.exists() {
        return Err(format!("loot.zls not found in: {}", loot_path.display()));
    }
    let data = fs::read(&loot_path).map_err(|e| e.to_string())?;
    LootCatalog::load_from_bytes(&data).map_err(|e| e.to_string())
}

pub fn load_monster_catalog(game_path: &Path) -> Result<MonsterCatalog, String> {
    let monsters_path = game_path.join("Monsters").join("data").join("monsters.zms");
    if !monsters_path.exists() {
        return Err(format!(
            "monsters.zms not found in: {}",
            monsters_path.display()
        ));
    }
    let data = fs::read(&monsters_path).map_err(|e| e.to_string())?;
    MonsterCatalog::load_from_bytes(&data).map_err(|e| e.to_string())
}

pub fn load_skilltree_catalog(game_path: &Path) -> Result<SkillTreeCatalog, String> {
    let game_skill_path = game_path
        .join("SkillTree")
        .join("data")
        .join("skilltree.zsx");
    let override_path = game_path
        .join("BepInEx")
        .join("config")
        .join("amione.SaS2Resalter")
        .join("SkillTree")
        .join("data")
        .join("skilltree.zsx");
    let using_override = override_path.exists();
    let skilltree_path = if using_override {
        override_path.clone()
    } else {
        game_skill_path.clone()
    };
    if !skilltree_path.exists() {
        return Err(format!(
            "skilltree.zsx not found in: {}",
            skilltree_path.display()
        ));
    }
    match SkillTreeCatalog::load_from_path(&skilltree_path) {
        Ok(catalog) => Ok(catalog),
        Err(error) if using_override && game_skill_path.exists() => {
            SkillTreeCatalog::load_from_path(&game_skill_path)
                .map_err(|game_error| format!("{error}; game file also failed: {game_error}"))
        }
        Err(error) => Err(error),
    }
}

/// Cells of the SaS2 `logos` sheet used by the skill tree background image layers.
pub fn load_skilltree_background_cells(game_path: &Path) -> Vec<Option<BackgroundCell>> {
    let flags_path = game_path
        .join("Content")
        .join("gfx")
        .join("flagdefs.zfd");
    let logos_zsx = game_path
        .join("Content")
        .join("gfx")
        .join("logos.zsx");
    let Ok(flags) = SubFlagDefCatalog::load_from_path(&flags_path) else {
        return Vec::new();
    };
    let Ok(raw) = XTextureRaw::load_from_path(&logos_zsx, &flags) else {
        return Vec::new();
    };
    raw.cells
        .into_iter()
        .map(|cell| {
            cell.map(|cell| BackgroundCell {
                x: cell.src_rect.0,
                y: cell.src_rect.1,
                width: cell.src_rect.2,
                height: cell.src_rect.3,
                origin_x: cell.origin.0,
                origin_y: cell.origin.1,
            })
        })
        .collect()
}

pub fn load_skilltree_texture(
    game_path: &Path,
    ctx: &egui::Context,
) -> Result<egui::TextureHandle, String> {
    // Skill icons are on the main UI atlas
    let interface_xnb = game_path.join("Content").join("gfx").join("interface.xnb");
    if interface_xnb.exists() {
        let img = sas_parser::xnb_loader::load_texture_from_path(interface_xnb.to_str().unwrap())?;
        let width = img.width();
        let height = img.height();
        let pixels = img.into_vec();
        let size = [width as usize, height as usize];
        let color_image = egui::ColorImage::from_rgba_unmultiplied(size, &pixels);
        return Ok(ctx.load_texture("interface_atlas", color_image, Default::default()));
    }
    Err("interface.xnb not found".to_string())
}

/// Texture sheet for SaS2 skill tree background image layers.
pub fn load_skilltree_logos_texture(
    game_path: &Path,
    ctx: &egui::Context,
) -> Result<egui::TextureHandle, String> {
    let logos_xnb = game_path.join("Content").join("gfx").join("logos.xnb");
    if logos_xnb.exists() {
        let img = sas_parser::xnb_loader::load_texture_from_path(logos_xnb.to_str().unwrap())?;
        let width = img.width();
        let height = img.height();
        let pixels = img.into_vec();
        let size = [width as usize, height as usize];
        let color_image = egui::ColorImage::from_rgba_unmultiplied(size, &pixels);
        return Ok(ctx.load_texture("logos_atlas", color_image, Default::default()));
    }
    Err("logos.xnb not found".to_string())
}
