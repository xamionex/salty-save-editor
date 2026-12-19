//! One draw of the character, in the game's order (CharDraw.DrawCharacter and CharDrawPhysics).

use super::assets::{Sheet, item, meta};
use super::cloth::{LAYER_BACK, LAYER_DRAWN, Skirt};
use super::gear::{ARMOR, BEARD, BOOTS, Gear, HAIR, HELM, SLOTS};
use super::math::{Vec2, vec2};
use super::physics::{PhysicsSet, Placement};
use super::pose::PartPose;
use super::raster::{Canvas, Sprite};
use super::rope::DRAWN;
use sas_parser::char_def::Frame;
use sas_parser::subflags::SubFlagDefCatalog;
use sas_parser::xtexture::XSubFlagRaw;
use std::f32::consts::FRAC_PI_2;
use std::sync::Arc;

/// Part indices below this use the body sheet, the next 256 the weapon sheet.
const WEAPON_PARTS: i32 = 384;
const PARTS_END: i32 = 640;
/// The weapon has its own physics slot after the clothes.
const WEAPON_SET: usize = SLOTS;

const ATTACH_WEAPON: i32 = 14;
const ATTACH_WEAPON_SIDE: i32 = 15;
const SKIRT_LINK: i32 = 13;

const LAYER_FRONT_OF_LEGS: i32 = 0;
const LAYER_BEHIND_ALL: i32 = 1;
const LAYER_BEHIND_LEGS: i32 = 2;

/// The textures of one character.
pub struct Outfit {
    pub gear: Gear,
    pub body: Arc<Sheet>,
    pub clothes: [Option<Arc<Sheet>>; SLOTS],
    pub weapon: Option<Arc<Sheet>>,
}

/// State carried between draws: physics and the body cell to clothes cell map.
pub struct Character {
    base: PhysicsSet,
    sets: [PhysicsSet; SLOTS + 1],
    /// Per slot, the clothes cell drawn over each body cell.
    map: [Vec<i32>; SLOTS],
}

/// The weapon carried on the back or hip while it is not in hand.
struct Stowed {
    layer: i32,
    cell: i32,
    /// The game's weapFlip, the art is mirrored when it is false.
    flip: bool,
    pos: Vec2,
    rotation: f32,
}

/// Everything fixed during one draw.
pub struct Scene<'a> {
    pub outfit: &'a Outfit,
    pub flags: &'a SubFlagDefCatalog,
    pub frame: &'a Frame,
    pub poses: &'a [PartPose],
}

struct Pass {
    stowed: Option<Stowed>,
    back_pants: Option<usize>,
    over_pants: Option<usize>,
    bob_attach: Option<usize>,
    skirt: Option<(Skirt, usize, i32)>,
    boot_skirt: Option<(Skirt, usize, i32)>,
}

/// The cell drawn for each body cell: clothes cells name it in `flags`, the last one wins.
pub fn clothes_map(body: &Sheet, clothes: Option<&Sheet>) -> Vec<i32> {
    let mut map = vec![-1; body.cells.len()];
    let Some(clothes) = clothes else {
        return map;
    };
    for (index, cell) in clothes.cells.iter().enumerate() {
        let Some(cell) = cell else { continue };
        let target = usize::try_from(cell.flags).ok();
        if cell.char_ref > 0 && target.is_some_and(|t| t < map.len()) {
            map[cell.flags as usize] = index as i32;
        }
    }
    map
}

fn mapped(map: &[i32], body_cell: i32) -> Option<i32> {
    let cell = *map.get(usize::try_from(body_cell).ok()?)?;
    (cell > -1).then_some(cell)
}

/// First leg part and the part that clothes over the legs are drawn after.
fn leg_parts(scene: &Scene) -> (Option<usize>, Option<usize>) {
    let mut first = None;
    let mut over = None;
    for (i, part) in scene.frame.parts.iter().enumerate() {
        let Some(cell) = scene.outfit.body.cell(part.idx) else {
            continue;
        };
        for sub in &cell.subflags {
            let name = item(scene.flags, sub, "Character");
            if !matches!(name, Some("-Calf" | "-Foot" | "-Thigh" | "-Waist")) {
                continue;
            }
            first = first.or(Some(i));
            over = Some(i);
            if name == Some("-Thigh") && part.scaling.1 < 0.0 {
                return (first, over);
            }
        }
    }
    (first, over)
}

fn stowed_weapon(scene: &Scene) -> Option<Stowed> {
    let weapon_in_hand = scene
        .frame
        .parts
        .iter()
        .any(|p| (WEAPON_PARTS..PARTS_END).contains(&p.idx));
    if weapon_in_hand || scene.outfit.weapon.is_none() {
        return None;
    }
    let wanted = if scene.outfit.gear.side_weapon {
        ATTACH_WEAPON_SIDE
    } else {
        ATTACH_WEAPON
    };
    for (i, part) in scene.frame.parts.iter().enumerate() {
        let Some(cell) = scene.outfit.body.cell(part.idx) else {
            continue;
        };
        for sub in cell
            .subflags
            .iter()
            .filter(|s| meta(scene.flags, s) == wanted)
        {
            if sub.index0 < 0 {
                continue;
            }
            let pose = scene.poses[i];
            let flip = part.flip != 0;
            let local = Vec2::from(sub.vector) - cell.origin.into();
            let side = if flip { -1.0 } else { 1.0 };
            let offset = vec2(local.x * pose.scale.x * side, 0.0).rotated(pose.rotation)
                + vec2(-local.y * pose.scale.y, 0.0).rotated(pose.rotation + FRAC_PI_2);
            let turn = if flip { sub.rotation } else { -sub.rotation };
            return Some(Stowed {
                layer: sub.options,
                cell: sub.index0,
                flip: sub.flip != flip,
                pos: pose.pos - offset * 0.5,
                rotation: pose.rotation + turn,
            });
        }
    }
    None
}

impl Character {
    pub fn new() -> Self {
        Self {
            base: PhysicsSet::new(8),
            sets: std::array::from_fn(|_| PhysicsSet::new(4)),
            map: Default::default(),
        }
    }

    pub fn update_physics(&mut self) {
        self.sets.iter_mut().for_each(PhysicsSet::update);
        self.base.update();
    }

    pub fn draw(&mut self, scene: &Scene, canvas: &mut Canvas) {
        let (back_pants, over_pants) = leg_parts(scene);
        let mut pass = Pass {
            stowed: stowed_weapon(scene),
            back_pants,
            over_pants,
            bob_attach: None,
            skirt: None,
            boot_skirt: None,
        };
        self.sets.iter_mut().for_each(PhysicsSet::reset);
        self.base.reset();
        for i in 0..scene.frame.parts.len() {
            self.place_clothes(scene, &pass, i, canvas);
            self.place_weapon(scene, &pass, i, canvas);
            self.place_body(scene, &mut pass, i, canvas);
        }
        self.draw_stowed(scene, &pass, LAYER_BEHIND_ALL, canvas);
        for i in 0..scene.frame.parts.len() {
            if pass.back_pants == Some(i) {
                self.draw_stowed(scene, &pass, LAYER_BEHIND_LEGS, canvas);
            }
            self.draw_part(scene, &mut pass, i, canvas);
            if pass.over_pants == Some(i) {
                self.draw_stowed(scene, &pass, LAYER_FRONT_OF_LEGS, canvas);
            }
            if let Some((skirt, after, cell)) = &pass.skirt
                && *after == i
            {
                skirt.draw(canvas, &scene.outfit.body, *cell);
            }
        }
    }

    fn slot_tint(scene: &Scene, slot: usize) -> [f32; 3] {
        match slot {
            BEARD => scene.outfit.gear.beard_tint,
            HAIR => scene.outfit.gear.hair_tint,
            _ => [1.0; 3],
        }
    }

    fn placement<'a>(
        scene: &Scene<'a>,
        pass: &Pass,
        sheet: &'a Sheet,
        cell: i32,
        part: usize,
    ) -> Placement<'a> {
        Placement {
            sheet,
            cell,
            part,
            pose: scene.poses[part],
            flip: scene.frame.parts[part].flip != 0,
            frame: scene.frame,
            poses: scene.poses,
            over_pants: pass.over_pants,
        }
    }

    fn place_clothes(&mut self, scene: &Scene, pass: &Pass, i: usize, canvas: &mut Canvas) {
        for slot in 0..SLOTS {
            let Some(sheet) = &scene.outfit.clothes[slot] else {
                continue;
            };
            let idx = scene.frame.parts[i].idx;
            let Some(cell) = mapped(&self.map[slot], idx) else {
                continue;
            };
            let set = &mut self.sets[slot];
            set.place(&Self::placement(scene, pass, sheet, cell, i), scene.flags);
            let tint = Self::slot_tint(scene, slot);
            draw_behind(set, sheet, tint, canvas);
        }
    }

    fn place_weapon(&mut self, scene: &Scene, pass: &Pass, i: usize, canvas: &mut Canvas) {
        let Some(sheet) = &scene.outfit.weapon else {
            return;
        };
        let set = &mut self.sets[WEAPON_SET];
        let idx = scene.frame.parts[i].idx;
        if (WEAPON_PARTS..PARTS_END).contains(&idx) {
            let cell = idx - WEAPON_PARTS;
            if sheet.cell(cell).is_some() {
                set.place(&Self::placement(scene, pass, sheet, cell, i), scene.flags);
                draw_back_ropes(set, sheet, [1.0; 3], canvas);
            }
        }
        if i == 0
            && let Some(stowed) = &pass.stowed
        {
            let mut placement = Self::placement(scene, pass, sheet, stowed.cell, i);
            placement.pose = PartPose {
                pos: stowed.pos,
                rotation: stowed.rotation,
                scale: vec2(1.0, 1.0),
            };
            placement.flip = stowed.flip;
            set.place(&placement, scene.flags);
        }
    }

    fn place_body(&mut self, scene: &Scene, pass: &mut Pass, i: usize, canvas: &mut Canvas) {
        let body = &scene.outfit.body;
        let idx = scene.frame.parts[i].idx;
        let Some(art) = body.cell(idx) else {
            return;
        };
        self.base
            .place(&Self::placement(scene, pass, body, idx, i), scene.flags);
        let bobbing = self
            .base
            .ropes
            .iter()
            .flatten()
            .any(|r| r.active && r.layer == 0 && r.bob_cell().is_some_and(|c| c > -1));
        if bobbing && pass.bob_attach.is_none() {
            pass.bob_attach = Some(i);
        }
        draw_back_cloths(&mut self.base, body, canvas);
        for r in 0..self.base.ropes.len() {
            let Some(rope) = self.base.ropes[r]
                .as_mut()
                .filter(|r| r.active && r.layer == LAYER_BACK)
            else {
                continue;
            };
            rope.draw(canvas, body, [1.0; 3]);
            rope.layer = DRAWN;
            self.draw_bob_cover(scene, canvas);
        }
        for sub in art
            .subflags
            .iter()
            .filter(|s| meta(scene.flags, s) == SKIRT_LINK)
        {
            if pass.skirt.is_none()
                && let Some((skirt, after)) =
                    Skirt::from_frame(scene.frame, scene.poses, body, scene.flags)
            {
                pass.skirt = Some((skirt, after, sub.index0));
            }
        }
    }

    /// Armor over a bobbing body sprite that was drawn behind the body.
    fn draw_bob_cover(&mut self, scene: &Scene, canvas: &mut Canvas) {
        let Some(armor) = &scene.outfit.clothes[ARMOR] else {
            return;
        };
        let Some(cell) = self
            .base
            .bob_cell()
            .and_then(|b| mapped(&self.map[ARMOR], b))
        else {
            return;
        };
        for rope in self.base.ropes.iter().flatten().filter(|r| r.active) {
            rope.draw_bob_clothes(canvas, armor, cell, [1.0; 3]);
        }
    }

    fn draw_stowed(&mut self, scene: &Scene, pass: &Pass, layer: i32, canvas: &mut Canvas) {
        let (Some(stowed), Some(sheet)) = (&pass.stowed, &scene.outfit.weapon) else {
            return;
        };
        if stowed.layer != layer {
            return;
        }
        let Some(art) = sheet.cell(stowed.cell) else {
            return;
        };
        let sprite = Sprite {
            pos: stowed.pos,
            rotation: stowed.rotation,
            scale: vec2(0.5, 0.5),
            mirrored: !stowed.flip,
            tint: [1.0; 3],
        };
        canvas.sprite(&sheet.image, art, &sprite);
        for behind in [true, false] {
            for rope in self.sets[WEAPON_SET].ropes.iter_mut().flatten() {
                if rope.active && (rope.layer == LAYER_BACK) == behind {
                    rope.draw(canvas, sheet, [1.0; 3]);
                }
            }
        }
    }

    fn draw_part(&mut self, scene: &Scene, pass: &mut Pass, i: usize, canvas: &mut Canvas) {
        let part = &scene.frame.parts[i];
        let weapon = part.idx >= WEAPON_PARTS;
        let (sheet, cell) = if !weapon {
            (Some(&scene.outfit.body), part.idx)
        } else if part.idx < PARTS_END {
            (scene.outfit.weapon.as_ref(), part.idx - WEAPON_PARTS)
        } else {
            return;
        };
        let Some(sheet) = sheet.cloned() else { return };
        let Some(art) = sheet.cell(cell) else { return };
        let pose = scene.poses[i];
        let sprite = Sprite {
            pos: pose.pos,
            rotation: pose.rotation,
            scale: pose.scale * 0.5,
            mirrored: part.flip == 0,
            tint: [1.0; 3],
        };
        canvas.sprite(&sheet.image, art, &sprite);
        draw_part_physics(&mut self.base, &sheet, i, [1.0; 3], canvas);
        if weapon {
            draw_part_physics(&mut self.sets[WEAPON_SET], &sheet, i, [1.0; 3], canvas);
        } else {
            self.draw_clothes(scene, pass, i, &sprite, canvas);
        }
    }

    fn draw_clothes(
        &mut self,
        scene: &Scene,
        pass: &mut Pass,
        i: usize,
        part_sprite: &Sprite,
        canvas: &mut Canvas,
    ) {
        let gear = &scene.outfit.gear;
        let idx = scene.frame.parts[i].idx;
        let passes = if gear.hair_over_helm {
            SLOTS + 1
        } else {
            SLOTS
        };
        for j in 0..passes {
            let slot = if j == SLOTS { HAIR } else { j };
            let sheet = scene.outfit.clothes[slot].clone();
            self.map[slot] = clothes_map(&scene.outfit.body, sheet.as_deref());
            if let Some(sheet) = sheet.as_deref()
                && j != SLOTS
                && let Some(cell) = mapped(&self.map[slot], idx)
            {
                if slot == BOOTS {
                    boot_skirt(scene, pass, sheet, cell);
                }
                if let Some(art) = sheet.cell(cell) {
                    let sprite = Sprite {
                        tint: Self::slot_tint(scene, slot),
                        ..*part_sprite
                    };
                    canvas.sprite(&sheet.image, art, &sprite);
                }
                if slot == ARMOR && pass.bob_attach == Some(i) {
                    self.draw_bob_cover(scene, canvas);
                }
            }
            if j == HAIR {
                self.draw_face(scene, idx, part_sprite, !gear.face_over_helm, true, canvas);
            }
            if j == HELM && gear.face_over_helm {
                self.draw_face(scene, idx, part_sprite, true, false, canvas);
            }
            let Some(sheet) = sheet else { continue };
            if slot == BOOTS
                && let Some((skirt, after, cell)) = &pass.boot_skirt
                && *after == i
            {
                skirt.draw(canvas, &sheet, *cell);
            }
            let tint = Self::slot_tint(scene, slot);
            draw_part_physics(&mut self.sets[slot], &sheet, i, tint, canvas);
        }
    }

    /// Eyes, eyebrows, nose, mouth, beard over the mouth and ears marked on a body cell.
    /// With the face over the helm, one call draws the face without ears and a later one the ears.
    fn draw_face(
        &mut self,
        scene: &Scene,
        idx: i32,
        part: &Sprite,
        ears: bool,
        features: bool,
        canvas: &mut Canvas,
    ) {
        let body = scene.outfit.body.clone();
        let Some(head) = body.cell(idx) else { return };
        for sub in &head.subflags {
            let Some(name) = item(scene.flags, sub, "Face") else {
                continue;
            };
            let wanted = if name == "Ears" {
                ears && !scene.outfit.gear.covers_ears
            } else {
                features && face_tint(name, &scene.outfit.gear).is_some()
            };
            if !wanted {
                continue;
            }
            let tint = face_tint(name, &scene.outfit.gear).unwrap_or([1.0; 3]);
            face_sprite(&body, sub.index1, head.origin, sub, part, tint, canvas);
            if name == "Mouth Closed"
                && let Some(beard) = scene.outfit.clothes[BEARD].clone()
            {
                self.map[BEARD] = clothes_map(&body, Some(&beard));
                if let Some(cell) = mapped(&self.map[BEARD], sub.index1) {
                    let tint = scene.outfit.gear.beard_tint;
                    face_sprite(&beard, cell, head.origin, sub, part, tint, canvas);
                }
            }
        }
    }
}

/// Tint of the face features of a neutral, open eyed face, None for the other variants.
pub fn face_tint(name: &str, gear: &Gear) -> Option<[f32; 3]> {
    match name {
        "Pupils Mid" => Some(gear.eye_tint),
        "Eyebrows Down" => Some(gear.eyebrow_tint),
        "Nose" | "Eye Whites" | "Eyelids Rest" | "Mouth Closed" | "Ears" => Some([1.0; 3]),
        _ => None,
    }
}

/// Draw a cell at the point a face sub flag marks on the head.
fn face_sprite(
    sheet: &Sheet,
    cell: i32,
    head_origin: (f32, f32),
    sub: &XSubFlagRaw,
    part: &Sprite,
    tint: [f32; 3],
    canvas: &mut Canvas,
) {
    let Some(art) = sheet.cell(cell) else { return };
    let (x, y, w, _) = art.src_rect;
    let mut origin = vec2(art.origin.0 - x as f32, art.origin.1 - y as f32);
    if part.mirrored {
        origin.x = w as f32 - origin.x;
    }
    let side = if part.mirrored { -1.0 } else { 1.0 };
    let offset = (Vec2::from(sub.vector) - head_origin.into()) * vec2(side, 1.0);
    let sprite = Sprite { tint, ..*part };
    canvas.sprite_at(&sheet.image, art, origin - offset, &sprite);
}

fn boot_skirt(scene: &Scene, pass: &mut Pass, boots: &Sheet, cell: i32) {
    let Some(art) = boots.cell(cell) else { return };
    let link = art
        .subflags
        .iter()
        .find(|s| meta(scene.flags, s) == SKIRT_LINK);
    if let Some(link) = link
        && pass.boot_skirt.is_none()
    {
        let body = &scene.outfit.body;
        if let Some((skirt, after)) = Skirt::from_frame(scene.frame, scene.poses, body, scene.flags)
        {
            pass.boot_skirt = Some((skirt, after, link.index0));
        }
    }
}

fn draw_back_cloths(set: &mut PhysicsSet, sheet: &Sheet, canvas: &mut Canvas) {
    for cloth in set.cloths.iter_mut().flatten() {
        if cloth.active && cloth.layer == LAYER_BACK {
            cloth.draw(canvas, sheet);
            cloth.layer = LAYER_DRAWN;
        }
    }
}

fn draw_back_ropes(set: &mut PhysicsSet, sheet: &Sheet, tint: [f32; 3], canvas: &mut Canvas) {
    for rope in set.ropes.iter_mut().flatten() {
        if rope.active && rope.layer == LAYER_BACK {
            rope.draw(canvas, sheet, tint);
            rope.layer = DRAWN;
        }
    }
}

/// Cloth and ropes that belong behind the whole character are drawn while they are placed.
fn draw_behind(set: &mut PhysicsSet, sheet: &Sheet, tint: [f32; 3], canvas: &mut Canvas) {
    draw_back_ropes(set, sheet, tint, canvas);
    draw_back_cloths(set, sheet, canvas);
}

/// Cloth and ropes drawn right after their part.
fn draw_part_physics(
    set: &mut PhysicsSet,
    sheet: &Sheet,
    part: usize,
    tint: [f32; 3],
    canvas: &mut Canvas,
) {
    for cloth in set.cloths.iter_mut().flatten() {
        if cloth.active
            && cloth.layer != LAYER_BACK
            && cloth.layer != LAYER_DRAWN
            && cloth.part == part
        {
            cloth.draw(canvas, sheet);
        }
    }
    for rope in set.ropes.iter_mut().flatten() {
        if rope.active && rope.layer != LAYER_BACK && rope.layer != DRAWN && rope.part == part {
            rope.draw(canvas, sheet, tint);
        }
    }
}
