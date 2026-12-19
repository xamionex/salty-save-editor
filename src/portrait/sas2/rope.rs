//! Tethers, dangling and bobbing sprites (CharPhysicsSetRope).

use super::assets::{Sheet, meta};
use super::math::{Vec2, angle, vec2};
use super::pose::UPDATE_SECONDS;
use super::raster::{Canvas, Sprite};
use super::sim::{Chain, SCALAR};
use sas_parser::subflags::SubFlagDefCatalog;
use std::f32::consts::PI;

const META_TETHER: i32 = 10;
const SEGMENTS: usize = 6;

pub const DRAWN: i32 = -1;
const LAYER_OVER_PANTS: i32 = 2;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Tether,
    Bob,
    Dangle,
}

/// How a dangling or bobbing sprite is oriented.
#[derive(Clone, Copy, Default)]
pub struct Hang {
    pub rotation: f32,
    pub scale: Vec2,
    pub mirrored: bool,
}

/// Where a rope starts, shared by all its kinds.
#[derive(Clone, Copy)]
pub struct Start {
    pub at: Vec2,
    pub part: usize,
    pub cell: i32,
    pub layer: i32,
    pub over_pants: Option<usize>,
}

#[derive(Clone)]
pub struct Rope {
    chain: Chain,
    kind: Kind,
    hang: Hang,
    was_mirrored: bool,
    /// Sprite of each segment, -1 for none.
    cells: [i32; SEGMENTS],
    /// Offset to the next link of each segment, in sheet pixels.
    steps: [Vec2; SEGMENTS],
    points: [Vec2; SEGMENTS],
    connections: u32,
    goal: Vec2,
    swing: Vec2,
    swing_velocity: Vec2,
    swing_drawn: Vec2,
    pub active: bool,
    pub was_active: bool,
    new_character: bool,
    pub layer: i32,
    pub part: usize,
}

impl Rope {
    pub fn new() -> Self {
        Self {
            chain: Chain::new(0.01),
            kind: Kind::Tether,
            hang: Hang::default(),
            was_mirrored: false,
            cells: [-1; SEGMENTS],
            steps: [Vec2::default(); SEGMENTS],
            points: [Vec2::default(); SEGMENTS],
            connections: 0,
            goal: Vec2::default(),
            swing: Vec2::default(),
            swing_velocity: Vec2::default(),
            swing_drawn: Vec2::default(),
            active: false,
            was_active: false,
            new_character: true,
            layer: 0,
            part: 0,
        }
    }

    fn begin(&mut self, start: Start, cell: i32) {
        self.layer = start.layer;
        self.part = match start.over_pants {
            Some(p) if start.layer == LAYER_OVER_PANTS => p.max(start.part),
            _ => start.part,
        };
        self.cells = [-1; SEGMENTS];
        self.cells[0] = cell;
        self.steps = [Vec2::default(); SEGMENTS];
        self.active = true;
    }

    fn hold(&mut self, at: Vec2) {
        if !self.was_active {
            for node in &mut self.chain.nodes {
                node.pos = at;
            }
        }
    }

    fn finish_set(&mut self) {
        if self.new_character {
            self.new_character = false;
            self.chain.reset();
        }
    }

    /// A chain of sprites, optionally held at both ends.
    pub fn tether(&mut self, start: Start, sheet: &Sheet, flags: &SubFlagDefCatalog, double: bool) {
        self.kind = Kind::Tether;
        self.begin(start, start.cell);
        self.chain.anchor = start.at * SCALAR;
        self.hold(self.chain.anchor);
        self.chain.double = double;
        self.chain.count = SEGMENTS;
        if double {
            self.connections += 1;
        }
        let used = self.follow_links(start.cell, sheet, flags);
        if !double {
            self.prepare(SEGMENTS);
        } else if self.connections == 2 {
            self.prepare(used);
        }
        self.finish_set();
    }

    /// The far end of a double held tether.
    pub fn tail(&mut self, start: Start, sheet: &Sheet, flags: &SubFlagDefCatalog) {
        self.kind = Kind::Tether;
        self.begin(start, start.cell);
        self.chain.tail = start.at * SCALAR;
        self.connections += 1;
        self.hold(self.chain.anchor);
        let used = self.follow_links(start.cell, sheet, flags);
        self.prepare(used);
    }

    /// Walk the chain of linked cells, returning how many segments it has.
    fn follow_links(&mut self, first: i32, sheet: &Sheet, flags: &SubFlagDefCatalog) -> usize {
        let mut cell = first;
        let mut used = 1;
        for _ in 0..SEGMENTS {
            let Some(art) = sheet.cell(cell) else {
                break;
            };
            let Some(sub) = art.subflags.iter().find(|s| meta(flags, s) == META_TETHER) else {
                break;
            };
            let step = Vec2::from(sub.vector) - art.origin.into();
            self.steps[used - 1] = step;
            if used < SEGMENTS {
                self.steps[used] = step;
            }
            cell = super::assets::link_indices(flags, sub).1;
            if cell < 0 {
                break;
            }
            if used < SEGMENTS {
                self.cells[used] = cell;
                used += 1;
            }
        }
        used
    }

    /// Set the spring lengths and take the node positions that will be drawn.
    fn prepare(&mut self, used: usize) {
        for i in 0..SEGMENTS - 1 {
            self.chain.lengths[i] = self.steps[i].x * SCALAR * 0.5;
        }
        for i in 0..used.min(SEGMENTS) {
            let node = if i == 0 {
                self.chain.anchor
            } else {
                self.chain.nodes[i].pos
            };
            self.points[i] = node * (1.0 / SCALAR);
        }
        if self.chain.double && used < SEGMENTS {
            self.points[used] = self.chain.tail * (1.0 / SCALAR);
        }
        if self.kind != Kind::Tether {
            self.swing_drawn = self.swing;
        }
    }

    fn sprung(&mut self, start: Start, hang: Hang, kind: Kind) {
        self.kind = kind;
        self.hang = hang;
        self.begin(start, start.cell);
        self.chain.anchor = start.at * SCALAR;
        self.chain.double = false;
        self.hold(self.chain.anchor);
        self.goal = start.at;
        self.chain.count = 2;
    }

    /// A sprite that wobbles around its place.
    pub fn bob(&mut self, start: Start, hang: Hang) {
        self.sprung(start, hang, Kind::Bob);
        self.prepare(SEGMENTS);
        self.finish_set();
    }

    /// A sprite hanging from one end, pointing at a sprung weight.
    pub fn dangle(&mut self, start: Start, mut hang: Hang, sheet: &Sheet) {
        if hang.mirrored {
            hang.rotation -= PI;
        }
        self.sprung(start, hang, Kind::Dangle);
        self.points[0] = self.goal;
        if let Some(art) = sheet.cell(start.cell) {
            self.goal = self.goal + vec2(reach(art), 0.0).rotated(hang.rotation);
        }
        self.prepare(SEGMENTS);
        self.finish_set();
    }

    /// The body cell of a bobbing rope.
    pub fn bob_cell(&self) -> Option<i32> {
        (self.kind == Kind::Bob).then_some(self.cells[0])
    }

    pub fn update(&mut self) {
        if self.kind != Kind::Tether {
            self.spring_swing();
        }
        self.chain.run(UPDATE_SECONDS);
        let steps = self.steps;
        self.chain.limit(|i| steps[i].x.abs());
    }

    fn spring_swing(&mut self) {
        let (stiffness, friction, gravity) = (800.0, 20.0, 1000.0);
        if (self.swing - self.goal).length().powi(2) > 20000.0 {
            self.swing = self.goal;
            self.swing_velocity = Vec2::default();
        }
        let dt = UPDATE_SECONDS;
        let v = self.swing_velocity
            + (self.goal - self.swing) * (dt * stiffness)
            + vec2(0.0, gravity * dt);
        self.swing_velocity = v - v * (friction * dt);
        self.swing = self.swing + self.swing_velocity * dt;
    }

    /// The offset of a bobbing sprite from its place.
    fn wobble(&self) -> Vec2 {
        let (reach, give) = (0.35_f32, 0.15);
        let away = self.swing_drawn - self.goal;
        away.normalized() * (away.length() * give).min(reach)
    }

    /// Draw the clothing that covers a bobbing body sprite.
    pub fn draw_bob_clothes(&self, canvas: &mut Canvas, sheet: &Sheet, cell: i32, tint: [f32; 3]) {
        if let Some(art) = sheet.cell(cell) {
            let sprite = self.hung_sprite(self.goal + self.wobble(), self.hang.rotation, 1.0, tint);
            canvas.sprite(&sheet.image, art, &sprite);
        }
    }

    fn hung_sprite(&self, pos: Vec2, rotation: f32, stretch: f32, tint: [f32; 3]) -> Sprite {
        Sprite {
            pos,
            rotation,
            scale: self.hang.scale * vec2(stretch, 1.0) * 0.5,
            mirrored: self.hang.mirrored,
            tint,
        }
    }

    pub fn draw(&mut self, canvas: &mut Canvas, sheet: &Sheet, tint: [f32; 3]) {
        match self.kind {
            Kind::Bob => self.draw_bob_clothes(canvas, sheet, self.cells[0], tint),
            Kind::Dangle => self.draw_dangle(canvas, sheet, tint),
            Kind::Tether => self.draw_tether(canvas, sheet, tint),
        }
    }

    fn draw_dangle(&mut self, canvas: &mut Canvas, sheet: &Sheet, tint: [f32; 3]) {
        let Some(art) = sheet.cell(self.cells[0]) else {
            return;
        };
        let length = (self.swing_drawn - self.points[0]).length();
        let mut stretch = ((length / reach(art).max(0.001) + 1.0) / 2.0).min(1.5);
        if !self.was_active || self.was_mirrored != self.hang.mirrored {
            self.swing = self.goal;
            self.swing_drawn = self.goal;
            stretch = 1.0;
        }
        self.was_mirrored = self.hang.mirrored;
        let turn = if self.hang.mirrored { PI } else { 0.0 };
        let rotation = angle(self.swing_drawn, self.points[0]) + turn;
        let sprite = self.hung_sprite(self.points[0], rotation, stretch, tint);
        canvas.sprite(&sheet.image, art, &sprite);
    }

    fn draw_tether(&mut self, canvas: &mut Canvas, sheet: &Sheet, tint: [f32; 3]) {
        if self.chain.double {
            if self.connections != 2 {
                if self.connections > 2 {
                    self.connections = 0;
                }
                return;
            }
            self.connections = 0;
            for i in 0..SEGMENTS {
                if self.cells[i] < 0 {
                    self.chain.nodes[i].pos = self.chain.tail;
                    self.chain.nodes[i].vel = Vec2::default();
                }
            }
        }
        if self.active && !self.was_active {
            self.prepare(SEGMENTS);
            self.chain.reset();
        }
        for k in 0..SEGMENTS - 1 {
            let Some(art) = sheet.cell(self.cells[k]) else {
                continue;
            };
            if self.steps[k].x.abs() < 0.001 {
                continue;
            }
            let length = (self.points[k + 1] - self.points[k]).length();
            let sprite = Sprite {
                pos: self.points[k],
                rotation: angle(self.points[k + 1], self.points[k]),
                scale: vec2(length / (self.steps[k].x * 0.5), 1.0) * 0.5,
                mirrored: false,
                tint,
            };
            canvas.sprite(&sheet.image, art, &sprite);
        }
    }
}

/// Length of a dangling sprite from its origin, in world units.
fn reach(art: &sas_parser::xtexture::XSpriteRaw) -> f32 {
    ((art.src_rect.0 + art.src_rect.2) as f32 - art.origin.0) * 0.5
}
