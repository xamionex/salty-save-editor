//! Salt and Sacrifice portraits, drawn like the game's load screen (PlayerSave.Draw).

mod assets;
mod cloth;
mod draw;
mod gear;
mod math;
mod physics;
mod pose;
mod raster;
mod rope;
mod sim;
#[cfg(test)]
mod tests;

use super::{Portrait, PortraitFrame};
use crate::catalog::{load_loot_catalog, load_monster_catalog};
use crate::looks::sas2::player_char_def_candidates;
use crate::player_preview::PlayerPreview;
use assets::Assets;
use draw::{Character, Outfit, Scene};
use pose::{Clock, UPDATE_SECONDS, skeleton};
use raster::Canvas;
use sas_parser::SaveData;
use sas_parser::char_def::{Animation, CharDef};
use sas_parser::loot_catalog::LootCatalog;
use std::path::Path;

/// Idle loops run before capturing, so cloth and ropes have settled.
const WARMUP_LOOPS: usize = 5;

/// Renderer for one game folder. It holds no UI state, so it can run on a worker thread.
pub struct Sas2Portraits {
    assets: Assets,
    hero: CharDef,
    loot: LootCatalog,
}

impl Sas2Portraits {
    pub fn load(game_path: &Path) -> Result<Self, String> {
        let monsters = load_monster_catalog(game_path).ok();
        let candidates = player_char_def_candidates(monsters.as_ref());
        let PlayerPreview {
            game_path: folder,
            flag_defs,
            master,
            char_def,
            ..
        } = PlayerPreview::load(game_path, &candidates)?;
        Ok(Self {
            assets: Assets::new(folder, master, flag_defs),
            hero: char_def,
            loot: load_loot_catalog(game_path)?,
        })
    }

    pub fn render(&mut self, save: &SaveData) -> Result<Portrait, String> {
        let outfit = self.outfit(save)?;
        let name = if outfit.gear.heavy_idle {
            "hidle"
        } else {
            "idle"
        };
        let animation = self
            .hero
            .animations
            .iter()
            .find(|a| a.name == name && !a.key_frames.is_empty())
            .ok_or_else(|| format!("The player has no {name} animation"))?;
        let frames = self.record(&outfit, animation)?;
        Ok(Portrait::from_canvas_frames(frames))
    }

    fn outfit(&mut self, save: &SaveData) -> Result<Outfit, String> {
        let assets = &self.assets;
        let gear = gear::select_gear(save, &self.loot, &|n| assets.has_texture(n))?;
        let body = self
            .assets
            .sheet(&gear.body)
            .ok_or_else(|| format!("Missing body texture {}", gear.body))?;
        let clothes = std::array::from_fn(|slot| {
            let name = gear.clothes[slot].as_deref()?;
            self.assets.sheet(name)
        });
        let weapon = gear.weapon.as_deref().and_then(|n| self.assets.sheet(n));
        Ok(Outfit {
            gear,
            body,
            clothes,
            weapon,
        })
    }

    /// Run the idle loop like the game does and keep a frame for every pose step of the last loop.
    fn record(&self, outfit: &Outfit, animation: &Animation) -> Result<Vec<PortraitFrame>, String> {
        let loop_updates: i32 = animation
            .key_frames
            .iter()
            .map(|k| k.duration.max(1) * 2)
            .sum();
        let loop_updates = loop_updates as usize;
        let mut character = Character::new();
        let mut clock = Clock::default();
        let mut frames: Vec<PortraitFrame> = Vec::new();
        let mut shown = None;
        for update in 0..loop_updates * (WARMUP_LOOPS + 1) {
            character.update_physics();
            clock.advance(animation);
            let step = (clock.key, clock.blend(animation).to_bits());
            let recording = update >= loop_updates * WARMUP_LOOPS;
            let new_step = recording && shown != Some(step);
            let mut canvas = if new_step {
                Canvas::blank()
            } else {
                Canvas::discard()
            };
            self.draw(outfit, animation, &clock, &mut character, &mut canvas)?;
            if new_step {
                shown = Some(step);
                frames.push(PortraitFrame {
                    image: canvas.into_image(),
                    seconds: UPDATE_SECONDS,
                });
            } else if let Some(frame) = frames.last_mut() {
                frame.seconds += UPDATE_SECONDS;
            }
        }
        Ok(frames)
    }

    fn draw(
        &self,
        outfit: &Outfit,
        animation: &Animation,
        clock: &Clock,
        character: &mut Character,
        canvas: &mut Canvas,
    ) -> Result<(), String> {
        let frame = |key: usize| {
            let index = usize::try_from(animation.key_frames[key].frame_ref).ok();
            index
                .and_then(|i| self.hero.frames.get(i))
                .ok_or("The idle animation points at a missing frame")
        };
        let current = frame(clock.key)?;
        let next = if animation.key_frames[clock.key].lerp {
            frame((clock.key + 1) % animation.key_frames.len())?
        } else {
            current
        };
        let t = clock.blend(animation);
        let poses = skeleton(current, next, t, &outfit.body, &self.assets.flags);
        let scene = Scene {
            outfit,
            flags: &self.assets.flags,
            frame: current,
            poses: &poses,
        };
        character.draw(&scene, canvas);
        Ok(())
    }
}
