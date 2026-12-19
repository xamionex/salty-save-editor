//! Cape and coat ropes, ported from the game's `CharCloth` and `RopeSimulation`.

use super::raster::Vec2;

const SEGMENTS: usize = 6;
const SCALE: f32 = 0.002;
pub const TICK: f32 = 1.0 / 60.0;

#[derive(Clone, Copy, Default)]
struct Mass {
    position: Vec2,
    velocity: Vec2,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CapeKind {
    Cape,
    Scarf,
    Coat,
}

/// Three hanging ropes of six points. Positions are in character units with the feet at the origin.
pub struct Cloth {
    ropes: [[Mass; SEGMENTS]; 3],
    anchors: [Vec2; 3],
    kind: CapeKind,
    /// The second cloth of a coat.
    second: bool,
}

impl Cloth {
    pub fn new(kind: CapeKind, second: bool) -> Self {
        let mut cloth = Self {
            ropes: [[Mass::default(); SEGMENTS]; 3],
            anchors: [(0.0, 0.0); 3],
            kind,
            second,
        };
        let length = cloth.spring_length();
        for rope in &mut cloth.ropes {
            for (index, mass) in rope.iter_mut().enumerate() {
                mass.position = (index as f32 * length, 0.0);
            }
        }
        cloth
    }

    fn spring_length(&self) -> f32 {
        if self.kind == CapeKind::Coat || self.second {
            0.02
        } else {
            0.03
        }
    }

    /// Where the cloth hangs from when the torso part `part` (12 to 17) is at `location`.
    pub fn attach(&mut self, location: Vec2, rotation: f32, flip: bool, part: i32) {
        let (sin, cos) = rotation.sin_cos();
        for side in 0..2 {
            let number = if flip { side } else { 1 - side };
            let offset = self.offset(part, number);
            let sign = if flip { 1.0 } else { -1.0 };
            let x = location.0 + cos * offset.0 * 0.5 * sign - sin * offset.1 * 0.5;
            let y = location.1 + sin * offset.0 * 0.5 * sign + cos * offset.1 * 0.5;
            self.anchors[side * 2] = (x * SCALE, y * SCALE);
        }
        let mut middle = (
            (self.anchors[0].0 + self.anchors[2].0) / 2.0,
            (self.anchors[0].1 + self.anchors[2].1) / 2.0,
        );
        if self.kind != CapeKind::Scarf && !self.second {
            middle.1 += if matches!(part, 14 | 15) { -5.0 } else { 5.0 } * SCALE;
        }
        self.anchors[1] = middle;
    }

    fn offset(&self, part: i32, number: usize) -> Vec2 {
        let pair = |first: Vec2, second: Vec2| if number == 0 { first } else { second };
        if self.second {
            match part {
                12 | 13 => pair((13.0, 0.0), (-20.0, 0.0)),
                14 | 15 => pair((5.0, 0.0), (-15.0, 0.0)),
                16 | 17 => pair((18.0, 0.0), (-18.0, 0.0)),
                _ => (0.0, 0.0),
            }
        } else if self.kind == CapeKind::Coat {
            match part {
                12 | 13 => pair((-20.0, 0.0), (23.0, 0.0)),
                14 | 15 => pair((0.0, 0.0), (15.0, 0.0)),
                16 | 17 => pair((18.0, 0.0), (-18.0, 0.0)),
                _ => (0.0, 0.0),
            }
        } else {
            match part {
                12 => pair((-30.0, -67.0), (28.0, -73.0)),
                13 => pair((-40.0, -56.0), (8.0, -65.0)),
                14 => pair((3.0, -53.0), (16.0, -61.0)),
                15 => pair((13.0, -78.0), (-9.0, -50.0)),
                16 => pair((22.0, -71.0), (-32.0, -68.0)),
                17 => pair((12.0, -80.0), (-41.0, -56.0)),
                _ => (0.0, 0.0),
            }
        }
    }

    /// Advance the simulation by one 60 Hz frame.
    pub fn step(&mut self) {
        let substeps = (TICK / 0.008) as u32 + 1;
        let dt = TICK / substeps as f32;
        let length = self.spring_length();
        for _ in 0..substeps {
            for (rope, anchor) in self.ropes.iter_mut().zip(self.anchors) {
                operate(rope, anchor, length, dt);
            }
        }
        let limit = if self.kind == CapeKind::Coat {
            20.0
        } else {
            30.0
        } * SCALE;
        for rope in &mut self.ropes {
            for index in 1..SEGMENTS {
                let above = rope[index - 1].position;
                let dx = rope[index].position.0 - above.0;
                let dy = rope[index].position.1 - above.1;
                let distance = dx.hypot(dy);
                if distance > limit {
                    rope[index].position = (
                        above.0 + dx / distance * limit,
                        above.1 + dy / distance * limit,
                    );
                }
            }
        }
    }

    /// The 18 mesh points, rope by rope from the top down.
    pub fn nodes(&self) -> [Vec2; 18] {
        std::array::from_fn(|index| {
            let (rope, segment) = (index / SEGMENTS, index % SEGMENTS);
            let position = if segment == 0 {
                self.anchors[rope]
            } else {
                self.ropes[rope][segment].position
            };
            (position.0 / SCALE, position.1 / SCALE)
        })
    }
}

fn operate(rope: &mut [Mass; SEGMENTS], anchor: Vec2, length: f32, dt: f32) {
    let mut forces = [(0.0f32, 0.0f32); SEGMENTS];
    for index in 0..SEGMENTS - 1 {
        let (upper, lower) = (rope[index], rope[index + 1]);
        let dx = upper.position.0 - lower.position.0;
        let dy = upper.position.1 - lower.position.1;
        let distance = dx.hypot(dy);
        let mut force = (0.0, 0.0);
        if distance > length {
            let pull = (distance - length) / distance * -1000.0;
            force = (dx * pull, dy * pull);
        }
        force.0 -= (upper.velocity.0 - lower.velocity.0) * 0.5;
        force.1 -= (upper.velocity.1 - lower.velocity.1) * 0.5;
        forces[index].0 += force.0;
        forces[index].1 += force.1;
        forces[index + 1].0 -= force.0;
        forces[index + 1].1 -= force.1;
        if lower.position.1 < upper.position.1 && forces[index + 1].1 < 0.0 {
            forces[index + 1].1 = 1.0;
        }
    }
    for (mass, force) in rope.iter_mut().zip(forces) {
        let weight = 0.1;
        let x = force.0 - mass.velocity.0 * 0.9;
        let y = force.1 + 10.0 * weight - mass.velocity.1 * 0.9;
        mass.velocity.0 += x / weight * dt;
        mass.velocity.1 += y / weight * dt;
        mass.position.0 += mass.velocity.0 * dt;
        mass.position.1 += mass.velocity.1 * dt;
    }
    rope[0] = Mass {
        position: anchor,
        velocity: (0.0, 0.0),
    };
}
