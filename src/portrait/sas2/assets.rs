//! Texture sheets with their cell data, and sub flag lookups.

use image::RgbaImage;
use sas_parser::subflags::SubFlagDefCatalog;
use sas_parser::xnb_loader::load_texture_from_path;
use sas_parser::xtexture::{MasterTextures, XSpriteRaw, XSubFlagRaw};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

pub struct Sheet {
    pub cells: Vec<Option<XSpriteRaw>>,
    pub image: RgbaImage,
}

impl Sheet {
    pub fn cell(&self, index: i32) -> Option<&XSpriteRaw> {
        self.cells.get(usize::try_from(index).ok()?)?.as_ref()
    }
}

pub struct Assets {
    game_path: PathBuf,
    master: MasterTextures,
    pub flags: SubFlagDefCatalog,
    sheets: HashMap<String, Option<Arc<Sheet>>>,
}

impl Assets {
    pub fn new(game_path: PathBuf, master: MasterTextures, flags: SubFlagDefCatalog) -> Self {
        Self {
            game_path,
            master,
            flags,
            sheets: HashMap::new(),
        }
    }

    pub fn has_texture(&self, name: &str) -> bool {
        self.master.get(name).is_some()
    }

    /// The sheet of a texture, or None when the game folder lacks it.
    pub fn sheet(&mut self, name: &str) -> Option<Arc<Sheet>> {
        if !self.sheets.contains_key(name) {
            let sheet = self.load(name).map(Arc::new);
            self.sheets.insert(name.to_string(), sheet);
        }
        self.sheets.get(name)?.clone()
    }

    fn load(&self, name: &str) -> Option<Sheet> {
        let texture = self.master.get(name)?;
        let path = self
            .game_path
            .join("Content")
            .join("gfx")
            .join(format!("{name}.xnb"));
        match load_texture_from_path(path.to_str()?) {
            Ok(image) => Some(Sheet {
                cells: texture.cells.clone(),
                image,
            }),
            Err(error) => {
                eprintln!("[portrait] Failed to load texture {name}: {error}");
                None
            }
        }
    }
}

/// The meta kind of a sub flag's def.
pub fn meta(flags: &SubFlagDefCatalog, sub: &XSubFlagRaw) -> i32 {
    flags
        .defs
        .get(sub.flag_def_idx as usize)
        .map_or(0, |d| d.meta)
}

/// The item name of a sub flag of the named def, such as "Ears" of "Face" or "-Thigh" of "Character".
pub fn item<'a>(flags: &'a SubFlagDefCatalog, sub: &XSubFlagRaw, def: &str) -> Option<&'a str> {
    let found = flags.defs.get(sub.flag_def_idx as usize)?;
    if found.name != def {
        return None;
    }
    found
        .item_list
        .get(usize::try_from(sub.index0).ok()?)
        .map(|(name, _)| name.as_str())
}

/// Set index and cell reference of a physics sub flag, as CharPhysicsSet.ProcessTexture reads them.
pub fn link_indices(flags: &SubFlagDefCatalog, sub: &XSubFlagRaw) -> (i32, i32) {
    let Some(def) = flags.defs.get(sub.flag_def_idx as usize) else {
        return (-1, -1);
    };
    let is_set = |t| t == 1 || t == 2;
    let set = if is_set(def.index_type0) {
        sub.index0
    } else if is_set(def.index_type1) {
        sub.index1
    } else {
        -1
    };
    let cell = if def.index_type0 == 3 {
        sub.index0
    } else if def.index_type1 == 3 {
        sub.index1
    } else {
        -1
    };
    (set, cell)
}
