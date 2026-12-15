//! A game-neutral view of the skill tree.
//! The tree tab is written once against `TreeBackend`, and each game keeps its own save layout, node catalog, icon sheet, currency and stat rules behind it.

pub mod sas1;
pub mod sas2;

use crate::items::Icon;
use eframe::egui::{self, Rect};

/// What the canvas needs to draw and hit-test one node. Copyable, so a fresh list is cheap to build every frame.
#[derive(Clone, Copy)]
pub struct NodeGeom {
    pub id: usize,
    pub x: f32,
    pub y: f32,
    pub parents: [i32; 2],
    pub max_unlock: i32,
    pub cost: i32,
    /// Where the node's icon sits in the tree texture.
    pub uv: Rect,
}

/// One placed background image from the skill tree file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BackgroundImage {
    pub img: i32,
    pub x: f32,
    pub y: f32,
    pub rotation: f32,
    pub scale_x: f32,
    pub scale_y: f32,
}

/// Texture sheet cell used by a background image. Coordinates are in texture pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BackgroundCell {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub origin_x: f32,
    pub origin_y: f32,
}

/// Text for the sidebar of one node.
pub struct NodeText {
    pub title: String,
    pub description: String,
    pub type_line: String,
    pub value: String,
}

/// What this game calls the two currencies nodes are bought with.
pub struct Terms {
    /// "Black Starstones" or "Black Pearls".
    pub black: &'static str,
    pub gray: &'static str,
    /// Lowercase plural, such as "starstones".
    pub plural: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Currency {
    Black,
    Gray,
}

pub enum TreeStatus {
    Ready,
    /// The tree cannot be drawn yet. `error` is why loading failed, if it did.
    Missing {
        message: String,
        error: Option<String>,
    },
}

pub trait TreeBackend {
    fn status(&self) -> TreeStatus;
    fn texture(&self) -> Option<egui::TextureHandle>;
    fn nodes(&self) -> Vec<NodeGeom>;
    fn describe(&self, id: usize) -> Option<NodeText>;
    fn parent_titles(&self, id: usize) -> Vec<String>;
    fn terms(&self) -> Terms;

    fn level(&self, id: usize) -> i32;
    fn set_level(&mut self, id: usize, level: i32);
    /// Most points the player may have spent, when the game limits that. SaS2 ties it to the player level.
    fn point_budget(&self) -> Option<i32>;

    fn count(&self, currency: Currency) -> i32;
    fn adjust(&mut self, currency: Currency, delta: i32);
    fn currency_icon(&self, currency: Currency) -> Option<Icon>;

    fn class_slots(&self) -> usize;
    /// Node id in the slot, or a negative number when empty.
    fn class_unlock(&self, slot: usize) -> i32;
    /// Put `node` in a slot, or empty the slot with `None`.
    fn set_class_unlock(&mut self, slot: usize, node: Option<usize>);

    /// Background sheet texture drawn under the tree, such as logosegs or logos.
    fn background_texture(&self) -> Option<egui::TextureHandle> {
        None
    }

    /// Cells of the background sheet, indexed by BackgroundImage::img.
    fn background_cells(&self) -> Vec<Option<BackgroundCell>> {
        Vec::new()
    }

    /// Placed background images in draw order.
    fn background_images(&self) -> Vec<BackgroundImage> {
        Vec::new()
    }

    /// Non-fatal problem worth showing above the canvas.
    fn warning(&self) -> Option<String> {
        None
    }

    /// Recompute the stats that follow from the tree. A no-op for games that do not derive stats from it.
    fn recalc(&mut self);
}
