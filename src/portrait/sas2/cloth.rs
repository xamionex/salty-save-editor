//! Cloth sheets and the foot to hip skirt (CharPhysicsSetCloth and CharPhysicsSetSkirt).

use super::assets::{Sheet, item};
use super::math::{Vec2, angle, vec2, wrap_angle};
use super::pose::{PartPose, UPDATE_SECONDS};
use super::raster::{Canvas, Vertex};
use super::sim::{Chain, SCALAR};
use sas_parser::char_def::Frame;
use sas_parser::subflags::SubFlagDefCatalog;

const COLUMNS: usize = 3;
const ROWS: usize = 6;

pub const LAYER_BACK: i32 = 1;
pub const LAYER_DRAWN: i32 = 4;
const LAYER_OVER_PANTS: i32 = 2;
const LAYER_FRONT: i32 = 3;

/// Triangles of the 3 by 6 node grid, nodes numbered column by column.
const INDICES: [usize; 60] = [
    17, 16, 11, 11, 16, 10, 16, 15, 10, 10, 15, 9, 15, 14, 9, 9, 14, 8, 14, 13, 8, 8, 13, 7, 13,
    12, 7, 7, 12, 6, 11, 10, 5, 5, 10, 4, 10, 9, 4, 4, 9, 3, 9, 8, 3, 3, 8, 2, 8, 7, 2, 2, 7, 1, 7,
    6, 1, 1, 6, 0,
];

#[derive(Clone)]
pub struct Cloth {
    columns: [Chain; COLUMNS],
    cell: i32,
    max_length: f32,
    new_character: bool,
    pub active: bool,
    pub was_active: bool,
    pub layer: i32,
    pub part: usize,
}

impl Cloth {
    pub fn new() -> Self {
        Self {
            columns: std::array::from_fn(|_| Chain::new(0.02)),
            cell: -1,
            max_length: 30.0,
            new_character: true,
            active: false,
            was_active: false,
            layer: 0,
            part: 0,
        }
    }

    /// The sheet of cloth hanging from a part.
    pub fn link(
        &mut self,
        part: usize,
        cell: i32,
        layer: i32,
        sheet: &Sheet,
        over_pants: Option<usize>,
        frame_parts: usize,
    ) {
        let Some(art) = sheet.cell(cell) else {
            return;
        };
        self.cell = cell;
        self.layer = layer;
        self.active = true;
        let height = art.src_rect.3 as f32;
        self.max_length = height * 2.0;
        for column in &mut self.columns {
            column.lengths = [height / 6.0 * SCALAR * 0.525; 5];
        }
        self.part = match layer {
            LAYER_OVER_PANTS => over_pants.map_or(part, |p| p.max(part)),
            LAYER_FRONT => part.max(frame_parts.saturating_sub(1)),
            _ => part,
        };
    }

    /// Where the top of one column is held.
    pub fn pin(&mut self, column: usize, at: Vec2) {
        self.active = true;
        let chain = &mut self.columns[column];
        chain.anchor = at * SCALAR;
        if !self.was_active {
            let mut pos = chain.anchor;
            for i in 0..ROWS {
                if i > 0 {
                    pos.y += chain.lengths[i - 1] * SCALAR;
                }
                chain.nodes[i].pos = pos;
            }
        }
    }

    pub fn update(&mut self) {
        for column in &mut self.columns {
            column.run(UPDATE_SECONDS);
        }
        let max = self.max_length;
        for column in &mut self.columns {
            column.limit(|_| max);
        }
    }

    pub fn draw(&mut self, canvas: &mut Canvas, sheet: &Sheet) {
        if self.new_character || (self.active && !self.was_active) {
            self.new_character = false;
            self.columns.iter_mut().for_each(Chain::reset);
        }
        let Some(art) = sheet.cell(self.cell) else {
            return;
        };
        let (x, y, w, h) = art.src_rect;
        let vertices: [Vertex; COLUMNS * ROWS] = std::array::from_fn(|i| {
            let (column, row) = (i / ROWS, i % ROWS);
            let chain = &self.columns[column];
            let node = if row == 0 {
                chain.anchor
            } else {
                chain.nodes[row].pos
            };
            Vertex {
                pos: node * (1.0 / SCALAR),
                uv: vec2(
                    x as f32 + column as f32 / 2.0 * w as f32,
                    y as f32 + row as f32 / 5.0 * h as f32,
                ),
            }
        });
        for t in INDICES.as_chunks::<3>().0 {
            let corners = [vertices[t[0]], vertices[t[1]], vertices[t[2]]];
            canvas.triangle(&sheet.image, art.src_rect, corners, [1.0; 3]);
        }
    }
}

/// Hip, knee and foot points of both legs.
pub struct Skirt {
    points: [Vec2; 6],
}

impl Skirt {
    /// Gather the leg points from the body cells, returning the skirt and the part it is drawn after.
    pub fn from_frame(
        frame: &Frame,
        poses: &[PartPose],
        body: &Sheet,
        flags: &SubFlagDefCatalog,
    ) -> Option<(Self, usize)> {
        let mut points = [Vec2::default(); 6];
        let mut found = [0usize; 3];
        let mut after = 0;
        for (i, part) in frame.parts.iter().enumerate() {
            let Some(cell) = body.cell(part.idx) else {
                continue;
            };
            for sub in &cell.subflags {
                let set = match item(flags, sub, "Character") {
                    Some("-Foot") => 0,
                    Some("-Calf") => 1,
                    Some("-Thigh") => 2,
                    _ => continue,
                };
                if found[set] < 2 {
                    points[set * 2 + found[set]] = poses[i].pos;
                    found[set] += 1;
                    after = after.max(i);
                }
            }
        }
        if found != [2, 2, 2] {
            return None;
        }
        order_pair(&mut points, 4, 5, 2);
        let knees = (points[2] + points[3]) * 0.5;
        if turns_left(knees, points[0], points[1]) {
            points.swap(0, 1);
        }
        if turns_left(knees, points[5], points[4]) {
            points.swap(5, 4);
        }
        Some((Self { points }, after))
    }

    pub fn draw(&self, canvas: &mut Canvas, sheet: &Sheet, cell: i32) {
        let Some(art) = sheet.cell(cell) else {
            return;
        };
        let (x, y, w, h) = art.src_rect;
        let (left, right) = (x as f32, (x + w) as f32);
        let (top, middle, bottom) = (y as f32, (y + h / 2) as f32, (y + h) as f32);
        // Draw facing 0 keeps the texture's own column order.
        let uvs = [
            vec2(right, bottom),
            vec2(left, bottom),
            vec2(right, middle),
            vec2(left, middle),
            vec2(right, top),
            vec2(left, top),
        ];
        let vertex = |i: usize| Vertex {
            pos: self.points[i],
            uv: uvs[i],
        };
        for t in [[1, 2, 0], [1, 3, 2], [3, 4, 2], [3, 5, 4]] {
            canvas.triangle(&sheet.image, art.src_rect, t.map(vertex), [1.0; 3]);
        }
    }
}

/// Swap the knees when they are crossed as seen from between the hips.
fn order_pair(points: &mut [Vec2; 6], hip_a: usize, hip_b: usize, knee: usize) {
    let hips = (points[hip_a] + points[hip_b]) * 0.5;
    if turns_left(hips, points[knee], points[knee + 1]) {
        points.swap(knee, knee + 1);
    }
}

fn turns_left(origin: Vec2, left: Vec2, right: Vec2) -> bool {
    wrap_angle(angle(origin, right) - angle(origin, left)) < 0.0
}
