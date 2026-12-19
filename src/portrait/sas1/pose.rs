//! The idle loop of the player, quantized and interpolated like the game's skeleton.

use sas_parser::char_def::{Frame, Part};
use sas_parser::sas1::Sas1CharDef;
use std::f32::consts::{FRAC_PI_2, PI};

/// The game counts animation durations in thirtieths of a second.
const TICKS_PER_SECOND: f32 = 30.0;

/// A part placed for one step of the animation, feet at the origin.
#[derive(Clone, Debug)]
pub struct PosedPart {
    pub idx: i32,
    pub location: (f32, f32),
    pub rotation: f32,
    pub scaling: (f32, f32),
    pub flip: i32,
    pub parent: i32,
}

impl PosedPart {
    /// The load screen draws the character facing right, where unflipped parts are unmirrored.
    pub fn facing(&self) -> bool {
        self.flip == 0
    }
}

pub struct Step {
    pub parts: Vec<PosedPart>,
    pub seconds: f32,
}

fn posed(part: &Part) -> PosedPart {
    PosedPart {
        idx: part.idx,
        location: part.location,
        rotation: part.rotation,
        scaling: part.scaling,
        flip: part.flip,
        parent: part.parent,
    }
}

fn mix(from: (f32, f32), to: (f32, f32), t: f32) -> (f32, f32) {
    (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t)
}

fn mix_angle(from: f32, to: f32, t: f32) -> f32 {
    from + ((to - from + PI).rem_euclid(2.0 * PI) - PI) * t
}

fn can_mix(part: &Part, next: &Part) -> bool {
    part.idx >= 0 && part.idx == next.idx && part.flip == next.flip
}

/// The pose a fraction `t` of the way from `frame` to `next`.
pub fn interpolate(frame: &Frame, next: &Frame, t: f32) -> Vec<PosedPart> {
    let pairs: Vec<Option<&Part>> = frame
        .parts
        .iter()
        .enumerate()
        .map(|(index, part)| next.parts.get(index).filter(|next| can_mix(part, next)))
        .collect();
    let mut parts: Vec<PosedPart> = frame.parts.iter().map(posed).collect();
    for ((part, from), to) in parts.iter_mut().zip(&frame.parts).zip(&pairs) {
        if let Some(to) = to {
            part.location = mix(from.location, to.location, t);
            part.rotation = mix_angle(from.rotation, to.rotation, t);
            part.scaling = mix(from.scaling, to.scaling, t);
        }
    }
    // Attached parts follow their parent. Parents are resolved first, however the parts are ordered.
    let mut done: Vec<bool> = frame
        .parts
        .iter()
        .zip(&pairs)
        .map(|(part, pair)| pair.is_none() || usize::try_from(part.parent).is_err())
        .collect();
    for _ in 0..parts.len() {
        for index in 0..parts.len() {
            let from = &frame.parts[index];
            let (Some(to), Ok(parent)) = (pairs[index], usize::try_from(from.parent)) else {
                continue;
            };
            if done[index] || !done.get(parent).copied().unwrap_or(true) {
                continue;
            }
            let Some(anchor) = parts.get(parent).cloned() else {
                continue;
            };
            let offset = mix(from.parent_loc_offset, to.parent_loc_offset, t);
            let (sin, cos) = anchor.rotation.sin_cos();
            let (side_sin, side_cos) = (anchor.rotation + FRAC_PI_2).sin_cos();
            parts[index].location = (
                anchor.location.0 + cos * offset.0 + side_cos * offset.1,
                anchor.location.1 + sin * offset.0 + side_sin * offset.1,
            );
            parts[index].rotation = anchor.rotation
                + mix_angle(from.parent_rotation_offset, to.parent_rotation_offset, t);
            done[index] = true;
        }
    }
    parts
}

/// The animation the game plays for "idle" with a weapon of `weapon_type`, as in `CharAnimWeaponMap`.
pub fn idle_animation(weapon_type: Option<i32>, two_handed: bool) -> &'static str {
    match (weapon_type, two_handed) {
        (Some(8), _) => "bidle",
        (Some(9 | 10 | 14 | 15 | 16), _) => "hidle",
        (Some(0 | 1 | 19), true) => "nidle",
        (Some(2 | 3 | 11 | 20 | 21), true) => "didle",
        (Some(4 | 5 | 7 | 12 | 13), true) => "hidle",
        (Some(6), true) => "dridle",
        (Some(18), true) => "fidle",
        (Some(6 | 7 | 12 | 17), false) => "ridle",
        _ => "idle",
    }
}

/// Every distinct step of one looping animation, falling back to plain idle.
pub fn idle_steps(body: &Sas1CharDef, name: &str) -> Vec<Step> {
    let Some(animation) = body.animation(name).or_else(|| body.animation("idle")) else {
        return Vec::new();
    };
    let frame = |reference: i32| {
        body.frames
            .get(usize::try_from(reference).ok()?)
            .and_then(Option::as_ref)
    };
    let keys: Vec<_> = animation
        .key_frames
        .iter()
        .take_while(|key| key.frame_ref >= 0)
        .collect();
    let mut steps = Vec::new();
    for (index, key) in keys.iter().enumerate() {
        let Some(current) = frame(key.frame_ref) else {
            continue;
        };
        let next = frame(keys[(index + 1) % keys.len()].frame_ref).filter(|_| key.lerp);
        let duration = key.duration.max(1);
        // Long keyframes advance in steps of two ticks.
        let stride = if duration > 8 { 2 } else { 1 };
        for tick in (0..duration).step_by(stride as usize) {
            let parts = match next {
                Some(next) => interpolate(current, next, tick as f32 / duration as f32),
                None => current.parts.iter().map(posed).collect(),
            };
            steps.push(Step {
                parts,
                seconds: stride.min(duration - tick) as f32 / TICKS_PER_SECOND,
            });
        }
    }
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weapons_change_the_idle_animation_as_in_game() {
        assert_eq!(idle_animation(None, false), "idle");
        assert_eq!(idle_animation(Some(0), true), "nidle");
        assert_eq!(idle_animation(Some(7), false), "ridle");
        assert_eq!(idle_animation(Some(7), true), "hidle");
        assert_eq!(idle_animation(Some(8), false), "bidle");
    }

    #[test]
    fn attached_parts_follow_their_parent() {
        let part = |x: f32, parent: i32| Part {
            idx: 1,
            location: (x, 0.0),
            rotation: 0.0,
            scaling: (1.0, 1.0),
            flip: 0,
            parent,
            parent_loc_offset: (5.0, 0.0),
            parent_rotation_offset: 0.0,
        };
        // The child comes before its parent in the list.
        let frame = Frame {
            parts: vec![part(100.0, 1), part(0.0, -1)],
        };
        let next = Frame {
            parts: vec![part(100.0, 1), part(10.0, -1)],
        };
        let pose = interpolate(&frame, &next, 0.5);
        assert_eq!(pose[1].location, (5.0, 0.0));
        assert_eq!(pose[0].location, (10.0, 0.0));
    }
}
