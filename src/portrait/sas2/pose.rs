//! Keyframe timing and the lerped skeleton (CharAnim.Update and CharDraw.UpdateLerpedSkeleton).

use super::assets::{Sheet, item};
use super::math::{Vec2, lerp_rotation, vec2, wrap_angle};
use sas_parser::char_def::{Animation, Frame, Part};
use sas_parser::subflags::SubFlagDefCatalog;

/// The game runs at 60 updates per second and animations at 30 ticks per second.
pub const UPDATE_SECONDS: f32 = 1.0 / 60.0;
const UPDATES_PER_TICK: i32 = 2;

/// Position in an animation, counted in game updates.
#[derive(Debug, Clone, Copy, Default)]
pub struct Clock {
    pub key: usize,
    updates: i32,
}

impl Clock {
    pub fn advance(&mut self, animation: &Animation) {
        let length = |key: usize| animation.key_frames[key].duration.max(1) * UPDATES_PER_TICK;
        self.updates += 1;
        if self.updates > length(self.key) {
            self.updates -= length(self.key);
            self.key = (self.key + 1) % animation.key_frames.len();
        }
    }

    /// How far the pose has moved toward the next keyframe, in the game's steps of one or two ticks.
    pub fn blend(&self, animation: &Animation) -> f32 {
        let duration = animation.key_frames[self.key].duration.max(1);
        let length = duration as f32;
        let ticks = self.updates as f32 / UPDATES_PER_TICK as f32;
        let mut t = (ticks / length).min(1.0);
        t = (t * length) as i32 as f32 / length;
        if duration > 8 {
            t = (t * (length / 2.0)) as i32 as f32 / (length / 2.0);
        }
        t
    }
}

/// Where one part of the frame is drawn.
#[derive(Debug, Clone, Copy, Default)]
pub struct PartPose {
    pub pos: Vec2,
    pub rotation: f32,
    pub scale: Vec2,
}

/// Draw facing 0 of the game, which is what the load screen uses: x and rotations are mirrored.
fn mirrored(v: (f32, f32)) -> Vec2 {
    vec2(-v.0, v.1)
}

fn can_lerp(a: &Part, b: &Part) -> bool {
    a.idx >= 0 && b.idx >= 0 && a.idx == b.idx && a.flip == b.flip
}

fn lerped(a: &Part, b: &Part, t: f32) -> PartPose {
    PartPose {
        pos: mirrored(a.location).lerp(mirrored(b.location), t),
        rotation: lerp_rotation(-a.rotation, -b.rotation, t),
        scale: Vec2::from(a.scaling).lerp(b.scaling.into(), t),
    }
}

/// Place a parented part relative to its already placed parent.
fn attach(pose: &mut PartPose, parent: PartPose, a: &Part, b: &Part, t: f32) {
    let offset = mirrored(a.parent_loc_offset).lerp(mirrored(b.parent_loc_offset), t);
    let from = -a.parent_rotation_offset;
    let turn = wrap_angle(-b.parent_rotation_offset - from);
    pose.pos = parent.pos + offset.rotated(parent.rotation);
    pose.rotation = parent.rotation + from + turn * t;
}

/// The head part is drawn a little smaller.
fn has_ears(part: &Part, body: &Sheet, flags: &SubFlagDefCatalog) -> bool {
    body.cell(part.idx).is_some_and(|cell| {
        cell.subflags
            .iter()
            .any(|sub| item(flags, sub, "Face") == Some("Ears"))
    })
}

pub fn skeleton(
    frame: &Frame,
    next: &Frame,
    t: f32,
    body: &Sheet,
    flags: &SubFlagDefCatalog,
) -> Vec<PartPose> {
    let parts = &frame.parts;
    let mut poses: Vec<PartPose> = parts
        .iter()
        .enumerate()
        .map(|(i, part)| {
            let other = next.parts.get(i).filter(|o| can_lerp(part, o));
            let mut pose = lerped(part, other.unwrap_or(part), t);
            if has_ears(part, body, flags) {
                pose.scale = pose.scale * 0.92;
            }
            pose
        })
        .collect();
    // Parents first, so every child sees a final parent.
    let mut order: Vec<usize> = (0..parts.len()).collect();
    order.sort_by_key(|&i| depth(parts, i));
    for i in order {
        let Some(parent) = parent_of(parts, i) else {
            continue;
        };
        let part = &parts[i];
        let other = next.parts.get(i).filter(|o| can_lerp(part, o));
        let parent_pose = poses[parent];
        attach(&mut poses[i], parent_pose, part, other.unwrap_or(part), t);
    }
    poses
}

fn parent_of(parts: &[Part], i: usize) -> Option<usize> {
    let parent = usize::try_from(parts[i].parent).ok()?;
    (parent < parts.len() && parts[i].idx > -1).then_some(parent)
}

fn depth(parts: &[Part], mut i: usize) -> usize {
    let mut depth = 0;
    while depth < parts.len() {
        let Some(parent) = parent_of(parts, i) else {
            break;
        };
        i = parent;
        depth += 1;
    }
    depth
}
