//! The mass spring rope of EditorCommon's Common.physics.RopeSimulation.

use super::math::{Vec2, vec2};

const MASSES: usize = 6;
const MASS: f32 = 0.1;
const STIFFNESS: f32 = 1000.0;
const SPRING_FRICTION: f32 = 0.5;
const AIR_FRICTION: f32 = 0.9;
const GRAVITY: f32 = 10.0;
const MAX_STEP: f32 = 0.008;
/// World units are scaled by this inside the simulation.
pub const SCALAR: f32 = 0.002;

#[derive(Clone, Copy, Default)]
pub struct Node {
    pub pos: Vec2,
    pub vel: Vec2,
    force: Vec2,
}

#[derive(Clone)]
pub struct Chain {
    pub nodes: [Node; MASSES],
    pub lengths: [f32; MASSES - 1],
    pub anchor: Vec2,
    pub tail: Vec2,
    /// Both ends are pinned.
    pub double: bool,
    /// Simulated masses, 2 for dangling and bobbing sprites.
    pub count: usize,
}

impl Chain {
    pub fn new(length: f32) -> Self {
        let mut nodes = [Node::default(); MASSES];
        for (i, node) in nodes.iter_mut().enumerate() {
            node.pos = vec2(0.0, length * 1.1 * i as f32);
        }
        Self {
            nodes,
            lengths: [length; MASSES - 1],
            anchor: Vec2::default(),
            tail: Vec2::default(),
            double: false,
            count: MASSES,
        }
    }

    /// Hang straight down from the anchor.
    pub fn reset(&mut self) {
        let mut pos = self.anchor;
        for i in 0..MASSES {
            if i > 0 {
                pos.y += self.lengths[i - 1] * 1.1;
            }
            self.nodes[i] = Node {
                pos,
                ..Node::default()
            };
        }
    }

    /// Advance by one game update.
    pub fn run(&mut self, seconds: f32) {
        let steps = (seconds / MAX_STEP) as u32 + 1;
        for _ in 0..steps {
            self.step(seconds / steps as f32);
        }
    }

    fn step(&mut self, dt: f32) {
        for node in &mut self.nodes[..self.count] {
            node.force = Vec2::default();
        }
        for i in 0..self.count - 1 {
            self.solve_spring(i);
        }
        for node in &mut self.nodes[..self.count] {
            node.force = node.force + vec2(0.0, GRAVITY * MASS) - node.vel * AIR_FRICTION;
            node.vel = node.vel + node.force * (dt / MASS);
            node.pos = node.pos + node.vel * dt;
        }
        self.nodes[0].pos = self.anchor;
        self.nodes[0].vel = Vec2::default();
        if self.double {
            self.nodes[self.count - 1].pos = self.tail;
            self.nodes[self.count - 1].vel = Vec2::default();
        }
    }

    fn solve_spring(&mut self, i: usize) {
        let length = self.lengths[i];
        let (a, b) = (self.nodes[i], self.nodes[i + 1]);
        let mut delta = a.pos - b.pos;
        let mut distance = delta.length().min(100.0);
        if distance > length * 1.1 {
            delta = delta.normalized() * (length * 1.1);
            self.nodes[i + 1].pos = a.pos - delta;
            distance = delta.length();
        }
        let mut force = Vec2::default();
        if distance > length && distance != 0.0 {
            force = delta * (1.0 / distance) * ((distance - length) * -STIFFNESS);
        }
        force = force - (a.vel - b.vel) * SPRING_FRICTION;
        self.nodes[i].force = self.nodes[i].force + force;
        let below = &mut self.nodes[i + 1];
        below.force = below.force - force;
        if below.pos.y < a.pos.y && below.force.y < 0.0 {
            below.force.y = 1.0;
        }
    }

    /// Keep each segment within its limit, given in world units.
    pub fn limit(&mut self, limits: impl Fn(usize) -> f32) {
        for i in 1..MASSES {
            let delta = (self.nodes[i].pos - self.nodes[i - 1].pos) * (1.0 / SCALAR);
            let max = limits(i - 1);
            if delta.length() > max {
                self.nodes[i].pos = self.nodes[i - 1].pos + delta.normalized() * (max * SCALAR);
            }
        }
    }
}
