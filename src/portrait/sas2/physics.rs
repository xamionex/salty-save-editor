//! The physics pieces of one texture slot (CharPhysicsSet).

use super::assets::{Sheet, item, link_indices, meta};
use super::cloth::Cloth;
use super::math::{Vec2, vec2, wrap_angle};
use super::pose::PartPose;
use super::rope::{Hang, Rope, Start};
use sas_parser::char_def::Frame;
use sas_parser::subflags::SubFlagDefCatalog;
use sas_parser::xtexture::{XSpriteRaw, XSubFlagRaw};

const CLOTHS: usize = 4;

/// Sub flag meta kinds.
const CLOTH_LINK: i32 = 2;
const CLOTH_LEFT: i32 = 3;
const CLOTH_RIGHT: i32 = 5;
const BOB: i32 = 8;
const DANGLE: i32 = 9;
const TETHER: i32 = 10;
const TETHER_BEGIN: i32 = 11;
const TETHER_END: i32 = 12;

pub struct PhysicsSet {
    pub cloths: [Option<Cloth>; CLOTHS],
    pub ropes: Vec<Option<Rope>>,
}

/// The cell being placed on the character this update.
pub struct Placement<'a> {
    pub sheet: &'a Sheet,
    pub cell: i32,
    pub part: usize,
    pub pose: PartPose,
    /// The cell's art is not mirrored.
    pub flip: bool,
    pub frame: &'a Frame,
    pub poses: &'a [PartPose],
    pub over_pants: Option<usize>,
}

impl Placement<'_> {
    /// Character space position of a point marked on the cell.
    fn point(&self, art: &XSpriteRaw, sub: &XSubFlagRaw) -> Vec2 {
        let side = if self.flip { 1.0 } else { -1.0 };
        let local = Vec2::from(sub.vector) - art.origin.into();
        let offset = local * self.pose.scale * vec2(0.5 * side, 0.5);
        self.pose.pos + offset.rotated(self.pose.rotation)
    }

    fn start(&self, art: &XSpriteRaw, sub: &XSubFlagRaw, cell: i32) -> Start {
        Start {
            at: self.point(art, sub),
            part: self.part,
            cell,
            layer: sub.options,
            over_pants: self.over_pants,
        }
    }

    fn hang(&self, rotation: f32, sub: &XSubFlagRaw, scale: Vec2) -> Hang {
        let side = if self.flip { 1.0 } else { -1.0 };
        Hang {
            rotation: rotation + sub.rotation * side,
            scale,
            mirrored: !self.flip,
        }
    }

    /// Dangling sprites flagged "-Danglerp" follow their parent part's turn halfway.
    fn dangle_rotation(&self, cell: i32, flags: &SubFlagDefCatalog) -> f32 {
        let parent = self
            .frame
            .parts
            .get(self.part)
            .and_then(|p| usize::try_from(p.parent).ok())
            .and_then(|p| self.poses.get(p));
        let damped = self.sheet.cell(cell).is_some_and(|c| {
            c.subflags
                .iter()
                .any(|s| item(flags, s, "Character") == Some("-Danglerp"))
        });
        match parent {
            Some(parent) if damped => {
                self.pose.rotation + wrap_angle(parent.rotation - self.pose.rotation) / 2.0
            }
            _ => self.pose.rotation,
        }
    }
}

impl PhysicsSet {
    pub fn new(rope_count: usize) -> Self {
        Self {
            cloths: Default::default(),
            ropes: vec![None; rope_count],
        }
    }

    /// Start a new draw: everything is inactive until placed again.
    pub fn reset(&mut self) {
        for cloth in self.cloths.iter_mut().flatten() {
            cloth.was_active = cloth.active;
            cloth.active = false;
        }
        for rope in self.ropes.iter_mut().flatten() {
            rope.was_active = rope.active;
            rope.active = false;
        }
    }

    pub fn update(&mut self) {
        for rope in self.ropes.iter_mut().flatten().filter(|r| r.active) {
            rope.update();
        }
        for cloth in self.cloths.iter_mut().flatten().filter(|c| c.active) {
            cloth.update();
        }
    }

    /// Place every cloth and rope marked on a cell.
    pub fn place(&mut self, placement: &Placement, flags: &SubFlagDefCatalog) {
        let Some(art) = placement.sheet.cell(placement.cell) else {
            return;
        };
        for sub in &art.subflags {
            let kind = meta(flags, sub);
            let (set, cell) = link_indices(flags, sub);
            let Ok(set) = usize::try_from(set) else {
                continue;
            };
            match kind {
                CLOTH_LINK..=CLOTH_RIGHT => {
                    self.place_cloth(set, cell, kind, art, sub, placement);
                }
                BOB..=TETHER_END => self.place_rope(set, cell, kind, art, sub, placement, flags),
                _ => {}
            }
        }
    }

    fn place_cloth(
        &mut self,
        set: usize,
        cell: i32,
        kind: i32,
        art: &XSpriteRaw,
        sub: &XSubFlagRaw,
        placement: &Placement,
    ) {
        let Some(slot) = self.cloths.get_mut(set) else {
            return;
        };
        let cloth = slot.get_or_insert_with(Cloth::new);
        if kind == CLOTH_LINK {
            cloth.link(
                placement.part,
                cell,
                sub.options,
                placement.sheet,
                placement.over_pants,
                placement.frame.parts.len(),
            );
        } else {
            let column = (kind - CLOTH_LEFT) as usize;
            cloth.pin(column, placement.point(art, sub));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn place_rope(
        &mut self,
        set: usize,
        cell: i32,
        kind: i32,
        art: &XSpriteRaw,
        sub: &XSubFlagRaw,
        placement: &Placement,
        flags: &SubFlagDefCatalog,
    ) {
        let Some(slot) = self.ropes.get_mut(set) else {
            return;
        };
        let rope = slot.get_or_insert_with(Rope::new);
        let start = placement.start(art, sub, cell);
        let pose = placement.pose;
        let sheet = placement.sheet;
        match kind {
            BOB => rope.bob(start, placement.hang(pose.rotation, sub, pose.scale)),
            DANGLE => {
                let rotation = placement.dangle_rotation(cell, flags);
                rope.dangle(start, placement.hang(rotation, sub, pose.scale), sheet);
            }
            TETHER => rope.tether(start, sheet, flags, false),
            TETHER_BEGIN => rope.tether(start, sheet, flags, true),
            TETHER_END => rope.tail(start, sheet, flags),
            _ => {}
        }
    }

    pub fn bob_cell(&self) -> Option<i32> {
        self.ropes
            .iter()
            .flatten()
            .find(|r| r.active)
            .and_then(Rope::bob_cell)
    }
}
