//! Animated character portraits of the save list, drawn with gear and weapons as on the games' load screens.
//!
//! Each renderer bakes the idle loop into frames. Frames are drawn on a canvas of [`CANVAS`] pixels at
//! scale 1 of the game's character units, with the character's location (between the feet) at [`ORIGIN`].

use image::RgbaImage;

pub mod sas1;
pub mod sas2;

pub const CANVAS: (u32, u32) = (320, 330);
pub const ORIGIN: (f32, f32) = (160.0, 280.0);

/// One step of the idle loop.
pub struct PortraitFrame {
    pub image: RgbaImage,
    pub seconds: f32,
}

/// The idle loop of one character, cropped to the area it covers.
pub struct Portrait {
    pub frames: Vec<PortraitFrame>,
    /// Canvas position of the cropped frames' top left corner.
    pub offset: (u32, u32),
}

impl Portrait {
    /// Crop canvas sized frames to their shared opaque area and merge repeated steps.
    pub fn from_canvas_frames(frames: Vec<PortraitFrame>) -> Self {
        let mut bounds: Option<(u32, u32, u32, u32)> = None;
        for frame in &frames {
            for (x, y, pixel) in frame.image.enumerate_pixels() {
                if pixel[3] > 0 {
                    let (x0, y0, x1, y1) = bounds.unwrap_or((x, y, x, y));
                    bounds = Some((x0.min(x), y0.min(y), x1.max(x), y1.max(y)));
                }
            }
        }
        let (x0, y0, x1, y1) = bounds.unwrap_or((0, 0, 0, 0));
        let mut cropped: Vec<PortraitFrame> = Vec::new();
        for frame in frames {
            let image = image::imageops::crop_imm(&frame.image, x0, y0, x1 - x0 + 1, y1 - y0 + 1)
                .to_image();
            match cropped.last_mut() {
                Some(last) if last.image == image => last.seconds += frame.seconds,
                _ => cropped.push(PortraitFrame {
                    image,
                    seconds: frame.seconds,
                }),
            }
        }
        Self {
            frames: cropped,
            offset: (x0, y0),
        }
    }
}

/// Index of the frame shown `seconds` into a loop of frame lengths, and how long until the next one.
pub fn frame_at(lengths: &[f32], seconds: f64) -> (usize, f32) {
    let total: f64 = lengths.iter().map(|length| f64::from(*length)).sum();
    if lengths.len() < 2 || total <= 0.0 {
        return (0, f32::INFINITY);
    }
    let mut left = seconds.rem_euclid(total) as f32;
    for (index, length) in lengths.iter().enumerate() {
        if left < *length {
            return (index, length - left);
        }
        left -= length;
    }
    (lengths.len() - 1, 0.0)
}
