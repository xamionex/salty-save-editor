//! Alpha blending rasterizer for the game's sprites and cloth meshes.

use super::math::{Vec2, vec2};
use crate::portrait::{CANVAS, ORIGIN};
use image::RgbaImage;
use sas_parser::xtexture::XSpriteRaw;

/// A mesh corner: position in character space and texture position in sheet pixels.
#[derive(Clone, Copy, Default)]
pub struct Vertex {
    pub pos: Vec2,
    pub uv: Vec2,
}

/// Target of one portrait frame. A canvas without pixels ignores all drawing, which keeps warmup cheap.
pub struct Canvas {
    pixels: Vec<[f32; 4]>,
}

/// One XNA style sprite draw.
pub struct Sprite {
    pub pos: Vec2,
    pub rotation: f32,
    pub scale: Vec2,
    /// Mirror the art about the cell center, mirroring the origin with it.
    pub mirrored: bool,
    pub tint: [f32; 3],
}

impl Canvas {
    pub fn blank() -> Self {
        Self {
            pixels: vec![[0.0; 4]; (CANVAS.0 * CANVAS.1) as usize],
        }
    }

    pub fn discard() -> Self {
        Self { pixels: Vec::new() }
    }

    /// Draw a sheet cell around its own origin.
    pub fn sprite(&mut self, sheet: &RgbaImage, cell: &XSpriteRaw, sprite: &Sprite) {
        let (x, y, w, _) = cell.src_rect;
        let mut origin = vec2(cell.origin.0 - x as f32, cell.origin.1 - y as f32);
        if sprite.mirrored {
            origin.x = w as f32 - origin.x;
        }
        self.sprite_at(sheet, cell, origin, sprite);
    }

    /// Draw a sheet cell with an explicit cell local origin, already mirrored when needed.
    pub fn sprite_at(
        &mut self,
        sheet: &RgbaImage,
        cell: &XSpriteRaw,
        origin: Vec2,
        sprite: &Sprite,
    ) {
        let (x, y, w, h) = cell.src_rect;
        let (w, h) = (w as f32, h as f32);
        let corner = |cx: f32, cy: f32| {
            let u = if sprite.mirrored { w - cx } else { cx };
            Vertex {
                pos: sprite.pos + ((vec2(cx, cy) - origin) * sprite.scale).rotated(sprite.rotation),
                uv: vec2(x as f32 + u, y as f32 + cy),
            }
        };
        let quad = [
            corner(0.0, 0.0),
            corner(w, 0.0),
            corner(w, h),
            corner(0.0, h),
        ];
        let clip = cell.src_rect;
        self.triangle(sheet, clip, [quad[0], quad[1], quad[2]], sprite.tint);
        self.triangle(sheet, clip, [quad[0], quad[2], quad[3]], sprite.tint);
    }

    pub fn triangle(
        &mut self,
        sheet: &RgbaImage,
        clip: (i32, i32, i32, i32),
        mut v: [Vertex; 3],
        tint: [f32; 3],
    ) {
        if self.pixels.is_empty() {
            return;
        }
        for vertex in &mut v {
            vertex.pos = vertex.pos + Vec2::from(ORIGIN);
        }
        let mut area = edge(v[0].pos, v[1].pos, v[2].pos);
        if !area.is_finite() || area.abs() < 1e-4 {
            return;
        }
        if area < 0.0 {
            v.swap(1, 2);
            area = -area;
        }
        let min = |f: fn(Vec2) -> f32| v.iter().map(|p| f(p.pos)).fold(f32::MAX, f32::min);
        let max = |f: fn(Vec2) -> f32| v.iter().map(|p| f(p.pos)).fold(f32::MIN, f32::max);
        let x0 = min(|p| p.x).floor().max(0.0) as u32;
        let y0 = min(|p| p.y).floor().max(0.0) as u32;
        let x1 = (max(|p| p.x).ceil().max(0.0) as u32).min(CANVAS.0);
        let y1 = (max(|p| p.y).ceil().max(0.0) as u32).min(CANVAS.1);
        let edges = [
            (v[1].pos, v[2].pos),
            (v[2].pos, v[0].pos),
            (v[0].pos, v[1].pos),
        ];
        for y in y0..y1 {
            for x in x0..x1 {
                let p = vec2(x as f32 + 0.5, y as f32 + 0.5);
                let w = edges.map(|(a, b)| edge(a, b, p));
                // Pixels on a shared edge belong to exactly one of the two triangles.
                if !(0..3).all(|i| w[i] > 0.0 || (w[i] == 0.0 && owns(edges[i].0, edges[i].1))) {
                    continue;
                }
                let uv = (v[0].uv * w[0] + v[1].uv * w[1] + v[2].uv * w[2]) * (1.0 / area);
                let texel = sample(sheet, clip, uv);
                if texel[3] <= 0.0 {
                    continue;
                }
                let target = &mut self.pixels[(y * CANVAS.0 + x) as usize];
                for c in 0..3 {
                    target[c] = texel[c] * tint[c] + target[c] * (1.0 - texel[3]);
                }
                target[3] = texel[3] + target[3] * (1.0 - texel[3]);
            }
        }
    }

    /// Straight alpha image of the canvas.
    pub fn into_image(self) -> RgbaImage {
        let mut image = RgbaImage::new(CANVAS.0, CANVAS.1);
        for (pixel, value) in image.pixels_mut().zip(self.pixels) {
            let alpha = (value[3] * 255.0).round().clamp(0.0, 255.0) as u8;
            if alpha == 0 {
                continue;
            }
            for c in 0..3 {
                pixel[c] = (value[c] / value[3] * 255.0).round().clamp(0.0, 255.0) as u8;
            }
            pixel[3] = alpha;
        }
        image
    }
}

fn edge(a: Vec2, b: Vec2, p: Vec2) -> f32 {
    (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)
}

fn owns(a: Vec2, b: Vec2) -> bool {
    b.y < a.y || (b.y == a.y && b.x > a.x)
}

/// Premultiplied bilinear sample, clamped to the cell.
fn sample(sheet: &RgbaImage, clip: (i32, i32, i32, i32), uv: Vec2) -> [f32; 4] {
    let (cx, cy, cw, ch) = clip;
    let max_x = (cx + cw - 1).min(sheet.width() as i32 - 1);
    let max_y = (cy + ch - 1).min(sheet.height() as i32 - 1);
    let (min_x, min_y) = (cx.max(0), cy.max(0));
    if max_x < min_x || max_y < min_y {
        return [0.0; 4];
    }
    let (fx, fy) = (uv.x - 0.5, uv.y - 0.5);
    let (tx, ty) = (fx - fx.floor(), fy - fy.floor());
    let mut out = [0.0; 4];
    for (dx, wx) in [(0, 1.0 - tx), (1, tx)] {
        for (dy, wy) in [(0, 1.0 - ty), (1, ty)] {
            let x = (fx.floor() as i32 + dx).clamp(min_x, max_x);
            let y = (fy.floor() as i32 + dy).clamp(min_y, max_y);
            let pixel = sheet.get_pixel(x as u32, y as u32);
            // The sheets hold straight alpha, premultiply before filtering so clear texels add nothing.
            let alpha = f32::from(pixel[3]) / 255.0 * wx * wy;
            for c in 0..3 {
                out[c] += f32::from(pixel[c]) / 255.0 * alpha;
            }
            out[3] += alpha;
        }
    }
    out
}
