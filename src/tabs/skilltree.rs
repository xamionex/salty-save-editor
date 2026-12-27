//! Skill tree tab shared by every game.
//! All game specific data access goes through `TreeBackend`, so this file owns the canvas, selection, quick binds and sidebar for both games.
use crate::config::SaveEditorConfig;
use crate::skills::{BackgroundCell, BackgroundImage, Currency, NodeGeom, TreeBackend, TreeStatus};
use crate::tabs::multisel::GridSel;
use eframe::egui;
use egui::epaint::{Mesh, Vertex};
use egui::{Rect, Stroke, Ui, Vec2, pos2};
use std::collections::{HashMap, HashSet, VecDeque};

/// Everything the skill tree tab remembers between frames.
pub struct TreeUi {
    pub zoom: f32,
    pub scroll: Vec2,
    /// False until the view has been centered on the tree once.
    pub centered: bool,
    pub prev_canvas_rect: Option<Rect>,
    pub grid_sel: GridSel<usize>,
    pub selected: Option<usize>,
    /// Multi-selected nodes. A plain click also puts the clicked node here.
    pub selected_many: HashSet<usize>,
}

impl Default for TreeUi {
    fn default() -> Self {
        Self {
            zoom: 0.5,
            scroll: Vec2::ZERO,
            centered: false,
            prev_canvas_rect: None,
            grid_sel: GridSel::default(),
            selected: None,
            selected_many: HashSet::new(),
        }
    }
}

impl TreeUi {
    /// Forget selections and the view, which belong to a save that is no longer loaded.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

fn background_cell_uv(cell: &BackgroundCell, size: Vec2) -> Option<Rect> {
    if cell.width <= 0 || cell.height <= 0 || size.x <= 0.0 || size.y <= 0.0 {
        return None;
    }
    let x0 = cell.x.max(0) as f32;
    let y0 = cell.y.max(0) as f32;
    let x1 = (cell.x + cell.width).min(size.x as i32) as f32;
    let y1 = (cell.y + cell.height).min(size.y as i32) as f32;
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    Some(Rect::from_min_max(
        pos2(x0 / size.x, y0 / size.y),
        pos2(x1 / size.x, y1 / size.y),
    ))
}

fn background_local_corners(cell: &BackgroundCell, image: &BackgroundImage) -> [(f32, f32); 4] {
    let origin_x = (cell.origin_x - cell.x as f32) * image.scale_x;
    let origin_y = (cell.origin_y - cell.y as f32) * image.scale_y;
    let width = cell.width as f32 * image.scale_x;
    let height = cell.height as f32 * image.scale_y;
    [
        (-origin_x, -origin_y),
        (width - origin_x, -origin_y),
        (width - origin_x, height - origin_y),
        (-origin_x, height - origin_y),
    ]
}

fn draw_background_image(
    painter: &egui::Painter,
    texture: &egui::TextureHandle,
    anchor: egui::Pos2,
    cell: &BackgroundCell,
    image: &BackgroundImage,
    uv: Rect,
    zoom: f32,
) {
    let local = background_local_corners(cell, image);
    let (sin, cos) = image.rotation.sin_cos();
    let corners = local.map(|(x, y)| {
        let x = x * zoom;
        let y = y * zoom;
        pos2(
            anchor.x + x * cos - y * sin,
            anchor.y + x * sin + y * cos,
        )
    });
    let uvs = [
        pos2(uv.min.x, uv.min.y),
        pos2(uv.max.x, uv.min.y),
        pos2(uv.max.x, uv.max.y),
        pos2(uv.min.x, uv.max.y),
    ];
    let tint = egui::Color32::from_rgba_unmultiplied(255, 255, 255, 90);
    let mut mesh = Mesh::with_texture(texture.id());
    for (pos, uv) in corners.iter().zip(uvs) {
        mesh.vertices.push(Vertex {
            pos: *pos,
            uv,
            color: tint,
        });
    }
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    painter.add(egui::Shape::mesh(mesh));
}

/// What the tab asks its caller to do after a frame.
#[derive(Default)]
pub struct TreeOutcome {
    /// The tree changed in a way that should refresh the derived stats the next time they are shown.
    pub stats_dirty: bool,
    /// Seconds to wait before saving the config, when a setting or the panel width changed.
    pub config_delay: Option<f32>,
}

/// Skill-tree range: the shortest chain of required skills from `a` to `b`, following parent/child links in both directions (BFS on the undirected graph).
/// `parents` is an owned copy of the node graph (id -> parents), so the resolver does not borrow the catalog. Falls back to an empty selection if no path exists.
fn skill_path(parents: &[(usize, [i32; 2])], a: usize, b: usize) -> Vec<usize> {
    if a == b {
        return vec![a];
    }
    // Undirected adjacency from the parent links (a path may go up or down).
    let mut adj: HashMap<usize, Vec<usize>> = HashMap::new();
    for (id, ps) in parents {
        for &p in ps {
            if p >= 0 {
                adj.entry(*id).or_default().push(p as usize);
                adj.entry(p as usize).or_default().push(*id);
            }
        }
    }
    // BFS from a to b, tracking predecessors.
    let mut prev: HashMap<usize, usize> = HashMap::new();
    let mut visited: HashSet<usize> = HashSet::new();
    let mut queue: VecDeque<usize> = VecDeque::new();
    visited.insert(a);
    queue.push_back(a);
    while let Some(cur) = queue.pop_front() {
        if cur == b {
            break;
        }
        if let Some(neighbors) = adj.get(&cur) {
            for &n in neighbors {
                if visited.insert(n) {
                    prev.insert(n, cur);
                    queue.push_back(n);
                }
            }
        }
    }
    if !visited.contains(&b) {
        return Vec::new();
    }
    // Reconstruct b -> ... -> a, then reverse.
    let mut path = vec![b];
    let mut cur = b;
    while cur != a {
        match prev.get(&cur) {
            Some(&p) => {
                path.push(p);
                cur = p;
            }
            None => break,
        }
    }
    path.reverse();
    path
}

/// Sum of (node cost * unlock level) across the entire tree.
/// Used to check whether the player has spent more points than their level allows.
pub fn total_spent(backend: &dyn TreeBackend, nodes: &[NodeGeom]) -> i32 {
    nodes
        .iter()
        .map(|node| node.cost * backend.level(node.id))
        .sum()
}

/// Draw the skill tree tab for whichever game `backend` belongs to.
pub fn show(
    ui: &mut Ui,
    state: &mut TreeUi,
    config: &mut SaveEditorConfig,
    backend: &mut dyn TreeBackend,
) -> TreeOutcome {
    let mut outcome = TreeOutcome::default();

    // Need both catalog and texture to render the tree
    if let TreeStatus::Missing { message, error } = backend.status() {
        ui.label(message);
        if let Some(err) = error {
            ui.colored_label(egui::Color32::RED, format!("Error: {}", err));
        }
        return outcome;
    }
    let Some(texture) = backend.texture() else {
        return outcome;
    };
    let nodes = backend.nodes();
    let node_by_id: HashMap<usize, NodeGeom> =
        nodes.iter().copied().map(|node| (node.id, node)).collect();
    let terms = backend.terms();

    if let Some(warning) = backend.warning() {
        ui.colored_label(egui::Color32::YELLOW, warning);
    }

    // Controls
    ui.horizontal(|ui| {
        ui.label("Zoom:");
        ui.add(egui::Slider::new(&mut state.zoom, 0.05..=4.0).logarithmic(true));
        if ui.button("Reset View").clicked() {
            state.zoom = 0.5;
            state.centered = false; // will re-center next frame
        }
        crate::tabs::multisel::mouse_help_button(
            ui,
            &["Skill tree:\n\
                     \u{2022} Shift + Right click: Quick +1\n\
                     \u{2022} Right click: Quick -1\n\
                     \u{2022} Middle click: Toggle Max"],
        );
    });

    ui.horizontal(|ui| {
        if ui
            .checkbox(
                &mut config.sync_black_starstones,
                format!("Sync {}", terms.black),
            )
            .changed()
        {
            outcome.config_delay = Some(0.1);
        }
        if ui
            .checkbox(
                &mut config.add_gray_starstones,
                format!("Add {} on upgrade", terms.gray),
            )
            .changed()
        {
            outcome.config_delay = Some(0.1);
        }
        if ui
            .checkbox(
                &mut config.remove_gray_starstones,
                format!("Remove {} on downgrade", terms.gray),
            )
            .changed()
        {
            outcome.config_delay = Some(0.1);
        }
    });

    let black_count = backend.count(Currency::Black);
    let spent = total_spent(&*backend, &nodes);
    let budget = backend.point_budget();

    ui.horizontal(|ui| {
        if let Some(budget) = budget {
            let color = if spent > budget {
                egui::Color32::RED
            } else {
                egui::Color32::GREEN
            };
            ui.checkbox(&mut config.account_for_level, "Account for level");
            ui.checkbox(
                &mut config.account_for_starstones,
                format!("Account for {}", terms.plural),
            );
            ui.label(
                egui::RichText::new(format!("Points Spent: {} / {}", spent, budget)).color(color),
            );
        } else {
            ui.checkbox(
                &mut config.account_for_starstones,
                format!("Account for {}", terms.plural),
            );
            ui.label(format!("Unlocked node cost: {} {}", spent, terms.plural));
        }

        // Show small currency icons with counts
        let icon_size = config.style.items.single_picture_size() * 0.5;
        for (currency, label, name) in [
            (Currency::Black, "Black", terms.black),
            (Currency::Gray, "Gray", terms.gray),
        ] {
            let count = backend.count(currency);
            ui.separator();
            if let Some(icon) = backend.currency_icon(currency) {
                ui.add(
                    egui::Image::from_texture(icon.texture)
                        .uv(icon.uv)
                        .fit_to_exact_size(egui::vec2(icon_size, icon_size)),
                )
                .on_hover_text(label);
                ui.label(egui::RichText::new(count.to_string()).strong());
            } else {
                ui.label(format!("{}: {}", name, count));
            }
        }
    });

    ui.separator();

    let full_width = ui.available_width();
    let min_size = 250.0;
    let panel_width = if config.skilltree_panel_width > 0.0 {
        config.skilltree_panel_width.max(min_size)
    } else {
        full_width * 0.5
    };

    // Side panel (node details / class unlocks)
    let right_panel = egui::Panel::right("skilltree_details")
        .frame(egui::Frame::side_top_panel(&ui.style()).inner_margin(egui::Margin::same(2)))
        .resizable(true)
        .default_size(panel_width)
        .min_size(min_size)
        .max_size(full_width * 0.8)
        .size_range(min_size..=full_width * 0.8)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());

            // Multi-selection: edit the unlock level of every selected node.
            let multi: Vec<usize> = state.selected_many.iter().copied().collect();
            if multi.len() > 1 {
                ui.heading("Edit Selected Nodes");
                ui.label(format!("{} nodes selected", multi.len()));
                ui.add_space(4.0);

                let mut val = backend.level(multi[0]);
                let mut changed = false;
                ui.horizontal(|ui| {
                    ui.label("Unlock level:");
                    changed = ui
                        .add(
                            egui::DragValue::new(&mut val)
                                .range(0..=i32::MAX)
                                .speed(0.01),
                        )
                        .changed();
                });
                if changed {
                    for &id in &multi {
                        // Clamp per-node to its max unlock.
                        let max = node_by_id.get(&id).map(|n| n.max_unlock).unwrap_or(0);
                        backend.set_level(id, val.clamp(0, max));
                    }
                    backend.recalc();
                }
                ui.add_space(4.0);
                if ui
                    .button("Clear selection")
                    .on_hover_text("Deselect all nodes")
                    .clicked()
                {
                    state.selected_many.clear();
                    state.selected = None;
                }
                ui.separator();
            }

            // Hide the single-node details while a multi-selection is active so it doesn't give the false impression that edits apply to one node.
            if multi.len() <= 1 {
                if let Some(id) = state.selected {
                    if let (Some(node), Some(text)) = (node_by_id.get(&id), backend.describe(id)) {
                        ui.heading(&text.title);
                        ui.add_space(4.0);
                        ui.label(&text.description);
                        ui.separator();

                        ui.label(format!("Type: {}", text.type_line));
                        ui.label(format!("Value: {}", text.value));
                        ui.label(format!("Cost ({}): {}", terms.plural, node.cost));

                        let mut val = backend.level(node.id);
                        ui.horizontal(|ui| {
                            ui.label("Unlock level:");
                            if ui
                                .add(
                                    egui::DragValue::new(&mut val)
                                        .range(0..=node.max_unlock)
                                        .speed(0.01),
                                )
                                .changed()
                            {
                                backend.set_level(node.id, val);
                                backend.recalc();
                            }
                        });

                        ui.add_space(8.0);
                        ui.label("Parents:");
                        for title in backend.parent_titles(node.id) {
                            ui.label(format!("- {}", title));
                        }

                        ui.add_space(8.0);
                        for slot in 0..backend.class_slots() {
                            ui.horizontal(|ui| {
                                if ui
                                    .button(format!("Set as Class Unlock {}", slot + 1))
                                    .clicked()
                                {
                                    backend.set_class_unlock(slot, Some(node.id));
                                }
                            });
                        }

                        ui.add_space(8.0);
                        if ui.button("Close Details").clicked() {
                            state.selected = None;
                        }
                    }
                } else {
                    ui.vertical(|ui| {
                        ui.add_space(20.0);
                        ui.label(egui::RichText::new("Select a node to edit").weak());
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new("Class Unlocks (always active)").strong());

                        for slot in 0..backend.class_slots() {
                            let class_id = backend.class_unlock(slot);
                            let name = usize::try_from(class_id)
                                .ok()
                                .and_then(|id| backend.describe(id))
                                .map(|text| text.title)
                                .unwrap_or_else(|| "None".to_string());
                            ui.horizontal(|ui| {
                                ui.label(format!("Slot {}: {}", slot, name));
                                if ui.button("Clear").clicked() {
                                    backend.set_class_unlock(slot, None);
                                }
                            });
                        }
                    });
                }
            }
        });

    let actual_width = right_panel.response.rect.width();
    if (actual_width - config.skilltree_panel_width).abs() > 0.1 {
        config.skilltree_panel_width = actual_width;
        outcome.config_delay = Some(0.5);
    }

    egui::CentralPanel::default()
        .frame(egui::Frame::central_panel(&ui.style()).inner_margin(egui::Margin::same(2)))
        .show(ui, |ui| {
            let canvas_rect = ui.available_rect_before_wrap();

            // Selection gesture state (click / ctrl+click / shift+click / shift+drag box).
            let mut gsel = std::mem::take(&mut state.grid_sel);
            gsel.begin(ui);
            // Full display order of the nodes for shift+click ranges.
            gsel.display_order.clear();
            for node in &nodes {
                gsel.display_order.push(node.id);
            }
            // Shift+click on a tree follows the skill paths between the anchor and the target node (via parent links), instead of a linear shelf range.
            let parents_owned: Vec<(usize, [i32; 2])> =
                nodes.iter().map(|n| (n.id, n.parents)).collect();
            gsel.range_fn = Some(Box::new(move |anchor: &usize, target: &usize| {
                skill_path(&parents_owned, *anchor, *target)
            }));

            if state.centered {
                if let Some(prev_rect) = state.prev_canvas_rect {
                    if prev_rect != canvas_rect {
                        let old_center = prev_rect.center();
                        let new_center = canvas_rect.center();
                        let delta_screen = new_center - old_center;
                        let delta_world = delta_screen / state.zoom;
                        state.scroll -= delta_world;
                    }
                }
            }
            state.prev_canvas_rect = Some(canvas_rect);

            let (response, painter) =
                ui.allocate_painter(canvas_rect.size(), egui::Sense::click_and_drag());

            // Auto-center on first render by computing the bounding box of all nodes
            if !state.centered {
                let mut min_x = f32::MAX;
                let mut max_x = f32::MIN;
                let mut min_y = f32::MAX;
                let mut max_y = f32::MIN;
                for node in &nodes {
                    min_x = min_x.min(node.x);
                    max_x = max_x.max(node.x);
                    min_y = min_y.min(node.y);
                    max_y = max_y.max(node.y);
                }
                let world_center = egui::vec2((min_x + max_x) / 2.0, (min_y + max_y) / 2.0);
                let canvas_center = canvas_rect.center();
                // Rearranged from: screen = (world - scroll) * zoom + canvas.min
                state.scroll = world_center - (canvas_center - canvas_rect.min) / state.zoom;
                state.centered = true;
            }

            // Panning (disabled while drawing a selection box)
            if response.dragged() && !gsel.box_active {
                state.scroll -= response.drag_delta() / state.zoom;
            }

            // Zoom around the mouse cursor
            if response.hovered() {
                let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                if scroll != 0.0 {
                    let old_zoom = state.zoom;
                    state.zoom = (state.zoom * (1.0 + scroll * 0.001)).clamp(0.05, 4.0);
                    let mouse = response.hover_pos().unwrap_or(canvas_rect.center());
                    let world_before = (mouse - canvas_rect.min) / old_zoom + state.scroll;
                    let world_after = (mouse - canvas_rect.min) / state.zoom + state.scroll;
                    state.scroll += world_before - world_after;
                }
            }

            let zoom = state.zoom;
            let scroll = state.scroll;
            let to_screen = |x: f32, y: f32| {
                pos2(
                    canvas_rect.min.x + (x - scroll.x) * zoom,
                    canvas_rect.min.y + (y - scroll.y) * zoom,
                )
            };

            // Which nodes are class unlocks, read once so every node uses the same answer.
            let class_unlocks: Vec<i32> = (0..backend.class_slots())
                .map(|slot| backend.class_unlock(slot))
                .collect();
            let levels: HashMap<usize, i32> = nodes
                .iter()
                .map(|node| (node.id, backend.level(node.id)))
                .collect();
            let level_of = |id: usize| levels.get(&id).copied().unwrap_or(0);

            // Background image layers render under the node graph.
            if let Some(background_texture) = backend.background_texture() {
                let images = backend.background_images();
                if !images.is_empty() {
                    let cells = backend.background_cells();
                    let texture_size = background_texture.size_vec2();
                    for image in &images {
                        let Ok(cell_index) = usize::try_from(image.img) else {
                            continue;
                        };
                        let Some(Some(cell)) = cells.get(cell_index) else {
                            continue;
                        };
                        let Some(uv) = background_cell_uv(cell, texture_size) else {
                            continue;
                        };
                        let anchor = to_screen(image.x, image.y);
                        draw_background_image(
                            &painter,
                            &background_texture,
                            anchor,
                            cell,
                            image,
                            uv,
                            zoom,
                        );
                    }
                }
            }

            let link_width = (2.0 * zoom).max(1.0);
            let link_trim = 66.0 * zoom;
            // Connection lines
            for node in &nodes {
                let start = to_screen(node.x, node.y);
                for &parent_id in &node.parents {
                    if parent_id < 0 {
                        continue;
                    }
                    if let Some(parent) = node_by_id.get(&(parent_id as usize)) {
                        let end = to_screen(parent.x, parent.y);

                        let node_unlocked =
                            level_of(node.id) > 0 || class_unlocks.contains(&(node.id as i32));
                        let parent_unlocked =
                            level_of(parent_id as usize) > 0 || class_unlocks.contains(&parent_id);

                        let line_color = if node_unlocked && parent_unlocked {
                            egui::Color32::from_rgb(255, 215, 0) // both unlocked, gold
                        } else if node_unlocked || parent_unlocked {
                            egui::Color32::from_rgb(100, 100, 200) // one side, blue-ish
                        } else {
                            egui::Color32::from_gray(80) // neither, dark gray
                        };

                        let direction = end - start;
                        let distance = direction.length();
                        if distance <= link_trim * 2.0 {
                            painter.line_segment([start, end], (link_width, line_color));
                        } else {
                            let unit = direction / distance;
                            painter.line_segment(
                                [start + unit * link_trim, end - unit * link_trim],
                                (link_width, line_color),
                            );
                        }
                    }
                }
            }

            let level_limit = budget;

            // Nodes
            for node in &nodes {
                let screen_pos = to_screen(node.x, node.y);

                // Resalinated icon style: 128 px cells drawn at the tree zoom.
                let icon_display_size = 128.0 * zoom;

                let rect = Rect::from_center_size(
                    screen_pos,
                    egui::vec2(icon_display_size, icon_display_size),
                );

                // Skip nodes that are completely off-screen
                if !canvas_rect.intersects(rect) {
                    continue;
                }

                let is_selected = state.selected == Some(node.id);
                let is_multi_sel =
                    state.selected_many.contains(&node.id) || gsel.is_box_hit(&node.id);
                let is_class_unlock = class_unlocks.contains(&(node.id as i32));
                let current_level = level_of(node.id);
                let max_level = node.max_unlock;
                let is_max_level = current_level >= max_level;

                let tint = if is_selected || is_multi_sel {
                    egui::Color32::CYAN
                } else if is_class_unlock {
                    egui::Color32::from_rgb(255, 200, 50)
                } else if is_max_level {
                    egui::Color32::YELLOW
                } else if current_level > 0 {
                    egui::Color32::WHITE
                } else {
                    egui::Color32::DARK_GRAY
                };

                // Class unlock nodes get decorative markers (line, X, asterisk)
                if is_class_unlock {
                    let w = 2.0_f32;
                    painter.circle_stroke(rect.center(), icon_display_size, Stroke::new(w, tint));

                    let c = rect.center();
                    let r = icon_display_size * std::f32::consts::FRAC_1_SQRT_2;

                    let tl = pos2(c.x - r, c.y - r);
                    let br = pos2(c.x + r, c.y + r);
                    let tr = pos2(c.x + r, c.y - r);
                    let bl = pos2(c.x - r, c.y + r);

                    let horizontal = [
                        pos2(c.x - icon_display_size, c.y),
                        pos2(c.x + icon_display_size, c.y),
                    ];
                    let slot_of =
                        |slot: usize| class_unlocks.get(slot).copied() == Some(node.id as i32);
                    if slot_of(0) {
                        // Horizontal line for the first class unlock
                        painter.line_segment(horizontal, Stroke::new(w, tint));
                    } else if slot_of(1) {
                        painter.line_segment([tr, bl], Stroke::new(w, tint));
                        painter.line_segment([tl, br], Stroke::new(w, tint));
                    } else if slot_of(2) {
                        painter.line_segment([tr, bl], Stroke::new(w, tint));
                        painter.line_segment([tl, br], Stroke::new(w, tint));
                        painter.line_segment(horizontal, Stroke::new(w, tint));
                    }
                }

                painter.image(texture.id(), rect, node.uv, tint);

                // Register the visible node for the selection box.
                gsel.cell(rect, node.id);

                // Interaction
                let node_response = ui.interact(rect, egui::Id::new(node.id), egui::Sense::click());
                let middle_click = node_response.middle_clicked();
                let shift_held = node_response.ctx.input(|i| i.modifiers.shift);

                let level_ok =
                    !config.account_for_level || level_limit.is_none_or(|limit| spent < limit);
                let starstone_ok = !config.account_for_starstones || black_count >= node.cost;

                // Quick binds apply to every selected node (or just this one when the multi-selection is empty).
                let mut targets: Vec<usize> = state.selected_many.iter().copied().collect();
                if targets.is_empty() {
                    targets.push(node.id);
                } else if !targets.contains(&node.id) {
                    targets.push(node.id);
                }

                // RMB: quick -1, or quick +1 when shift is held.
                if node_response.secondary_clicked() {
                    for &tid in &targets {
                        let Some(tnode) = node_by_id.get(&tid) else {
                            continue;
                        };
                        let tlevel = backend.level(tid);
                        let tmax = tnode.max_unlock;
                        if shift_held {
                            if tlevel < tmax && level_ok && starstone_ok {
                                backend.set_level(tid, tlevel + 1);
                                outcome.stats_dirty = true;

                                if config.sync_black_starstones {
                                    backend.adjust(Currency::Black, -tnode.cost);
                                }
                                if config.add_gray_starstones {
                                    backend.adjust(Currency::Gray, tnode.cost);
                                }
                            }
                        } else if tlevel > 0 {
                            backend.set_level(tid, tlevel - 1);
                            outcome.stats_dirty = true;

                            if config.sync_black_starstones {
                                backend.adjust(Currency::Black, tnode.cost);
                            }
                            if config.remove_gray_starstones {
                                backend.adjust(Currency::Gray, -tnode.cost);
                            }
                        }
                    }
                }
                // MMB: toggle between 0 and maximum affordable levels
                else if middle_click {
                    for &tid in &targets {
                        let Some(tnode) = node_by_id.get(&tid) else {
                            continue;
                        };
                        let tlevel = backend.level(tid);
                        if tlevel > 0 {
                            // Downgrade to 0: refund all spent stones
                            let total_cost = tlevel * tnode.cost;
                            if config.sync_black_starstones {
                                backend.adjust(Currency::Black, total_cost);
                            }
                            if config.remove_gray_starstones {
                                backend.adjust(Currency::Gray, -total_cost);
                            }
                            backend.set_level(tid, 0);
                            outcome.stats_dirty = true;
                        } else {
                            // Upgrade to as many levels as we can afford (level limit + black stones)
                            let max_by_level = match level_limit {
                                Some(limit) if config.account_for_level => (limit - spent).max(0),
                                _ => tnode.max_unlock,
                            };
                            let max_by_stones = if config.account_for_starstones && tnode.cost > 0 {
                                (black_count / tnode.cost).min(tnode.max_unlock)
                            } else {
                                tnode.max_unlock
                            };
                            let points_to_add =
                                tnode.max_unlock.min(max_by_level).min(max_by_stones);

                            if points_to_add > 0 {
                                let total_cost = points_to_add * tnode.cost;
                                backend.set_level(tid, points_to_add);
                                outcome.stats_dirty = true;

                                if config.sync_black_starstones {
                                    backend.adjust(Currency::Black, -total_cost);
                                }
                                if config.add_gray_starstones {
                                    backend.adjust(Currency::Gray, total_cost);
                                }
                            }
                        }
                    }
                }

                // Progress dots for multi-level nodes
                if max_level > 1 {
                    let max_allowed = icon_display_size;
                    let mut radius = (icon_display_size * 0.08).max(3.0);
                    let mut spacing = radius * 2.5;
                    let mut total_w = (max_level - 1) as f32 * spacing;

                    if total_w > max_allowed {
                        spacing = max_allowed / (max_level - 1) as f32;
                        radius = (spacing * 0.4).max(1.5);
                        total_w = (max_level - 1) as f32 * spacing;
                    }

                    let start_x = screen_pos.x - total_w / 2.0;
                    let dot_y = screen_pos.y + icon_display_size * 0.55;

                    for i in 0..max_level {
                        let center = pos2(start_x + i as f32 * spacing, dot_y);
                        let fill = if is_max_level || i < current_level {
                            tint
                        } else {
                            egui::Color32::DARK_GRAY
                        };
                        painter.circle_filled(center, radius, fill);
                        painter.circle_stroke(center, radius, (1.0, tint.gamma_multiply(0.6)));
                    }
                }
            }

            gsel.update_target();
            gsel.paint(ui);
            gsel.end(ui, &mut state.selected_many, &mut state.selected);
            state.grid_sel = gsel;
        });
    outcome
}

#[cfg(test)]
mod tests {
    use super::skill_path;

    // 0 -> 1 -> 2 in a row, 3 hanging off 0, and 4 on its own.
    fn graph() -> Vec<(usize, [i32; 2])> {
        vec![
            (0, [-1, -1]),
            (1, [0, -1]),
            (2, [1, -1]),
            (3, [0, -1]),
            (4, [-1, -1]),
        ]
    }

    #[test]
    fn range_follows_links_up_and_down() {
        assert_eq!(skill_path(&graph(), 0, 2), vec![0, 1, 2]);
        // From a leaf to its sibling branch goes through the shared parent.
        assert_eq!(skill_path(&graph(), 2, 3), vec![2, 1, 0, 3]);
        assert_eq!(skill_path(&graph(), 3, 3), vec![3]);
    }

    #[test]
    fn range_between_unconnected_nodes_is_empty() {
        assert!(skill_path(&graph(), 0, 4).is_empty());
    }
}
