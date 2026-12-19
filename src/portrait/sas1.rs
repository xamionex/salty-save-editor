//! Salt and Sanctuary portraits, drawn the way the game's `CharDraw.Draw` draws the load screen characters.

mod cloth;
mod pose;
mod raster;

use super::{CANVAS, ORIGIN, Portrait, PortraitFrame};
use cloth::{CapeKind, Cloth, TICK};
use image::RgbaImage;
use pose::PosedPart;
use raster::{Sprite, Vec2, draw_sprite, draw_triangle};
use sas_parser::sas1::cosmetics::{self, SkinDef};
use sas_parser::sas1::sprite::{load_char_def, load_sheets};
use sas_parser::sas1::texture_sheet::{SpriteCell, TextureSheetCatalog};
use sas_parser::sas1::{
    Cosmetics, EquippedLoot, LootCatalog, LootDef, MonsterCatalog, Sas1CharDef, SaveData,
};
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const WEAPONS: usize = 0;
const SHIELDS: usize = 1;
const ARMOR: usize = 2;
/// Offhand catalog indices from here on are weapons held in the second hand.
const OFFHAND_WEAPON: i32 = 128;

/// Loot, char def and body shading of one data set, Classic or Enhanced.
struct DataSet {
    loot: LootCatalog,
    body: Sas1CharDef,
    fade_layers: bool,
}

/// Renderer for one game folder. It holds no UI state, so it can run on a worker thread.
pub struct Sas1Portraits {
    root: PathBuf,
    sheets: TextureSheetCatalog,
    images: HashMap<String, Option<Arc<RgbaImage>>>,
    data: HashMap<bool, Result<Arc<DataSet>, String>>,
}

/// A sheet cell together with its decoded sheet.
struct Cell {
    image: Arc<RgbaImage>,
    cell: SpriteCell,
}

impl Cell {
    fn source(&self) -> (f32, f32, f32, f32) {
        let cell = &self.cell;
        (
            cell.x as f32,
            cell.y as f32,
            cell.width as f32,
            cell.height as f32,
        )
    }

    fn origin(&self) -> Vec2 {
        (
            self.cell.origin_x - self.cell.x as f32,
            self.cell.origin_y - self.cell.y as f32,
        )
    }
}

/// How the body part being drawn is placed, after mirroring and animation.
#[derive(Clone, Copy)]
struct Placement {
    position: Vec2,
    rotation: f32,
    scale: Vec2,
    /// The game's `flag23`: the part is drawn unmirrored.
    facing: bool,
    shade: f32,
}

impl Placement {
    /// The sprite of a body layer: the cell is mirrored unless the part is facing.
    fn body(&self, cell: &Cell, tint: [f32; 3]) -> Sprite {
        let mut origin = cell.origin();
        if !self.facing {
            origin.0 = cell.cell.width as f32 - origin.0;
        }
        Sprite {
            source: cell.source(),
            position: (ORIGIN.0 + self.position.0, ORIGIN.1 + self.position.1),
            origin,
            rotation: self.rotation,
            scale: self.scale,
            flip: !self.facing,
            tint: [
                tint[0] * self.shade,
                tint[1] * self.shade,
                tint[2] * self.shade,
                1.0,
            ],
        }
    }
}

fn put(canvas: &mut RgbaImage, cell: &Cell, sprite: Sprite) {
    draw_sprite(canvas, &cell.image, &sprite);
}

fn entry(loot: &LootCatalog, category: usize, index: i32) -> Option<&LootDef> {
    let index = usize::try_from(index).ok()?;
    loot.categories.get(category)?.items.get(index)
}

/// The weapon, shield and two handed state of the active loadout.
struct Loadout<'a> {
    weapon: Option<&'a LootDef>,
    offhand: EquippedLoot,
    offhand_weapon: Option<&'a LootDef>,
    shield: Option<&'a LootDef>,
    other_shield: Option<&'a LootDef>,
    two_handed: bool,
    sword_and_shield: bool,
}

fn uses_shield(loot: &LootCatalog, slots: &[EquippedLoot]) -> bool {
    match entry(loot, WEAPONS, slots[0].catalog_idx).map(|weapon| weapon.loot_type) {
        Some(8 | 9 | 10 | 14 | 15) => false,
        Some(18) => slots[1].category != 4,
        _ => true,
    }
}

impl<'a> Loadout<'a> {
    fn new(loot: &'a LootCatalog, save: &SaveData) -> Option<Self> {
        let equipment = &save.equipment;
        let active = equipment.loadout_idx.clamp(0, 1) as usize;
        let slots = |index: usize| equipment.loadout.get(index * 3..index * 3 + 3);
        let current = slots(active)?;
        let other = slots(1 - active)?;
        let offhand = current[1].clone();
        let sword_and_shield = uses_shield(loot, current);
        let held_shield = |slot: &EquippedLoot| {
            (slot.catalog_idx < OFFHAND_WEAPON && slot.category != 4)
                .then(|| entry(loot, SHIELDS, slot.catalog_idx))
                .flatten()
        };
        let torch = entry(loot, SHIELDS, offhand.catalog_idx).is_some_and(|def| def.loot_type == 4);
        let shield = if torch || !sword_and_shield {
            None
        } else {
            held_shield(&offhand)
        };
        Some(Self {
            weapon: entry(loot, WEAPONS, current[0].catalog_idx),
            offhand_weapon: entry(loot, WEAPONS, offhand.catalog_idx - OFFHAND_WEAPON)
                .filter(|_| offhand.catalog_idx >= OFFHAND_WEAPON),
            offhand,
            shield,
            other_shield: uses_shield(loot, other)
                .then(|| held_shield(&other[1]))
                .flatten(),
            two_handed: equipment.two_handed.get(active).copied().unwrap_or(false),
            sword_and_shield,
        })
    }

    /// The shield carried on the back or front: the active one, else the other loadout's.
    fn stowed_shield(&self) -> Option<&'a LootDef> {
        self.shield
            .or(self.other_shield)
            .filter(|shield| shield.loot_type != 4)
    }
}

/// Which gear flags need cloth.
struct Flags {
    robe: bool,
    cape: Option<CapeKind>,
    coat: bool,
    two_cloths: bool,
}

impl Flags {
    fn new(armor: Option<&LootDef>, boots: Option<&LootDef>) -> Self {
        let flags = armor.map_or(0, |def| def.flags);
        let cape = match flags {
            5 | 6 | 14 | 15 => Some(CapeKind::Cape),
            7 | 8 => Some(CapeKind::Scarf),
            9 | 10 | 12 | 13 => Some(CapeKind::Coat),
            _ => None,
        };
        Self {
            robe: matches!(flags, 1 | 16) || matches!(boots.map(|def| def.flags), Some(1 | 16)),
            cape,
            coat: matches!(flags, 9 | 10 | 12 | 13),
            two_cloths: matches!(flags, 12..=15),
        }
    }
}

/// The six robe mesh points: feet, knees, hips, two each.
#[derive(Default)]
struct Robe {
    points: [Vec2; 6],
    shade: [f32; 6],
    feet: usize,
    knees: usize,
    hips: usize,
}

impl Robe {
    fn add(&mut self, part: i32, position: Vec2, shade: f32) {
        let (start, count) = match part {
            39 | 40 | 46 => (4, &mut self.hips),
            41 | 42 | 47 => (2, &mut self.knees),
            43..=45 => (0, &mut self.feet),
            _ => return,
        };
        if *count < 2 {
            self.points[start + *count] = position;
            self.shade[start + *count] = shade;
            *count += 1;
        }
    }
}

struct Outfit<'a> {
    skin: &'a SkinDef,
    female: bool,
    boots: Option<&'a LootDef>,
    armor: Option<&'a LootDef>,
    gloves: Option<&'a LootDef>,
    helm: Option<&'a LootDef>,
    smallclothes_boots: Option<&'a LootDef>,
    smallclothes_armor: Option<&'a LootDef>,
}

impl<'a> Outfit<'a> {
    fn new(loot: &'a LootCatalog, save: &SaveData) -> Option<Self> {
        let cosmetics = &save.cosmetics;
        let skin = cosmetics::skin(cosmetics.skin_idx).or_else(|| cosmetics::skin(0))?;
        let worn = |slot: &EquippedLoot| entry(loot, ARMOR, slot.catalog_idx);
        let named = |name: &str| {
            loot.categories
                .get(ARMOR)?
                .items
                .iter()
                .find(|def| def.name == name)
        };
        Some(Self {
            skin,
            female: cosmetics.skin_class == 1,
            boots: worn(&save.equipment.boots),
            armor: worn(&save.equipment.armor),
            gloves: worn(&save.equipment.gloves),
            helm: worn(&save.equipment.helm),
            smallclothes_boots: named("smallclothes_boots"),
            smallclothes_armor: named("smallclothes_armor"),
        })
    }

    /// The sheet of a worn item, using the female variant where the game has one.
    fn texture(&self, def: &LootDef, female_flags: &[i32]) -> String {
        if self.female && female_flags.contains(&def.flags) {
            format!("{}2", def.texture)
        } else {
            def.texture.clone()
        }
    }

    /// Sheet names of the six layers drawn over each body part: boots, armor, gloves, beard, hair and helm.
    fn layers(&self, cosmetics: &Cosmetics) -> [Option<String>; 6] {
        const ARMOR_VARIANTS: [i32; 7] = [3, 6, 8, 10, 16, 13, 15];
        let helm_flags = self.helm.map(|def| def.flags);
        let boots = match self.boots {
            Some(def) => Some(self.texture(def, &[3])),
            None => self.smallclothes_boots.map(|def| def.texture.clone()),
        };
        let armor = match self.armor {
            Some(def) => Some(self.texture(def, &ARMOR_VARIANTS)),
            None if self.female => self.smallclothes_armor.map(|def| def.texture.clone()),
            None => None,
        };
        let gloves = self.gloves.map(|def| self.texture(def, &[3]));
        let beard = usize::try_from(cosmetics.beard)
            .ok()
            .filter(|index| *index > 0)
            .and_then(|index| cosmetics::BEARDS.get(index))
            .and_then(|beard| match helm_flags {
                _ if beard.texture.is_none() => None,
                Some(2) => None,
                Some(4) => beard.base_texture,
                _ => beard.texture,
            });
        let hair = usize::try_from(cosmetics.hair)
            .ok()
            .filter(|index| *index > 0)
            .and_then(|index| cosmetics::HAIR.get(index))
            .and_then(|hair| {
                let full = hair.texture?;
                Some(match helm_flags {
                    None | Some(2) => full,
                    Some(11) => hair.hat_texture.or(hair.base_texture).unwrap_or(full),
                    Some(_) => hair.base_texture.unwrap_or(full),
                })
            });
        [
            boots,
            armor,
            gloves,
            beard.map(str::to_string),
            hair.map(str::to_string),
            self.helm.map(|def| def.texture.clone()),
        ]
    }
}

impl Sas1Portraits {
    pub fn load(game_path: &Path) -> Result<Self, String> {
        Ok(Self {
            root: game_path.to_path_buf(),
            sheets: load_sheets(game_path)?,
            images: HashMap::new(),
            data: HashMap::new(),
        })
    }

    fn data(&mut self, enhanced: bool) -> Result<Arc<DataSet>, String> {
        let root = &self.root;
        self.data
            .entry(enhanced)
            .or_insert_with(|| {
                let variant = if enhanced { "enhanced" } else { "classic" };
                let loot =
                    LootCatalog::load(&root.join("loot/data").join(variant).join("loot.zlx"))
                        .map_err(|error| error.to_string())?;
                let monsters = MonsterCatalog::load(
                    &root
                        .join("monsters/data")
                        .join(variant)
                        .join("monsters.zox"),
                )
                .map_err(|error| error.to_string())?;
                let fade_layers = monsters
                    .monsters
                    .iter()
                    .find(|monster| monster.name == "hero")
                    .is_some_and(|monster| monster.fade_layer);
                let body = load_char_def(root, "skin", enhanced)?;
                Ok(Arc::new(DataSet {
                    loot,
                    body,
                    fade_layers,
                }))
            })
            .clone()
    }

    fn image(&mut self, sheet: &str) -> Option<Arc<RgbaImage>> {
        let root = &self.root;
        self.images
            .entry(sheet.to_string())
            .or_insert_with(|| {
                let path = root.join("Content/gfx").join(format!("{sheet}.xnb"));
                sas_parser::xnb_loader::load_texture_from_path(&path.display().to_string())
                    .ok()
                    .map(Arc::new)
            })
            .clone()
    }

    fn cell(&mut self, sheet: &str, index: i32) -> Option<Cell> {
        let cell = self
            .sheets
            .get(sheet)?
            .cells
            .get(usize::try_from(index).ok()?)?
            .clone()?;
        Some(Cell {
            image: self.image(sheet)?,
            cell,
        })
    }

    /// Index of the cell of a gear sheet that covers the body part `body`.
    fn layer_cell(&self, sheet: &str, body: i32) -> Option<i32> {
        self.sheets
            .get(sheet)?
            .cells
            .iter()
            .rposition(|cell| {
                cell.as_ref()
                    .is_some_and(|cell| cell.char_ref > 0 && cell.flags == body)
            })
            .map(|index| index as i32)
    }

    fn cell_with_flags(&mut self, sheet: &str, flags: i32) -> Option<Cell> {
        let index = self
            .sheets
            .get(sheet)?
            .cells
            .iter()
            .position(|cell| cell.as_ref().is_some_and(|cell| cell.flags == flags))?;
        self.cell(sheet, index as i32)
    }

    pub fn render(&mut self, save: &SaveData) -> Result<Portrait, String> {
        let data = self.data(save.is_enhanced)?;
        let outfit = Outfit::new(&data.loot, save).ok_or("Unknown skin")?;
        let loadout = Loadout::new(&data.loot, save).ok_or("No loadout")?;
        let animation = pose::idle_animation(
            loadout.weapon.map(|weapon| weapon.loot_type),
            loadout.two_handed,
        );
        let steps = pose::idle_steps(&data.body, animation);
        if steps.is_empty() {
            return Err("The character has no idle animation".into());
        }
        let flags = Flags::new(outfit.armor, outfit.boots);
        let mut cloths = match flags.cape {
            Some(kind) if flags.two_cloths => vec![Cloth::new(kind, false), Cloth::new(kind, true)],
            Some(kind) => vec![Cloth::new(kind, false)],
            None => Vec::new(),
        };

        // Let the cloth settle and catch up with the motion before any frame is kept.
        if !cloths.is_empty() {
            for step in steps.iter().cycle().take(steps.len() * 3 + 120) {
                advance(&mut cloths, &step.parts, step.seconds);
            }
        }

        let frames = steps
            .into_iter()
            .map(|step| {
                advance(&mut cloths, &step.parts, step.seconds);
                let mut canvas = RgbaImage::new(CANVAS.0, CANVAS.1);
                let scene = Scene {
                    data: &data,
                    save,
                    outfit: &outfit,
                    loadout: &loadout,
                    flags: &flags,
                    cloths: &cloths,
                };
                self.draw(&mut canvas, &scene, &step.parts);
                PortraitFrame {
                    image: canvas,
                    seconds: step.seconds,
                }
            })
            .collect();
        Ok(Portrait::from_canvas_frames(frames))
    }
}

/// Hang the cloth from the torso parts of this pose and simulate it for `seconds`.
fn advance(cloths: &mut [Cloth], parts: &[PosedPart], seconds: f32) {
    let torso = parts.iter().rfind(|part| (12..=17).contains(&part.idx));
    let Some(torso) = torso else {
        return;
    };
    let ticks = (seconds / TICK).round().max(1.0) as u32;
    for cloth in cloths {
        cloth.attach(torso.location, torso.rotation, torso.facing(), torso.idx);
        for _ in 0..ticks {
            cloth.step();
        }
    }
}

struct Scene<'a> {
    data: &'a DataSet,
    save: &'a SaveData,
    outfit: &'a Outfit<'a>,
    loadout: &'a Loadout<'a>,
    flags: &'a Flags,
    cloths: &'a [Cloth],
}

/// What is still to be drawn between the body parts of the current frame.
struct Pending {
    cape_front: bool,
    cape_back: bool,
    surcoat: bool,
}

impl Sas1Portraits {
    fn draw(&mut self, canvas: &mut RgbaImage, scene: &Scene, parts: &[PosedPart]) {
        let loadout = scene.loadout;
        let has = |range: std::ops::Range<i32>| parts.iter().any(|part| range.contains(&part.idx));
        let torso = parts.iter().rposition(|part| (12..=15).contains(&part.idx));
        let free_hand = !has(384..512)
            || loadout.two_handed
            || loadout.weapon.is_some_and(|weapon| weapon.loot_type == 10)
            || loadout.offhand.catalog_idx >= OFFHAND_WEAPON
            || (loadout.offhand.category == 1
                && entry(&scene.data.loot, SHIELDS, loadout.offhand.catalog_idx)
                    .is_some_and(|def| def.loot_type == 4));
        let shield_on_front = free_hand;
        let shield_on_back = free_hand && torso.is_some();
        let weapon_on_back = !has(256..384);
        let has_cape = !scene.cloths.is_empty();

        // The hand holding a second weapon is the parent of the parts a shield would use.
        let offhand_part = loadout.offhand_weapon.and_then(|weapon| {
            parts
                .iter()
                .rfind(|part| (384..512).contains(&part.idx) && part.parent > -1)
                .map(|part| part.parent as usize)
                .or_else(|| {
                    (weapon.loot_type == 15)
                        .then(|| parts.iter().position(|part| matches!(part.idx, 22 | 28)))
                        .flatten()
                })
        });
        let layers = scene.outfit.layers(&scene.save.cosmetics);
        let robe_part = parts
            .iter()
            .rposition(|part| matches!(part.idx, 14..=17 | 39..=42));
        let mut robe = Robe::default();
        for (index, part) in parts.iter().enumerate() {
            if scene.flags.robe && part.idx >= 0 {
                robe.add(part.idx, part.location, shade(index, true));
            }
        }

        let mut pending = Pending {
            cape_front: has_cape && scene.flags.coat,
            cape_back: has_cape,
            surcoat: has_cape && scene.cloths.len() > 1,
        };
        let behind = torso.filter(|_| shield_on_back || weapon_on_back || has_cape);
        let order = behind
            .map(|index| (index, true))
            .into_iter()
            .chain((0..parts.len()).map(|index| (index, false)));

        for (index, is_behind) in order {
            let part = &parts[index];
            if part.idx < 0 {
                continue;
            }
            let placement = Placement {
                position: part.location,
                rotation: part.rotation,
                scale: (part.scaling.0 * 0.5, part.scaling.1 * 0.5),
                facing: part.facing(),
                shade: shade(index, scene.data.fade_layers),
            };
            match part.idx {
                0..256 if is_behind => {
                    if shield_on_back {
                        self.back_shield(canvas, scene, &placement, part.idx);
                    }
                    if weapon_on_back {
                        self.back_weapon(canvas, scene, &placement, part.idx);
                    }
                    if has_cape {
                        self.cape(canvas, scene, false, false, false);
                    }
                }
                0..256 => {
                    if Some(index) == offhand_part {
                        self.offhand_weapon(canvas, scene, &placement, part.idx);
                    }
                    self.body_part(canvas, scene, &placement, part.idx, &layers);
                    if scene.flags.robe && Some(index) == robe_part {
                        if let Some(sheet) = &layers[0] {
                            self.robe(canvas, sheet, &robe);
                        }
                    }
                    if has_cape && Some(index) == robe_part {
                        if scene.flags.coat && pending.cape_back {
                            self.cape(canvas, scene, true, true, false);
                            pending.cape_back = false;
                        }
                    }
                    if pending.surcoat && matches!(part.idx, 12..=17) {
                        if matches!(part.idx, 12..=15) {
                            self.cape(canvas, scene, true, false, true);
                        }
                        pending.surcoat = false;
                    }
                    if matches!(part.idx, 14 | 15) && pending.cape_back && !scene.flags.coat {
                        self.cape(canvas, scene, true, true, false);
                        pending.cape_back = false;
                    }
                    if matches!(part.idx, 16 | 17) {
                        if pending.cape_back && !scene.flags.coat {
                            self.cape(canvas, scene, true, false, false);
                            pending.cape_back = false;
                        }
                        if shield_on_front || loadout.two_handed {
                            self.front_shield(canvas, scene, &placement, part.idx);
                        }
                    }
                }
                256..384 => self.held_weapon(canvas, scene, &placement, part.idx - 256),
                384..512 => {
                    if offhand_part.is_none() && !loadout.two_handed && loadout.sword_and_shield {
                        self.held_shield(canvas, scene, &placement, part.idx - 384);
                    }
                }
                _ => {}
            }
        }
        // Coats hang in front of everything that was drawn before the legs.
        if pending.cape_front && pending.cape_back {
            self.cape(canvas, scene, true, true, false);
        }
    }

    /// The skin, face and worn layers of one body part.
    fn body_part(
        &mut self,
        canvas: &mut RgbaImage,
        scene: &Scene,
        placement: &Placement,
        body: i32,
        layers: &[Option<String>; 6],
    ) {
        let outfit = scene.outfit;
        let cosmetic = &scene.save.cosmetics;
        let (skin_sheet, eye_sheet) = if outfit.female {
            (outfit.skin.female_texture, outfit.skin.female_eye_texture)
        } else {
            (outfit.skin.male_texture, outfit.skin.male_eye_texture)
        };
        if let Some(cell) = self.cell(skin_sheet, body) {
            put(canvas, &cell, placement.body(&cell, [1.0; 3]));
        }
        let hair_color = cosmetics::hair_color(cosmetic.hair_color);
        let hair_tint = hair_color.map_or([1.0; 3], |color| [color.r, color.g, color.b]);
        if body < 3 {
            if let Some(cell) = self.cell(eye_sheet, 32 + body) {
                self.mouth(canvas, &cell, placement, body);
            }
        }
        if body < 5 {
            let eye = cosmetics::eye_color(cosmetic.eye_color);
            if let (Some(cell), Some(color)) = (self.cell(eye_sheet, body * 3), eye) {
                put(
                    canvas,
                    &cell,
                    placement.body(&cell, [color.r, color.g, color.b]),
                );
            }
            if outfit.skin.eyebrows {
                if let Some(cell) = self.cell_with_flags("eyebrows", body) {
                    put(canvas, &cell, placement.body(&cell, hair_tint));
                }
            }
        }

        // Full helms swap with the hair so the hair is drawn over the helm.
        let swap = outfit.helm.is_some_and(|helm| helm.flags == 2);
        for slot in 0..6 {
            let layer = match slot {
                4 if swap => 5,
                5 if swap => 4,
                other => other,
            };
            let Some(sheet) = layers[layer].as_deref() else {
                continue;
            };
            let Some(index) = self.layer_cell(sheet, body) else {
                continue;
            };
            let Some(cell) = self.cell(sheet, index) else {
                continue;
            };
            let tint = match layer {
                3 => cosmetics::hair_color(cosmetic.beard_color)
                    .map_or([1.0; 3], |color| [color.r, color.g, color.b]),
                4 => hair_tint,
                _ => [1.0; 3],
            };
            put(canvas, &cell, placement.body(&cell, tint));
        }
    }

    fn mouth(&mut self, canvas: &mut RgbaImage, cell: &Cell, placement: &Placement, body: i32) {
        let offset = [(-2.0, 2.0), (-10.0, 0.0), (-22.0, 2.0)][body as usize];
        let origin = cell.origin();
        let mut moved = (origin.0 + offset.0, origin.1 + offset.1);
        if !placement.facing {
            moved.0 = cell.cell.width as f32 - moved.0;
        }
        let (sin, cos) = placement.rotation.sin_cos();
        let along = -offset.0 * placement.scale.0 * if placement.facing { -1.0 } else { 1.0 };
        let down = offset.1 * placement.scale.1;
        let mut sprite = placement.body(cell, [1.0; 3]);
        sprite.origin = moved;
        sprite.position.0 += cos * along - sin * down;
        sprite.position.1 += sin * along + cos * down;
        put(canvas, cell, sprite);
    }

    fn held_weapon(
        &mut self,
        canvas: &mut RgbaImage,
        scene: &Scene,
        placement: &Placement,
        index: i32,
    ) {
        // Cells 32 to 35 are attack swooshes, which never show on a standing character.
        if (32..36).contains(&index) {
            return;
        }
        if let Some(weapon) = scene.loadout.weapon {
            if let Some(cell) = self.cell(&weapon.texture, index) {
                put(canvas, &cell, placement.body(&cell, [1.0; 3]));
            }
        }
    }

    fn held_shield(
        &mut self,
        canvas: &mut RgbaImage,
        scene: &Scene,
        placement: &Placement,
        index: i32,
    ) {
        let loadout = scene.loadout;
        let item = loadout.shield.or(loadout.offhand_weapon);
        if let Some(item) = item {
            if let Some(cell) = self.cell(&item.texture, index) {
                put(canvas, &cell, placement.body(&cell, [1.0; 3]));
            }
        }
    }

    fn offhand_weapon(
        &mut self,
        canvas: &mut RgbaImage,
        scene: &Scene,
        placement: &Placement,
        body: i32,
    ) {
        let Some(weapon) = scene.loadout.offhand_weapon else {
            return;
        };
        let kind = weapon.loot_type;
        let number = if !matches!(kind, 15 | 16) && body == 25 {
            3
        } else {
            0
        };
        let Some(cell) = self.cell(&weapon.texture, number) else {
            return;
        };
        let mut origin = cell.origin();
        let mut rotation = placement.rotation;
        match kind {
            15 => {
                rotation += PI
                    * match body {
                        25 => 0.5,
                        28 => -0.15,
                        _ => -0.5,
                    };
                if body == 24 {
                    origin.0 += 10.0;
                }
            }
            16 => match body {
                24 => {
                    rotation += PI * -0.65;
                    origin.0 += 10.0;
                }
                25 => rotation -= PI * -0.5,
                _ => rotation += PI * -0.5,
            },
            _ => match body {
                23 => {
                    rotation += 1.8;
                    origin = (origin.0 + 10.0, origin.1 + 8.0);
                }
                24 => {
                    rotation -= 1.3;
                    origin = (origin.0 + 10.0, origin.1 - 4.0);
                }
                25 => {
                    rotation += FRAC_PI_2;
                    origin.1 += 10.0;
                }
                _ => rotation -= 1.6,
            },
        }
        if !placement.facing {
            origin.0 = cell.cell.width as f32 - origin.0;
        }
        let mut sprite = placement.body(&cell, [1.0; 3]);
        sprite.origin = origin;
        sprite.rotation = rotation;
        put(canvas, &cell, sprite);
    }

    /// Items strapped to the body are placed from cell `number` with the opposite mirroring convention.
    fn strapped(
        &mut self,
        canvas: &mut RgbaImage,
        cell: &Cell,
        placement: &Placement,
        mut origin: Vec2,
        rotation: f32,
        width: f32,
        scale: Vec2,
    ) {
        if placement.facing {
            origin.0 = width - origin.0;
        }
        let mut sprite = placement.body(cell, [1.0; 3]);
        sprite.source.2 = width;
        sprite.origin = origin;
        sprite.rotation = rotation;
        sprite.scale = scale;
        sprite.flip = placement.facing;
        put(canvas, cell, sprite);
    }

    fn front_shield(
        &mut self,
        canvas: &mut RgbaImage,
        scene: &Scene,
        placement: &Placement,
        body: i32,
    ) {
        let Some(cell) = scene
            .loadout
            .stowed_shield()
            .and_then(|shield| self.cell(&shield.texture, 1))
        else {
            return;
        };
        let mut origin = cell.origin();
        origin = (origin.0 + 40.0, origin.1 + 40.0);
        let mut rotation = placement.rotation;
        if body == 17 {
            rotation += if placement.facing { -0.3 } else { 0.3 };
            origin.1 -= 20.0;
        }
        let width = cell.cell.width as f32;
        self.strapped(
            canvas,
            &cell,
            placement,
            origin,
            rotation,
            width,
            placement.scale,
        );
    }

    fn back_shield(
        &mut self,
        canvas: &mut RgbaImage,
        scene: &Scene,
        placement: &Placement,
        body: i32,
    ) {
        let Some(shield) = scene.loadout.stowed_shield() else {
            return;
        };
        let Some(cell) = self.cell(&shield.texture, 2) else {
            return;
        };
        let mut origin = cell.origin();
        origin = (origin.0 + 28.0, origin.1 + 35.0);
        if shield.loot_type == 0 {
            origin.0 -= 15.0;
        }
        let mut rotation = placement.rotation;
        if matches!(body, 13 | 15) {
            rotation += if placement.facing { -0.3 } else { 0.3 };
            origin.1 -= 20.0;
        }
        let width = cell.cell.width as f32;
        let scale = (placement.scale.0, placement.scale.0);
        self.strapped(canvas, &cell, placement, origin, rotation, width, scale);
    }

    fn back_weapon(
        &mut self,
        canvas: &mut RgbaImage,
        scene: &Scene,
        placement: &Placement,
        body: i32,
    ) {
        let Some(weapon) = scene.loadout.weapon else {
            return;
        };
        let kind = weapon.loot_type;
        if !matches!(kind, 4..=7 | 10 | 12 | 13 | 17) {
            return;
        }
        let Some(mut cell) = self.cell(&weapon.texture, 1) else {
            return;
        };
        let sign = if placement.facing { -1.0 } else { 1.0 };
        let mut origin = cell.origin();
        origin = (origin.0 - 38.0, origin.1 - 22.0);
        let mut rotation = placement.rotation + FRAC_PI_2 * sign;
        let mut reversed = false;
        match kind {
            4 | 5 | 10 | 13 => origin = (origin.0 - 25.0, origin.1 + 16.0),
            6 | 17 => {
                origin = (origin.0 - 100.0, origin.1 + 46.0);
                rotation += PI * sign;
                reversed = true;
            }
            7 => origin.0 -= 25.0,
            12 => origin.0 -= 10.0,
            _ => {}
        }
        if body == 13 {
            rotation += 0.3 * sign;
            origin.1 -= 20.0;
        }
        if body == 15 {
            rotation += 0.3 * sign;
        }

        // The game shortens a weapon that would reach into the ground.
        let mut width = cell.cell.width as f32;
        let angle = rotation * sign * if reversed { -1.0 } else { 1.0 };
        let start = placement.position.1;
        let end = start + angle.sin() * (width - origin.0) * placement.scale.0;
        if end > 0.0 && end != start {
            if reversed {
                let cut = (origin.0 - origin.0 * (-start / (end - start))).trunc();
                cell.cell.x += cut as i32;
                cell.cell.origin_x += cut;
                width -= cut;
                origin.0 -= cut;
            } else {
                width = (origin.0 + (width - origin.0) * (-start / (end - start))).trunc();
            }
        }
        self.strapped(
            canvas,
            &cell,
            placement,
            origin,
            rotation,
            width,
            placement.scale,
        );
    }

    fn cape(
        &mut self,
        canvas: &mut RgbaImage,
        scene: &Scene,
        front_pass: bool,
        back_only: bool,
        surcoat: bool,
    ) {
        let Some(armor) = scene.outfit.armor else {
            return;
        };
        let sheet = armor.texture.clone();
        let cloth = if surcoat {
            scene.cloths.get(1)
        } else {
            scene.cloths.first()
        };
        let Some(cloth) = cloth else {
            return;
        };
        let front = self.cell_with_flags(&sheet, 63);
        let surcoat_cell = surcoat.then(|| self.cell_with_flags(&sheet, 64)).flatten();
        let has_bits = surcoat_cell.is_none();
        let back = surcoat_cell.or_else(|| self.cell_with_flags(&sheet, 59));
        let (Some(front), Some(back)) = (front, back) else {
            return;
        };
        let nodes = cloth.nodes().map(|(x, y)| (ORIGIN.0 + x, ORIGIN.1 + y));
        let bits: Vec<Cell> = if has_bits {
            (60..=62)
                .filter_map(|flags| self.cell_with_flags(&sheet, flags))
                .collect()
        } else {
            Vec::new()
        };
        let draw_bits = |canvas: &mut RgbaImage| {
            if bits.len() < 3 {
                return;
            }
            for (step, cell) in bits.iter().enumerate() {
                let (from, to) = (nodes[7 + step * 2], nodes[6 + step * 2]);
                let sprite = Sprite {
                    source: cell.source(),
                    position: nodes[6 + step],
                    origin: cell.origin(),
                    rotation: (from.1 - to.1).atan2(from.0 - to.0) - FRAC_PI_2,
                    scale: (0.5, 0.5),
                    flip: false,
                    tint: [1.0; 4],
                };
                put(canvas, cell, sprite);
            }
        };
        const FRONT: [usize; 60] = [
            5, 10, 11, 5, 4, 10, 4, 9, 10, 4, 3, 9, 3, 8, 9, 3, 2, 8, 2, 7, 8, 2, 1, 7, 1, 6, 7, 1,
            0, 6, 11, 16, 17, 11, 10, 16, 10, 15, 16, 10, 9, 15, 9, 14, 15, 9, 8, 14, 8, 13, 14, 8,
            7, 13, 7, 12, 13, 7, 6, 12,
        ];
        const BACK: [usize; 60] = [
            17, 16, 11, 11, 16, 10, 16, 15, 10, 10, 15, 9, 15, 14, 9, 9, 14, 8, 14, 13, 8, 8, 13,
            7, 13, 12, 7, 7, 12, 6, 11, 10, 5, 5, 10, 4, 10, 9, 4, 4, 9, 3, 9, 8, 3, 3, 8, 2, 8, 7,
            2, 2, 7, 1, 7, 6, 1, 1, 6, 0,
        ];
        if !front_pass {
            draw_bits(canvas);
        }
        let mesh = |canvas: &mut RgbaImage, cell: &Cell, indices: &[usize; 60]| {
            let (x, y, width, height) = cell.source();
            let uv = |node: usize| {
                (
                    x + (node / 6) as f32 / 2.0 * width,
                    y + (node % 6) as f32 / 5.0 * height,
                )
            };
            for triangle in indices.chunks_exact(3) {
                draw_triangle(
                    canvas,
                    &cell.image,
                    [nodes[triangle[0]], nodes[triangle[1]], nodes[triangle[2]]],
                    [uv(triangle[0]), uv(triangle[1]), uv(triangle[2])],
                    1.0,
                );
            }
        };
        if !back_only {
            mesh(canvas, &front, &FRONT);
        }
        mesh(canvas, &back, &BACK);
        if front_pass {
            draw_bits(canvas);
        }
    }

    fn robe(&mut self, canvas: &mut RgbaImage, sheet: &str, robe: &Robe) {
        let Some(cell) = self.cell_with_flags(sheet, 50) else {
            return;
        };
        let mut points = robe.points.map(|(x, y)| (ORIGIN.0 + x, ORIGIN.1 + y));
        // Keep each left and right pair in the order the mesh expects.
        let angle = |from: Vec2, to: Vec2| (from.1 - to.1).atan2(from.0 - to.0);
        let crossed = |a: f32, b: f32| {
            let difference = (a - b + PI).rem_euclid(2.0 * PI) - PI;
            difference > 0.0
        };
        let middle = |a: Vec2, b: Vec2| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        let hips = middle(points[4], points[5]);
        let knees = middle(points[2], points[3]);
        let feet_crossed = crossed(angle(points[0], knees), angle(points[1], knees));
        let knees_crossed = crossed(angle(points[2], hips), angle(points[3], hips));
        if feet_crossed {
            points.swap(0, 1);
        }
        if knees_crossed {
            points.swap(2, 3);
        }
        if crossed(angle(points[0], knees), angle(points[1], knees)) {
            points.swap(4, 5);
        }
        let (x, y, width, height) = cell.source();
        let middle_y = y + (height / 2.0).trunc();
        let uv = [
            (x + width, y + height),
            (x, y + height),
            (x + width, middle_y),
            (x, middle_y),
            (x + width, y),
            (x, y),
        ];
        const INDICES: [usize; 12] = [1, 2, 0, 1, 3, 2, 3, 4, 2, 3, 5, 4];
        for triangle in INDICES.chunks_exact(3) {
            draw_triangle(
                canvas,
                &cell.image,
                [
                    points[triangle[0]],
                    points[triangle[1]],
                    points[triangle[2]],
                ],
                [uv[triangle[0]], uv[triangle[1]], uv[triangle[2]]],
                robe.shade[triangle[0]],
            );
        }
    }
}

/// Parts further back are drawn darker.
fn shade(index: usize, fade: bool) -> f32 {
    if fade && index >= 5 {
        (0.5 + index as f32 / 20.0).min(1.0)
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gear(name: &str, flags: i32) -> LootDef {
        LootDef {
            name: name.into(),
            texture: name.into(),
            flags,
            ..Default::default()
        }
    }

    #[test]
    fn helms_and_skin_class_pick_the_worn_sheets() {
        let helm = gear("helm", 2);
        let armor = gear("armor", 3);
        let smallclothes = gear("smallclothes_boots", 0);
        let worn_look = Cosmetics {
            hair: 1,
            beard: 1,
            ..Default::default()
        };
        let mut outfit = Outfit {
            skin: cosmetics::skin(0).unwrap(),
            female: true,
            boots: None,
            armor: Some(&armor),
            gloves: None,
            helm: Some(&helm),
            smallclothes_boots: Some(&smallclothes),
            smallclothes_armor: None,
        };
        let [boots, worn, gloves, beard, hair, head] = outfit.layers(&worn_look);
        assert_eq!(boots.as_deref(), Some("smallclothes_boots"));
        assert_eq!(worn.as_deref(), Some("armor2"));
        assert_eq!(head.as_deref(), Some("helm"));
        assert_eq!((gloves, beard), (None, None));
        assert_eq!(hair.as_deref(), cosmetics::HAIR[1].texture);

        outfit.female = false;
        outfit.helm = None;
        let [_, worn, _, beard, _, _] = outfit.layers(&worn_look);
        assert_eq!(worn.as_deref(), Some("armor"));
        assert_eq!(beard.as_deref(), cosmetics::BEARDS[1].texture);
    }
}
