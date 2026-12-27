use egui::{Rect, TextureHandle, pos2};
use sas_parser::loot_catalog::LootDef;
use sas_parser::sprite::assemble_monster_sprite;
use sas_parser::subflags::SubFlagDefCatalog;
use sas_parser::xnb_loader::load_texture_from_path;
use sas_parser::xtexture::XTextureMeta;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;

/// How icons are laid out inside items.xnb. Both games use 128x128 tiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AtlasLayout {
    /// One 32-wide grid of tiles.
    Sas2,
    /// Blocks of 512 tiles, each block 16 tiles wide, placed side by side.
    Sas1,
}

/// The item icon atlas loaded from items.xnb.
pub struct ItemAtlas {
    pub texture: TextureHandle,
    pub width: u32,
    pub height: u32,
    pub layout: AtlasLayout,
}

impl ItemAtlas {
    /// Load the Salt and Sacrifice atlas.
    pub fn load(game_path: &Path, ctx: &egui::Context) -> Result<Self, String> {
        Self::load_with_layout(game_path, ctx, AtlasLayout::Sas2)
    }

    pub fn load_with_layout(
        game_path: &Path,
        ctx: &egui::Context,
        layout: AtlasLayout,
    ) -> Result<Self, String> {
        let path = game_path.join("Content").join("gfx").join("items.xnb");
        if !path.exists() {
            return Err(format!("items.xnb not found at {}", path.display()));
        }

        let img = load_texture_from_path(path.to_str().unwrap())?;
        let width = img.width();
        let height = img.height();
        let pixels = img.into_vec();
        let size = [width as usize, height as usize];
        let color_image = egui::ColorImage::from_rgba_unmultiplied(size, &pixels);
        let name = match layout {
            AtlasLayout::Sas2 => "items_atlas",
            AtlasLayout::Sas1 => "sas1_items_atlas",
        };
        let texture = ctx.load_texture(name, color_image, Default::default());

        Ok(Self {
            texture,
            width,
            height,
            layout,
        })
    }

    /// Returns the UV rect for an icon index, or None when the index is negative or outside the atlas.
    pub fn uv(&self, img: i32) -> Option<Rect> {
        if img < 0 {
            return None;
        }
        let img = img as u32;
        let (x, y) = match self.layout {
            AtlasLayout::Sas2 => ((img % 32) * 128, (img / 32) * 128),
            AtlasLayout::Sas1 => (
                (img % 512 % 16) * 128 + (img / 512) * 2048,
                (img % 512 / 16) * 128,
            ),
        };
        // SaS2 has never been range checked, so keep its behaviour as it was.
        if self.layout == AtlasLayout::Sas1 && (x + 128 > self.width || y + 128 > self.height) {
            return None;
        }
        let w = self.width as f32;
        let h = self.height as f32;

        Some(Rect::from_min_max(
            pos2(x as f32 / w, y as f32 / h),
            pos2((x + 128) as f32 / w, (y + 128) as f32 / h),
        ))
    }

    /// Returns the UV rect for the given loot definition's icon, or None if the item has no icon (img < 0).
    pub fn icon_uv(&self, def: &LootDef) -> Option<Rect> {
        self.uv(def.img)
    }
}

const MAX_UPLOADS_PER_FRAME: usize = 4;

pub struct MonsterTextureCache {
    textures: HashMap<String, TextureHandle>,
    loading_complete: bool,
    pending_receiver: Option<mpsc::Receiver<(String, Vec<u8>, u32, u32)>>,
    total_textures: usize,
    loaded_textures: usize,
    assembled_cache: HashMap<(String, String), TextureHandle>,
    game_path: Option<PathBuf>,
    xtexture_meta: Option<HashMap<String, XTextureMeta>>,
}

impl MonsterTextureCache {
    pub fn new() -> Self {
        Self {
            textures: HashMap::new(),
            loading_complete: false,
            pending_receiver: None,
            total_textures: 0,
            loaded_textures: 0,
            assembled_cache: HashMap::new(),
            game_path: None,
            xtexture_meta: None,
        }
    }

    pub(crate) fn set_game_path(&mut self, game_path: &Path) {
        self.game_path = Some(game_path.to_path_buf());

        // Load sprite-cell metadata so assemble_monster_sprite can use the real srcRect / origin for each tile rather than assuming a 128x128 grid.
        let flagdefs_path = game_path.join("Content").join("gfx").join("flagdefs.zfd");
        let master_path = game_path.join("Content").join("gfx").join("master.zcm");

        match SubFlagDefCatalog::load_from_path(&flagdefs_path) {
            Err(e) => eprintln!("[atlas] Failed to load flagdefs.zfd: {}", e),
            Ok(flag_defs) => {
                match XTextureMeta::load_all_from_master_path(&master_path, &flag_defs) {
                    Err(e) => eprintln!("[atlas] Failed to load master.zcm: {}", e),
                    Ok(meta_map) => self.xtexture_meta = Some(meta_map),
                }
            }
        }
    }

    pub fn is_loading(&self) -> bool {
        !self.loading_complete && self.pending_receiver.is_some()
    }

    /// Kick off a background thread that loads all unique texture filenames.
    pub fn start_preload(&mut self, game_path: &Path, texture_names: Vec<String>) {
        // Collect unique names
        let mut unique = texture_names;
        unique.sort();
        unique.dedup();
        self.total_textures = unique.len();

        let (tx, rx) = mpsc::channel();
        self.pending_receiver = Some(rx);

        let game_path_owned = game_path.to_path_buf();
        thread::spawn(move || {
            for name in unique {
                let path = game_path_owned
                    .join("Content")
                    .join("gfx")
                    .join(format!("{}.xnb", name));
                if !path.exists() {
                    continue;
                }
                if let Ok(img) = load_texture_from_path(path.to_str().unwrap()) {
                    let width = img.width();
                    let height = img.height();
                    let data = img.into_vec(); // consumes img
                    // Send to UI thread via channel
                    if tx.send((name, data, width, height)).is_err() {
                        break;
                    }
                }
            }
        });

        // We'll receive the raw data on the UI thread later.
        // Store the receiver so we can poll it each frame.
    }

    pub fn update(&mut self, ctx: &egui::Context) {
        let mut processed = 0;
        if let Some(rx) = &self.pending_receiver {
            loop {
                if processed >= MAX_UPLOADS_PER_FRAME {
                    break;
                }
                match rx.try_recv() {
                    Ok((name, data, w, h)) => {
                        processed += 1;
                        let ci = egui::ColorImage::from_rgba_unmultiplied(
                            [w as usize, h as usize],
                            &data,
                        );
                        let tex = ctx.load_texture(
                            format!("monster_tex_{}", name),
                            ci,
                            Default::default(),
                        );
                        self.textures.insert(name, tex);
                        self.loaded_textures += 1;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        self.loading_complete = true;
                        self.pending_receiver = None;
                        break;
                    }
                }
            }
        }
    }

    /// Progress as (loaded, total). Returns None if nothing is loading.
    pub fn progress(&self) -> Option<(usize, usize)> {
        if !self.loading_complete && self.pending_receiver.is_some() && self.total_textures > 0 {
            Some((self.loaded_textures, self.total_textures))
        } else {
            None
        }
    }

    pub fn get_or_assemble(
        &mut self,
        ctx: &egui::Context,
        def_name: &str,
        texture_name: &str,
    ) -> Option<TextureHandle> {
        let game_path = self.game_path.as_ref()?.clone();
        let key = (def_name.to_string(), texture_name.to_string());

        if let Some(tex) = self.assembled_cache.get(&key) {
            return Some(tex.clone());
        }

        let tex_meta = self
            .xtexture_meta
            .as_ref()
            .and_then(|m| m.get(texture_name));

        match assemble_monster_sprite(&game_path, def_name, texture_name, tex_meta) {
            Some(img) => {
                let (w, h) = (img.width() as usize, img.height() as usize);
                let pixels = img.into_vec();
                let ci = egui::ColorImage::from_rgba_unmultiplied([w, h], &pixels);
                let tex = ctx.load_texture(
                    format!("assembled_{}_{}", def_name, texture_name),
                    ci,
                    Default::default(),
                );
                self.assembled_cache.insert(key, tex.clone());
                Some(tex)
            }
            None => {
                eprintln!(
                    "Failed to assemble monster sprite for {}/{}, falling back to raw first tile",
                    def_name, texture_name
                );
                let raw = self.textures.get(texture_name)?;
                eprintln!("Returning raw texture (full sheet) as fallback");
                Some(raw.clone())
            }
        }
    }
}
