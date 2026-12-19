//! The two XNA drawing primitives the game's character draw uses, in software.

use image::{Rgba, RgbaImage};

pub type Vec2 = (f32, f32);

/// One `SpriteBatch.Draw` call. `origin` is in unflipped source pixels and lands on `position`.
pub struct Sprite {
    /// Source rectangle as x, y, width, height.
    pub source: (f32, f32, f32, f32),
    pub position: Vec2,
    pub origin: Vec2,
    pub rotation: f32,
    pub scale: Vec2,
    pub flip: bool,
    pub tint: [f32; 4],
}

fn sample(sheet: &RgbaImage, x: f32, y: f32) -> [f32; 4] {
    let (x0, y0) = ((x - 0.5).floor(), (y - 0.5).floor());
    let (fx, fy) = (x - 0.5 - x0, y - 0.5 - y0);
    let mut color = [0.0; 4];
    let mut alpha = 0.0;
    for (dx, dy, weight) in [
        (0, 0, (1.0 - fx) * (1.0 - fy)),
        (1, 0, fx * (1.0 - fy)),
        (0, 1, (1.0 - fx) * fy),
        (1, 1, fx * fy),
    ] {
        let px = (x0 as i64 + dx).clamp(0, i64::from(sheet.width()) - 1) as u32;
        let py = (y0 as i64 + dy).clamp(0, i64::from(sheet.height()) - 1) as u32;
        let pixel = sheet.get_pixel(px, py);
        let weighted = weight * f32::from(pixel[3]) / 255.0;
        for channel in 0..3 {
            color[channel] += f32::from(pixel[channel]) * weighted;
        }
        alpha += weighted;
    }
    if alpha > 0.0 {
        for channel in &mut color[..3] {
            *channel /= alpha;
        }
    }
    color[3] = alpha;
    color
}

fn blend(pixel: &mut Rgba<u8>, color: [f32; 4], tint: [f32; 4]) {
    let alpha = color[3] * tint[3];
    if alpha <= 0.0 {
        return;
    }
    let below = f32::from(pixel[3]) / 255.0;
    let out = alpha + below * (1.0 - alpha);
    for channel in 0..3 {
        let value = (color[channel] * tint[channel] * alpha
            + f32::from(pixel[channel]) * below * (1.0 - alpha))
            / out;
        pixel[channel] = value.round().clamp(0.0, 255.0) as u8;
    }
    pixel[3] = (out * 255.0).round().clamp(0.0, 255.0) as u8;
}

pub fn draw_sprite(canvas: &mut RgbaImage, sheet: &RgbaImage, sprite: &Sprite) {
    let (sx, sy, width, height) = sprite.source;
    let (scale_x, scale_y) = sprite.scale;
    if width <= 0.0 || height <= 0.0 || scale_x == 0.0 || scale_y == 0.0 {
        return;
    }
    let (sin, cos) = sprite.rotation.sin_cos();
    let corners = [(0.0, 0.0), (width, 0.0), (0.0, height), (width, height)].map(|(u, v)| {
        let x = (u - sprite.origin.0) * scale_x;
        let y = (v - sprite.origin.1) * scale_y;
        (
            sprite.position.0 + cos * x - sin * y,
            sprite.position.1 + sin * x + cos * y,
        )
    });
    for (x, y) in covered(canvas, &corners) {
        let dx = x as f32 + 0.5 - sprite.position.0;
        let dy = y as f32 + 0.5 - sprite.position.1;
        let u = (cos * dx + sin * dy) / scale_x + sprite.origin.0;
        let v = (-sin * dx + cos * dy) / scale_y + sprite.origin.1;
        if u < 0.0 || v < 0.0 || u >= width || v >= height {
            continue;
        }
        let u = if sprite.flip { width - u } else { u };
        blend(
            canvas.get_pixel_mut(x, y),
            sample(sheet, sx + u, sy + v),
            sprite.tint,
        );
    }
}

/// A textured triangle, `uv` in sheet pixels. Counter clockwise triangles are culled as XNA does by default.
pub fn draw_triangle(
    canvas: &mut RgbaImage,
    sheet: &RgbaImage,
    points: [Vec2; 3],
    uv: [Vec2; 3],
    shade: f32,
) {
    let [a, b, c] = points;
    let edge = |p: Vec2, q: Vec2, r: Vec2| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
    let area = edge(a, b, c);
    if area.is_nan() || area <= 0.0 {
        return;
    }
    for (x, y) in covered(canvas, &points) {
        let p = (x as f32 + 0.5, y as f32 + 0.5);
        let weights = [
            edge(b, c, p) / area,
            edge(c, a, p) / area,
            edge(a, b, p) / area,
        ];
        if weights.iter().any(|weight| *weight < 0.0) {
            continue;
        }
        let u = (0..3).map(|i| weights[i] * uv[i].0).sum();
        let v = (0..3).map(|i| weights[i] * uv[i].1).sum();
        blend(
            canvas.get_pixel_mut(x, y),
            sample(sheet, u, v),
            [shade, shade, shade, 1.0],
        );
    }
}

/// Canvas pixels inside the bounding box of `points`.
fn covered(canvas: &RgbaImage, points: &[Vec2]) -> impl Iterator<Item = (u32, u32)> + use<> {
    let min = |values: fn(&Vec2) -> f32| points.iter().map(values).fold(f32::MAX, f32::min);
    let max = |values: fn(&Vec2) -> f32| points.iter().map(values).fold(f32::MIN, f32::max);
    let x0 = min(|p| p.0).floor().max(0.0) as u32;
    let y0 = min(|p| p.1).floor().max(0.0) as u32;
    let x1 = max(|p| p.0).ceil().clamp(0.0, canvas.width() as f32) as u32;
    let y1 = max(|p| p.1).ceil().clamp(0.0, canvas.height() as f32) as u32;
    (y0..y1).flat_map(move |y| (x0..x1).map(move |x| (x, y)))
}
