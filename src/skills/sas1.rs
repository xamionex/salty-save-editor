//! Salt and Sanctuary skill tree behind the shared tree interface.
use super::{
    BackgroundCell, BackgroundImage, Currency, NodeGeom, NodeText, Terms, TreeBackend, TreeStatus,
};
use crate::atlas::ItemAtlas;
use crate::items::Icon;
use crate::sas1_ui::Sas1State;
use eframe::egui::{self, Rect, Vec2, pos2};
use sas_parser::sas1::{Item, SaveData, effective_max_level};

const BLACK_PEARL: &str = "black_pearl";
const GRAY_PEARL: &str = "gray_pearl";
/// Loot category of materials such as pearls.
const CATEGORY_MATERIAL: i32 = 7;

pub struct Sas1Tree<'a> {
    pub save: &'a mut SaveData,
    pub state: &'a mut Sas1State,
    pub atlas: Option<&'a ItemAtlas>,
}

fn pearl_name(currency: Currency) -> &'static str {
    match currency {
        Currency::Black => BLACK_PEARL,
        Currency::Gray => GRAY_PEARL,
    }
}

/// Where a node's icon sits in interface.xnb: 16 tiles per row, starting below the first 1024 pixels.
fn skill_uv(img: i32, size: Vec2) -> Rect {
    let img = img.max(0) as u32 + 1;
    let x = (img % 16) * 128;
    let y = (img / 16) * 128 + 1024;
    Rect::from_min_max(
        pos2(x as f32 / size.x, y as f32 / size.y),
        pos2((x + 128) as f32 / size.x, (y + 128) as f32 / size.y),
    )
}

impl Sas1Tree<'_> {
    fn title_of(&self, id: usize) -> Option<String> {
        let node = self.state.skilltree.as_ref()?.nodes.get(id)?;
        Some(
            node.titles
                .first()
                .filter(|title| !title.is_empty())
                .cloned()
                .unwrap_or_else(|| node.name.clone()),
        )
    }
}

impl TreeBackend for Sas1Tree<'_> {
    fn status(&self) -> TreeStatus {
        if self.state.skilltree.is_none() {
            return TreeStatus::Missing {
                message: "Load the game folder to view the skill tree.".into(),
                error: None,
            };
        }
        if self.state.interface_texture.is_none() {
            return TreeStatus::Missing {
                message: "Loading interface texture...".into(),
                error: None,
            };
        }
        TreeStatus::Ready
    }

    fn texture(&self) -> Option<egui::TextureHandle> {
        self.state.interface_texture.clone()
    }

    fn nodes(&self) -> Vec<NodeGeom> {
        let (Some(tree), Some(texture)) = (
            self.state.skilltree.as_ref(),
            self.state.interface_texture.as_ref(),
        ) else {
            return Vec::new();
        };
        let size = texture.size_vec2();
        tree.nodes
            .iter()
            .filter(|node| node.img >= 0 && node.id < 500)
            .map(|node| NodeGeom {
                id: node.id,
                x: node.loc_x,
                y: node.loc_y,
                parents: node.parents,
                max_unlock: effective_max_level(node, &self.state.skilltree_ext),
                cost: node.cost,
                uv: skill_uv(node.img, size),
            })
            .collect()
    }

    fn describe(&self, id: usize) -> Option<NodeText> {
        let node = self.state.skilltree.as_ref()?.nodes.get(id)?;
        Some(NodeText {
            title: self.title_of(id)?,
            description: node.descriptions.first().cloned().unwrap_or_default(),
            type_line: node.type_name().to_string(),
            value: node.value.to_string(),
        })
    }

    fn parent_titles(&self, id: usize) -> Vec<String> {
        let Some(node) = self
            .state
            .skilltree
            .as_ref()
            .and_then(|tree| tree.nodes.get(id))
        else {
            return Vec::new();
        };
        node.parents
            .iter()
            .filter(|&&parent| parent >= 0)
            .filter_map(|&parent| self.title_of(parent as usize))
            .collect()
    }

    fn terms(&self) -> Terms {
        Terms {
            black: "Black Pearls",
            gray: "Gray Pearls",
            plural: "pearls",
        }
    }

    fn level(&self, id: usize) -> i32 {
        self.save.stats.tree_unlocks.get(id).copied().unwrap_or(0)
    }

    fn set_level(&mut self, id: usize, level: i32) {
        if let Some(entry) = self.save.stats.tree_unlocks.get_mut(id) {
            *entry = level;
        }
    }

    fn point_budget(&self) -> Option<i32> {
        // Nodes cost pearls here, not level points.
        None
    }

    fn count(&self, currency: Currency) -> i32 {
        let name = pearl_name(currency);
        self.save
            .inventory
            .iter()
            .flatten()
            .filter(|item| item.name == name)
            .map(|item| item.count)
            .sum()
    }

    fn adjust(&mut self, currency: Currency, delta: i32) {
        let name = pearl_name(currency);
        if delta < 0 {
            let mut remaining = -delta;
            for slot in self.save.inventory.iter_mut() {
                let Some(item) = slot.as_mut() else {
                    continue;
                };
                if item.name != name {
                    continue;
                }
                let take = item.count.min(remaining);
                item.count -= take;
                remaining -= take;
                if item.count <= 0 {
                    *slot = None;
                }
                if remaining <= 0 {
                    break;
                }
            }
            return;
        }
        if delta == 0 {
            return;
        }
        for slot in self.save.inventory.iter_mut() {
            if let Some(item) = slot.as_mut() {
                if item.name == name {
                    item.count += delta;
                    return;
                }
            }
        }
        if let Some(slot) = self.save.inventory.iter_mut().find(|slot| slot.is_none()) {
            *slot = Some(Item {
                name: name.to_string(),
                durability: 0.0,
                count: delta,
                category: CATEGORY_MATERIAL,
                upgrade: 0,
                elemental: 0,
                sanctuary_consumable_creed: 0,
            });
        }
    }

    fn currency_icon(&self, currency: Currency) -> Option<Icon> {
        let atlas = self.atlas?;
        let catalog = self.state.loot.as_ref()?;
        let (category, position) = *self.state.loot_names.get(pearl_name(currency))?;
        let def = catalog.categories.get(category)?.items.get(position)?;
        let uv = atlas.uv(def.img)?;
        Some(Icon {
            texture: egui::load::SizedTexture::from_handle(&atlas.texture),
            uv,
        })
    }

    fn class_slots(&self) -> usize {
        self.save.stats.class_unlocks.len().min(2)
    }

    fn class_unlock(&self, slot: usize) -> i32 {
        self.save
            .stats
            .class_unlocks
            .get(slot)
            .copied()
            .unwrap_or(-1)
    }

    fn set_class_unlock(&mut self, slot: usize, node: Option<usize>) {
        let Some(entry) = self.save.stats.class_unlocks.get_mut(slot) else {
            return;
        };
        *entry = node.map(|id| id as i32).unwrap_or(-1);
        // The stats tab keeps a chosen starting class that may no longer match.
        self.state.selected_starting_class = None;
    }

    fn background_texture(&self) -> Option<egui::TextureHandle> {
        self.state.logosegs_texture.clone()
    }

    fn background_cells(&self) -> Vec<Option<BackgroundCell>> {
        self.state
            .sheets
            .as_ref()
            .and_then(|catalog| catalog.get("logosegs"))
            .map(|sheet| {
                sheet
                    .cells
                    .iter()
                    .map(|cell| {
                        cell.as_ref().map(|cell| BackgroundCell {
                            x: cell.x,
                            y: cell.y,
                            width: cell.width,
                            height: cell.height,
                            origin_x: cell.origin_x,
                            origin_y: cell.origin_y,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn background_images(&self) -> Vec<BackgroundImage> {
        self.state
            .skilltree
            .as_ref()
            .map(|tree| {
                tree.imgs
                    .iter()
                    .map(|image| BackgroundImage {
                        img: image.img,
                        x: image.loc_x,
                        y: image.loc_y,
                        rotation: image.rotation,
                        scale_x: image.scale_x,
                        scale_y: image.scale_y,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn warning(&self) -> Option<String> {
        let tree = self.state.skilltree.as_ref()?;
        if tree.nodes.len() > 500 {
            return Some(format!(
                "This skill tree has {} nodes, but the save format only stores 500 unlock slots.",
                tree.nodes.len()
            ));
        }
        self.state.skilltree_ext_error.clone()
    }

    fn recalc(&mut self) {}
}
