use crate::app::SaveEditor;
use crate::artifact::{
    ARTIFACT_FIELDS, ArtifactBoostOverride, ArtifactMatch, CharmUnit, ResultGroupBy, ResultSortKey,
    SearchTierScope, artifact_main_field, artifact_rarity, artifact_seed, artifact_tier,
    charm_effective, charm_unit, charm_vanilla, compute_artifact_values, effective_range_union,
    find_matches, load_resalter_artifact_boosts, search_tier_range, seed_for_tier,
};
use eframe::egui;
use egui::Ui;
use sas_parser::{Item, SaveData, loot_names};
use std::collections::HashMap;

/// Talisman slots used by GetCharmVal: 7/8 = ring slots, 9 = amulet, 20 = dagger.
const CHARM_SLOTS: [i32; 4] = [7, 8, 9, 20];

/// Reroll the seed of an artifact within the tier range of the search scope.
fn reroll_seed(
    item: &mut sas_parser::Item,
    scope: SearchTierScope,
    current_tier: i32,
    min_tier: i32,
    max_tier: i32,
) {
    let (lo, hi) = search_tier_range(scope, current_tier, min_tier, max_tier);
    let first = lo * 2000 + 1;
    let last = hi * 2000 + 2000;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as i32)
        .unwrap_or(0);
    let new_seed = first + nanos.rem_euclid(last - first + 1);
    item.artifact_seed = new_seed;
    item.upgrade = new_seed;
}

/// The name of an artifact field, for table headers and error messages.
fn field_name(field: i32) -> String {
    ARTIFACT_FIELDS
        .iter()
        .find(|(id, _)| *id == field)
        .map(|(_, n)| n.to_string())
        .unwrap_or_else(|| format!("field {}", field))
}

/// Recompute both match lists from the current settings.
#[allow(clippy::too_many_arguments)]
fn recompute_matches(
    exact: &mut Vec<ArtifactMatch>,
    partial: &mut Vec<ArtifactMatch>,
    must: &HashMap<i32, f32>,
    can: &HashMap<i32, f32>,
    subtype: i32,
    scope: SearchTierScope,
    current_tier: i32,
    min_tier: i32,
    max_tier: i32,
    resalter: &HashMap<i32, ArtifactBoostOverride>,
) {
    let (lo, hi) = search_tier_range(scope, current_tier, min_tier, max_tier);
    let results = find_matches(subtype, lo, hi, must, can, resalter);
    *exact = results.exact;
    *partial = results.partial;
}

/// Owned snapshot of an artifact item for the list.
struct ArtifactEntry {
    inv_idx: usize,
    seed: i32,
    subtype: i32,
    name: String,
}

/// Header controls: seed filter, the tier drag (static tier), tier scope radios with always-visible min/max drags, then the selected artifact's seed drag and reroll button.
#[allow(clippy::too_many_arguments)]
fn artifact_header(
    ui: &mut Ui,
    match_search: &mut String,
    scope: &mut SearchTierScope,
    min_tier: &mut i32,
    max_tier: &mut i32,
    drag_sensitivity: f32,
    tier: i32,
    seed: i32,
    sel_idx: usize,
    save: &mut SaveData,
    search_changed: &mut bool,
) {
    // Search seed filter and tier scope.
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Search:").strong());
        let resp = ui.add(
            egui::TextEdit::singleline(match_search)
                .hint_text("seed filter")
                .desired_width(110.0),
        );
        if resp.changed() {
            *search_changed = true;
        }
        ui.separator();
        ui.label("Tiers:");
        let resp = ui.selectable_value(scope, SearchTierScope::StaticTier, "Static tier");
        if resp.changed() {
            *search_changed = true;
        }
        // The tier drag is the static tier: it edits the selected artifact and backs the "Static tier" scope.
        let mut tier_edit = tier;
        if ui
            .add(
                egui::DragValue::new(&mut tier_edit)
                    .speed(0.1)
                    .range(0..=100),
            )
            .changed()
            && let Some(item) = save.equipment.inventory_items.get_mut(sel_idx)
        {
            let new_seed = seed_for_tier(artifact_seed(item), tier_edit);
            item.artifact_seed = new_seed;
            item.upgrade = new_seed;
        }
        ui.separator();
        let resp = ui.selectable_value(scope, SearchTierScope::MinMax, "Min/Max");
        if resp.changed() {
            *search_changed = true;
        }
        // Min/max drags sit right next to the Min/Max scope.
        ui.label("Min:");
        let resp = ui.add(egui::DragValue::new(min_tier).speed(0.1).range(0..=40));
        if resp.changed() {
            *search_changed = true;
        }
        ui.label("Max:");
        let resp = ui.add(egui::DragValue::new(max_tier).speed(0.1).range(0..=40));
        if resp.changed() {
            *search_changed = true;
        }
        ui.separator();
        let resp = ui.selectable_value(scope, SearchTierScope::AllTiers, "All Tiers");
        if resp.changed() {
            *search_changed = true;
        }
    });

    // Selected artifact controls: seed drag and reroll.
    ui.horizontal(|ui| {
        ui.label("Seed:");
        let mut seed_edit = seed;
        if ui
            .add(
                egui::DragValue::new(&mut seed_edit)
                    .speed(drag_sensitivity)
                    .range(0..=i32::MAX),
            )
            .changed()
            && let Some(item) = save.equipment.inventory_items.get_mut(sel_idx)
        {
            item.artifact_seed = seed_edit;
            item.upgrade = seed_edit;
        }
        if ui
            .button("Reroll")
            .on_hover_text("Roll a new seed within the search tier range")
            .clicked()
            && let Some(item) = save.equipment.inventory_items.get_mut(sel_idx)
        {
            reroll_seed(item, *scope, tier, *min_tier, *max_tier);
        }
    });
}

/// The editor panel for one match kind: one row per artifact field with current value, desired input and per-row QoL buttons.
/// Possibility warnings and the min/max buttons use the achievable range across the search tier range, so min/max and all-tiers searches are not limited by the artifact's own tier.
/// The panel is capped at `max_height`.
#[allow(clippy::too_many_arguments)]
fn artifact_editor_panel(
    ui: &mut Ui,
    grid_id: &str,
    title: &str,
    desired_map: &mut HashMap<i32, f32>,
    drag_sensitivity: f32,
    subtype: i32,
    search_min_tier: i32,
    search_max_tier: i32,
    values: &[f32; 35],
    resalter_boosts: &HashMap<i32, ArtifactBoostOverride>,
    max_height: f32,
    search_changed: &mut bool,
) {
    let main_field = artifact_main_field(subtype);

    egui::Frame::group(ui.style())
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(title).strong());
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                if ui
                    .button("Reset desired to 0")
                    .on_hover_text("Clear all desired values")
                    .clicked()
                {
                    desired_map.clear();
                    *search_changed = true;
                }
                if ui
                    .button("Set desired to current")
                    .on_hover_text("Set desired to the current value of each possible boost")
                    .clicked()
                {
                    for (field_id, _) in ARTIFACT_FIELDS {
                        let v = values[*field_id as usize];
                        if v > 0.0
                            && effective_range_union(
                                subtype,
                                search_min_tier,
                                search_max_tier,
                                *field_id,
                                resalter_boosts.get(field_id),
                            )
                            .is_some()
                        {
                            desired_map.insert(*field_id, v);
                        }
                    }
                    *search_changed = true;
                }
                if ui
                    .button("Set desired to max")
                    .on_hover_text("Set desired to the max of each possible boost")
                    .clicked()
                {
                    for (field_id, _) in ARTIFACT_FIELDS {
                        let v = values[*field_id as usize];
                        if v > 0.0
                            && let Some((_, max)) = effective_range_union(
                                subtype,
                                search_min_tier,
                                search_max_tier,
                                *field_id,
                                resalter_boosts.get(field_id),
                            )
                        {
                            desired_map.insert(*field_id, max);
                        }
                    }
                    *search_changed = true;
                }
            });
            ui.separator();

            // Fields this subtype can never roll (across any tier, and not enabled by a Resalter override) are pruned: hidden from the grid and cleared from the desired map so they do not silently filter the search.
            let mut pruned: Vec<i32> = Vec::new();
            for (field_id, _) in ARTIFACT_FIELDS {
                if effective_range_union(subtype, 0, 40, *field_id, resalter_boosts.get(field_id))
                    .is_none()
                {
                    pruned.push(*field_id);
                }
            }
            for field_id in &pruned {
                if desired_map.remove(field_id).is_some() {
                    *search_changed = true;
                }
            }

            egui::ScrollArea::both()
                .id_salt(format!("{}_scroll", grid_id))
                .max_height(max_height)
                .auto_shrink([false; 2])
                .show(ui, |ui| {
                    if !pruned.is_empty() {
                        ui.label(
                            egui::RichText::new(format!(
                                "{} stats hidden: impossible for this artifact type",
                                pruned.len()
                            ))
                            .weak(),
                        );
                    }
                    egui::Grid::new(grid_id)
                        .num_columns(4)
                        .spacing([12.0, 4.0])
                        .striped(true)
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new("Field").strong());
                            ui.label(egui::RichText::new("Current").strong());
                            ui.label(egui::RichText::new("Desired").strong());
                            ui.label("");
                            ui.end_row();

                            for (field_id, field_name) in ARTIFACT_FIELDS {
                                if pruned.contains(field_id) {
                                    continue;
                                }
                                let v = values[*field_id as usize];
                                let label = if *field_id == main_field {
                                    format!("{} (main)", field_name)
                                } else {
                                    field_name.to_string()
                                };
                                if v > 0.0 {
                                    ui.label(egui::RichText::new(&label).strong());
                                    ui.label(format!("+{:.1}%", v));
                                } else {
                                    ui.label(egui::RichText::new(&label).weak());
                                    ui.label(egui::RichText::new("-").weak());
                                }

                                // Desired value input.
                                let desired = desired_map.entry(*field_id).or_insert(0.0);
                                let desired_resp = ui.add(
                                    egui::DragValue::new(desired)
                                        .speed(drag_sensitivity)
                                        .range(0.0..=100.0)
                                        .suffix("%"),
                                );
                                if desired_resp.changed() {
                                    *search_changed = true;
                                }

                                // Fourth cell: per-row QoL buttons and the impossibility warning, stacked vertically.
                                ui.vertical(|ui| {
                                    let range = effective_range_union(
                                        subtype,
                                        search_min_tier,
                                        search_max_tier,
                                        *field_id,
                                        resalter_boosts.get(field_id),
                                    );
                                    ui.horizontal(|ui| {
                                        if let Some((rmin, rmax)) = range {
                                            if ui
                                                .small_button("min")
                                                .on_hover_text("Set desired to the minimum")
                                                .clicked()
                                            {
                                                *desired = rmin;
                                                *search_changed = true;
                                            }
                                            if ui
                                                .small_button("max")
                                                .on_hover_text("Set desired to the maximum")
                                                .clicked()
                                            {
                                                *desired = rmax;
                                                *search_changed = true;
                                            }
                                        }
                                        if ui
                                            .small_button("0")
                                            .on_hover_text("Set desired to 0 (clear)")
                                            .clicked()
                                        {
                                            *desired = 0.0;
                                            *search_changed = true;
                                        }
                                    });

                                    // Impossible warning for this field.
                                    if *desired > 0.0 {
                                        let possible = effective_range_union(
                                            subtype,
                                            search_min_tier,
                                            search_max_tier,
                                            *field_id,
                                            resalter_boosts.get(field_id),
                                        )
                                        .map(|(min, max)| {
                                            // The search matches within 0.05.
                                            // The min is achievable, but the max is exclusive (NextDouble() < 1.0), so the upper bound needs a tiny epsilon to catch values like 3.30 when the max is 3.25 (the closest achievable value is ~3.25).
                                            *desired >= min - 0.05
                                                && *desired <= max + 0.05 - 0.0001
                                        })
                                        .unwrap_or(false);
                                        if !possible {
                                            let range_text = effective_range_union(
                                                subtype,
                                                search_min_tier,
                                                search_max_tier,
                                                *field_id,
                                                resalter_boosts.get(field_id),
                                            )
                                            .map(|(min, max)| format!("{:.1}-{:.1}%", min, max))
                                            .unwrap_or_else(|| "never set".to_string());
                                            ui.colored_label(
                                                egui::Color32::RED,
                                                format!(
                                                    "{:.1}% is outside {}",
                                                    desired, range_text
                                                ),
                                            );
                                        }
                                    }
                                });
                                ui.end_row();
                            }
                        });
                });
        });
}

/// The sort key extractor of a merged result list row.
type SortKeyFn = Box<dyn Fn(&ArtifactMatch) -> f32>;

/// The merged result list: exact matches (gold) and, when enabled, partial matches (green) in one list, sortable by closeness or any filtered field, ascending or descending.
/// Filtered by the seed search text.
/// Huge result sets are capped: 50% above 5k results, 25% above 10k, 12.5% above 20k, 5% above 40k, with "Show less" and "Show more" buttons.
#[allow(clippy::too_many_arguments)]
fn artifact_result_list(
    ui: &mut Ui,
    grid_id: &str,
    title: &str,
    scope_text: &str,
    match_search: &str,
    exact: &[ArtifactMatch],
    partial: &[ArtifactMatch],
    show_partial: &mut bool,
    show_all_stats: &mut bool,
    subtype: i32,
    resalter_boosts: &HashMap<i32, ArtifactBoostOverride>,
    sort_key: &mut ResultSortKey,
    sort_desc: &mut bool,
    sub_sort_key: &mut ResultSortKey,
    sub_sort_desc: &mut bool,
    use_sub_sort: &mut bool,
    group_by: &mut ResultGroupBy,
    collapsed_groups: &mut std::collections::HashSet<String>,
    must: &HashMap<i32, f32>,
    can: &HashMap<i32, f32>,
    apply_target: Option<usize>,
    pending_apply: &mut Option<i32>,
    pending_add: &mut Option<i32>,
    pending_add_stockpile: &mut Option<i32>,
    limit: &mut Option<usize>,
    always_all: bool,
    max_height: f32,
) {
    let key = *sort_key;
    let desc = *sort_desc;
    let sub_key = *sub_sort_key;
    let sub_desc = *sub_sort_desc;
    let use_sub = *use_sub_sort;
    let grouping = *group_by;
    let needle = match_search.to_lowercase();
    let mut rows: Vec<(&ArtifactMatch, bool)> = exact
        .iter()
        .map(|m| (m, true))
        .chain(
            (*show_partial)
                .then(|| partial.iter().map(|m| (m, false)))
                .into_iter()
                .flatten(),
        )
        .filter(|(m, _)| needle.is_empty() || m.seed.to_string().contains(&needle))
        .collect();

    let sort_fn = |k: ResultSortKey| -> SortKeyFn {
        match k {
            ResultSortKey::Closeness => Box::new(|m: &ArtifactMatch| m.error),
            ResultSortKey::Tier => Box::new(|m: &ArtifactMatch| m.tier as f32),
            ResultSortKey::Field(f) => Box::new(move |m: &ArtifactMatch| {
                m.values
                    .iter()
                    .find(|(field, _)| *field == f)
                    .map(|(_, v)| *v)
                    .unwrap_or(0.0)
            }),
        }
    };
    let key_fn = sort_fn(key);
    let sub_fn = sort_fn(sub_key);
    let (sort_key_text, sub_sort_key_text): (String, String) = (
        match key {
            ResultSortKey::Closeness => "Closeness".to_string(),
            ResultSortKey::Tier => "Tier".to_string(),
            ResultSortKey::Field(f) => field_name(f),
        },
        match sub_key {
            ResultSortKey::Closeness => "Closeness".to_string(),
            ResultSortKey::Tier => "Tier".to_string(),
            ResultSortKey::Field(f) => field_name(f),
        },
    );
    let cmp = |a: &ArtifactMatch, b: &ArtifactMatch| -> std::cmp::Ordering {
        let primary = if desc {
            key_fn(b).total_cmp(&key_fn(a))
        } else {
            key_fn(a).total_cmp(&key_fn(b))
        };
        if primary != std::cmp::Ordering::Equal {
            return primary;
        }
        if use_sub {
            let secondary = if sub_desc {
                sub_fn(b).total_cmp(&sub_fn(a))
            } else {
                sub_fn(a).total_cmp(&sub_fn(b))
            };
            if secondary != std::cmp::Ordering::Equal {
                return secondary;
            }
        }
        a.seed.cmp(&b.seed)
    };
    rows.sort_by(|a, b| cmp(a.0, b.0));

    // Grouping: rows are laid out as (group header | data row) entries.
    // A group header is a full-width row that spans all columns.
    enum RowKind<'a> {
        Data(&'a ArtifactMatch, bool),
        GroupHeader(String),
    }
    let group_value = |m: &ArtifactMatch| -> Option<String> {
        match grouping {
            ResultGroupBy::None => None,
            ResultGroupBy::Tier => Some(format!("Tier {}", m.tier)),
            ResultGroupBy::Field(f) => {
                let v = m
                    .values
                    .iter()
                    .find(|(field, _)| *field == f)
                    .map(|(_, v)| *v)
                    .unwrap_or(0.0);
                if v > 0.0 {
                    Some(format!("{}: {:.1}%", field_name(f), v))
                } else {
                    Some(format!("{}: -", field_name(f)))
                }
            }
        }
    };
    let mut laid_out: Vec<RowKind> = Vec::with_capacity(rows.len() + 8);
    if grouping != ResultGroupBy::None {
        let mut last_group: Option<String> = None;
        for (m, is_exact) in &rows {
            let g = group_value(m);
            if g != last_group {
                if let Some(g) = g.clone() {
                    laid_out.push(RowKind::GroupHeader(g));
                }
                last_group = g;
            }
            // Collapsed groups only show their header row.
            if let Some(g) = &last_group
                && collapsed_groups.contains(g)
            {
                continue;
            }
            laid_out.push(RowKind::Data(m, *is_exact));
        }
    } else {
        for (m, is_exact) in &rows {
            laid_out.push(RowKind::Data(m, *is_exact));
        }
    }

    // Union of the filtered fields, sorted: the display columns.
    // When "Show all stats" is on, every artifact field becomes a column instead, except fields the subtype can never roll (across any tier, and not enabled by a Resalter override).
    let mut fields: Vec<i32> = if *show_all_stats {
        ARTIFACT_FIELDS
            .iter()
            .map(|(f, _)| *f)
            .filter(|f| effective_range_union(subtype, 0, 40, *f, resalter_boosts.get(f)).is_some())
            .collect()
    } else {
        must.iter()
            .chain(can.iter())
            .filter(|(_, v)| **v > 0.0)
            .map(|(f, _)| *f)
            .collect()
    };
    fields.sort_unstable();
    fields.dedup();

    // Cap huge result sets: 50% above 5k, 25% above 10k, 12.5% above 20k, 5% above 40k, keeping the shown count around the 5k comfort limit.
    // "Show less" halves and "Show more" doubles the shown amount; both can go below the initial percentage, down to a single row.
    let total = rows.len();
    let fraction = if total > 40_000 {
        0.05
    } else if total > 20_000 {
        0.125
    } else if total > 10_000 {
        0.25
    } else if total > 5_000 {
        0.5
    } else {
        1.0
    };
    let initial = (total as f32 * fraction) as usize;
    let capped = !always_all && fraction < 1.0;
    let shown = if capped {
        limit.unwrap_or(initial).clamp(1, total)
    } else {
        total
    };
    // The number of laid-out rows: data rows up to `shown`, plus the group headers that precede them.
    let mut shown_rows = 0usize;
    let mut data_seen = 0usize;
    for r in &laid_out {
        if let RowKind::Data(_, _) = r {
            if data_seen >= shown {
                break;
            }
            data_seen += 1;
        }
        shown_rows += 1;
    }

    egui::Frame::group(ui.style())
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(format!("{} ({})", title, scope_text)).strong());
                if rows.is_empty() {
                    ui.label(egui::RichText::new("No matches.").weak());
                } else if capped {
                    ui.label(format!("Showing {} of {} result(s)", shown, total));
                } else {
                    ui.label(format!("{} result(s)", rows.len()));
                }
            });
            ui.horizontal(|ui| {
                ui.checkbox(show_partial, "Show partial matches");
                ui.checkbox(show_all_stats, "Show all stats")
                    .on_hover_text("Show every artifact stat column, not only the filtered ones");
                ui.separator();
                ui.label("Sort by:");
                egui::ComboBox::from_id_salt(format!("{}_sort", grid_id))
                    .selected_text(&sort_key_text)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(sort_key, ResultSortKey::Closeness, "Closeness");
                        ui.selectable_value(sort_key, ResultSortKey::Tier, "Tier");
                        for f in &fields {
                            let name = field_name(*f);
                            ui.selectable_value(sort_key, ResultSortKey::Field(*f), name);
                        }
                    });
                ui.selectable_value(sort_desc, true, "Desc");
                ui.selectable_value(sort_desc, false, "Asc");
                ui.separator();
                ui.checkbox(use_sub_sort, "Sub Sort");
                if *use_sub_sort {
                    ui.label("Then by:");
                    egui::ComboBox::from_id_salt(format!("{}_sub_sort", grid_id))
                        .selected_text(&sub_sort_key_text)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                sub_sort_key,
                                ResultSortKey::Closeness,
                                "Closeness",
                            );
                            ui.selectable_value(sub_sort_key, ResultSortKey::Tier, "Tier");
                            for f in &fields {
                                let name = field_name(*f);
                                ui.selectable_value(sub_sort_key, ResultSortKey::Field(*f), name);
                            }
                        });
                    ui.selectable_value(sub_sort_desc, true, "Desc");
                    ui.selectable_value(sub_sort_desc, false, "Asc");
                }
                ui.separator();
                ui.label("Group by:");
                let group_text = match grouping {
                    ResultGroupBy::None => "None".to_string(),
                    ResultGroupBy::Tier => "Tier".to_string(),
                    ResultGroupBy::Field(f) => field_name(f),
                };
                egui::ComboBox::from_id_salt(format!("{}_group", grid_id))
                    .selected_text(&group_text)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(group_by, ResultGroupBy::None, "None");
                        ui.selectable_value(group_by, ResultGroupBy::Tier, "Tier");
                        for f in &fields {
                            let name = field_name(*f);
                            ui.selectable_value(group_by, ResultGroupBy::Field(*f), name);
                        }
                    });
                if capped {
                    if ui.button("Show less").clicked() {
                        *limit = Some(shown / 2);
                    }
                    if ui.button("Show more").clicked() {
                        *limit = Some(shown * 2);
                    }
                }
            });
            ui.separator();

            // Fixed-width table: header and body use the exact same per-column widths, so the words always line up with the numbers no matter how much the user scrolls.
            // The widths are measured from the header labels and a sample of the data, so the table can be wider than the viewport and get a horizontal scrollbar.
            let num_cols = fields.len() + 4;
            let font_id = egui::TextStyle::Body.resolve(ui.style());
            let button_font_id = egui::TextStyle::Button.resolve(ui.style());
            let text_height = ui.text_style_height(&egui::TextStyle::Body);
            let button_height = (text_height + 2.0 * ui.spacing().button_padding.y)
                .max(ui.spacing().interact_size.y);
            let row_height = text_height.max(button_height);
            let x_spacing = 12.0;
            let measure = |ui: &Ui, text: &str, font: &egui::FontId| -> f32 {
                ui.fonts_mut(|f| {
                    f.layout_no_wrap(text.to_string(), font.clone(), egui::Color32::PLACEHOLDER)
                        .size()
                        .x
                })
            };

            let apply_w =
                measure(ui, "Apply", &button_font_id) + 2.0 * ui.spacing().button_padding.x;
            let add_w = measure(ui, "Add to Inventory", &button_font_id)
                + 2.0 * ui.spacing().button_padding.x;
            let add_stockpile_w = measure(ui, "Add to stockpile", &button_font_id)
                + 2.0 * ui.spacing().button_padding.x;
            let mut col_widths: Vec<f32> = Vec::with_capacity(num_cols);
            col_widths.push(measure(ui, "Seed", &font_id).max(40.0) + 2.0);
            col_widths.push(measure(ui, "Tier", &font_id) + 2.0);
            for f in &fields {
                col_widths.push(measure(ui, &field_name(*f), &font_id) + 2.0);
            }
            col_widths.push(measure(ui, "Closeness", &font_id) + 2.0);
            col_widths.push(apply_w + add_w + add_stockpile_w + 3.0 * 2.0);

            // Widen columns to fit a sample of the data so cells never overflow their column.
            let sample = laid_out.iter().take(300);
            for row_kind in sample {
                if let RowKind::Data(m, _) = row_kind {
                    col_widths[0] =
                        col_widths[0].max(measure(ui, &m.seed.to_string(), &font_id) + 2.0);
                    col_widths[1] =
                        col_widths[1].max(measure(ui, &m.tier.to_string(), &font_id) + 2.0);
                    for (i, f) in fields.iter().enumerate() {
                        let actual = m
                            .values
                            .iter()
                            .find(|(field, _)| field == f)
                            .map(|(_, v)| *v)
                            .unwrap_or(0.0);
                        let text = if actual > 0.0 {
                            format!("{:.1}%", actual)
                        } else {
                            "-".to_string()
                        };
                        col_widths[2 + i] =
                            col_widths[2 + i].max(measure(ui, &text, &font_id) + 2.0);
                    }
                    let closeness = format!("{:.2}", m.error);
                    col_widths[num_cols - 2] =
                        col_widths[num_cols - 2].max(measure(ui, &closeness, &font_id) + 2.0);
                }
            }
            let total_width: f32 =
                col_widths.iter().sum::<f32>() + x_spacing * (num_cols as f32 - 1.0);

            // Pinned header: its own horizontal scroll area, synced to the body's horizontal offset each frame.
            // The body ScrollArea derives its id from an ID salt, so the lookup must use the same ID, not a String.
            let body_scroll_id =
                ui.make_persistent_id(egui::Id::new(format!("{}_scroll", grid_id)));
            let body_offset_x =
                egui::containers::scroll_area::State::load(ui.ctx(), body_scroll_id)
                    .map(|s| s.offset.x)
                    .unwrap_or(0.0);
            egui::ScrollArea::horizontal()
                .id_salt(format!("{}_hdr_scroll", grid_id))
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .horizontal_scroll_offset(body_offset_x)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [col_widths[0], row_height],
                            egui::Label::new(egui::RichText::new("Seed").strong()),
                        );
                        ui.add_sized(
                            [col_widths[1], row_height],
                            egui::Label::new(egui::RichText::new("Tier").strong()),
                        );
                        for (i, f) in fields.iter().enumerate() {
                            ui.add_sized(
                                [col_widths[2 + i], row_height],
                                egui::Label::new(egui::RichText::new(field_name(*f)).strong()),
                            );
                        }
                        ui.add_sized(
                            [col_widths[num_cols - 2], row_height],
                            egui::Label::new(egui::RichText::new("Closeness").strong()),
                        );
                        ui.add_sized([col_widths[num_cols - 1], row_height], egui::Label::new(""));
                    });
                });
            ui.add_space(2.0);

            // Virtualized rows: only the rows visible in the scroll viewport are laid out each frame.
            // With 1k+ results this is the difference between a handful of widgets and thousands per frame.
            let total_rows = shown_rows;

            egui::ScrollArea::both()
                .id_salt(format!("{}_scroll", grid_id))
                .max_height(max_height)
                .auto_shrink([false; 2])
                .show_rows(ui, row_height, total_rows, |ui, row_range| {
                    for row in row_range {
                        ui.horizontal(|ui| match &laid_out[row] {
                            RowKind::GroupHeader(text) => {
                                let collapsed = collapsed_groups.contains(text);
                                let arrow = if collapsed { ">" } else { "v" };
                                let resp = ui.add_sized(
                                    [total_width, row_height],
                                    egui::Button::selectable(
                                        collapsed,
                                        egui::RichText::new(format!("{} {}", arrow, text)).strong(),
                                    ),
                                );
                                if resp.clicked() {
                                    if collapsed {
                                        collapsed_groups.remove(text);
                                    } else {
                                        collapsed_groups.insert(text.clone());
                                    }
                                }
                            }
                            RowKind::Data(m, is_exact) => {
                                let row_color = if *is_exact {
                                    egui::Color32::GOLD
                                } else {
                                    egui::Color32::LIGHT_GREEN
                                };
                                ui.add_sized(
                                    [col_widths[0], row_height],
                                    egui::Label::new(
                                        egui::RichText::new(m.seed.to_string()).color(row_color),
                                    ),
                                );
                                ui.add_sized(
                                    [col_widths[1], row_height],
                                    egui::Label::new(
                                        egui::RichText::new(m.tier.to_string()).color(row_color),
                                    ),
                                );
                                for (i, f) in fields.iter().enumerate() {
                                    let actual = m
                                        .values
                                        .iter()
                                        .find(|(field, _)| field == f)
                                        .map(|(_, v)| *v)
                                        .unwrap_or(0.0);
                                    let text = if actual > 0.0 {
                                        format!("{:.1}%", actual)
                                    } else {
                                        "-".to_string()
                                    };
                                    ui.add_sized(
                                        [col_widths[2 + i], row_height],
                                        egui::Label::new(
                                            egui::RichText::new(text).color(row_color),
                                        ),
                                    );
                                }
                                ui.add_sized(
                                    [col_widths[num_cols - 2], row_height],
                                    egui::Label::new(
                                        egui::RichText::new(format!("{:.2}", m.error))
                                            .color(row_color),
                                    ),
                                );
                                ui.horizontal(|ui| {
                                    if ui
                                        .add_sized(
                                            [apply_w, row_height],
                                            egui::Button::new("Apply"),
                                        )
                                        .on_hover_text("Set the selected artifact's seed to this")
                                        .clicked()
                                        && apply_target.is_some()
                                    {
                                        *pending_apply = Some(m.seed);
                                    }
                                    if ui
                                        .add_sized(
                                            [add_w, row_height],
                                            egui::Button::new("Add to Inventory"),
                                        )
                                        .on_hover_text(
                                            "Add a new artifact with this seed to the inventory",
                                        )
                                        .clicked()
                                    {
                                        *pending_add = Some(m.seed);
                                    }
                                    if ui
                                        .add_sized(
                                            [add_stockpile_w, row_height],
                                            egui::Button::new("Add to stockpile"),
                                        )
                                        .on_hover_text(
                                            "Add a new stockpiled artifact with this seed",
                                        )
                                        .clicked()
                                    {
                                        *pending_add_stockpile = Some(m.seed);
                                    }
                                });
                            }
                        });
                    }
                });
        });
}

impl SaveEditor {
    pub fn show_artifacts_ui(&mut self, ui: &mut Ui, save: &mut SaveData) {
        ui.add(
            egui::Label::new(
                "Artifact values are not stored in the save: the game rolls them from a seed on load. \
                Edit the seed or reroll it to change the values. \
                Talisman boosts come from the equipped talismans' flags, shown below for reference.",
            )
            .wrap(),
        );

        // Apply pending list actions from the row buttons (set last frame, applied here so the list and selection stay in sync).
        if let Some(idx) = self.artifact_pending_remove.take() {
            if idx < save.equipment.inventory_items.len() {
                save.equipment.inventory_items.remove(idx);
            }
            if self.selected_artifact == Some(idx) {
                self.selected_artifact = None;
            }
        }
        if let Some(idx) = self.artifact_pending_clone.take()
            && idx < save.equipment.inventory_items.len()
        {
            let clone = save.equipment.inventory_items[idx].clone();
            save.equipment.inventory_items.push(clone);
            self.selected_artifact = Some(save.equipment.inventory_items.len() - 1);
        }
        if let Some((idx, dir)) = self.artifact_pending_move.take() {
            let items = &mut save.equipment.inventory_items;
            if idx < items.len() {
                let target = idx as i32 + dir;
                if target >= 0 && (target as usize) < items.len() {
                    items.swap(idx, target as usize);
                    if self.selected_artifact == Some(idx) {
                        self.selected_artifact = Some(target as usize);
                    }
                }
            }
        }

        // Collect artifact items (type 6, subtype 3/4/5) as owned data.
        let catalog = self.catalog.as_ref();
        let mut artifacts: Vec<ArtifactEntry> = Vec::new();
        for (idx, item) in save.equipment.inventory_items.iter().enumerate() {
            let Some(def) = catalog.and_then(|c| c.loot_defs.get(item.loot_idx as usize)) else {
                continue;
            };
            if def.type_ == 6 && (3..=5).contains(&def.sub_type) {
                let name = def
                    .title
                    .first()
                    .filter(|t| !t.is_empty())
                    .cloned()
                    .unwrap_or_else(|| format!("Item {}", item.loot_idx));
                artifacts.push(ArtifactEntry {
                    inv_idx: idx,
                    seed: artifact_seed(item),
                    subtype: def.sub_type,
                    name,
                });
            }
        }

        if artifacts.is_empty() {
            ui.label("No artifacts (talisman subtype Attack/Defense/Utility) in the inventory.");
            return;
        }

        let mut selected: Option<usize> = self.selected_artifact;
        let mut selected_changed = false;

        // Resalter override info for the impossibility check, loaded once per game path.
        let resalter_boosts = self.resalter_boosts_cache();
        let drag_sensitivity = self.config.drag_value_sensitivity;

        // Left panel: artifact list.
        let list_width = if self.config.artifact_list_width > 0.0 {
            self.config.artifact_list_width.max(120.0)
        } else {
            330.0
        };
        let left_panel = egui::Panel::left("artifact_list")
            .resizable(true)
            .default_size(list_width)
            .min_size(120.0)
            .frame(egui::Frame::side_top_panel(&ui.style()).inner_margin(egui::Margin::same(2)))
            .show(ui, |ui| {
                ui.label(egui::RichText::new("Artifacts").strong());
                // Row button widths, measured once: the label truncates into the remaining space so the buttons stay visible.
                let button_font_id = egui::TextStyle::Button.resolve(ui.style());
                let measure = |ui: &Ui, text: &str| -> f32 {
                    ui.fonts_mut(|f| {
                        f.layout_no_wrap(
                            text.to_string(),
                            button_font_id.clone(),
                            egui::Color32::PLACEHOLDER,
                        )
                        .size()
                        .x
                    })
                };
                let btn_w =
                    |ui: &Ui, text: &str| measure(ui, text) + 2.0 * ui.spacing().button_padding.x;
                let row_buttons_w = btn_w(ui, "Remove")
                    + btn_w(ui, "Clone")
                    + btn_w(ui, "/\\")
                    + btn_w(ui, "\\/")
                    // Five gaps: after the label, between the four buttons, and after the last button (egui adds item_spacing after every widget).
                    + 5.0 * ui.spacing().item_spacing.x
                    // Trailing padding after the last button: without it every row is 6px wider than the panel, so the panel grows 6px per repaint until it fills the window.
                    + 6.0
                    // Slack for pixel rounding: the estimate must never be smaller than the real row width, or the panel grows a pixel per repaint.
                    + 2.0;
                // Uniform row height: the label button is sized to the interact height and the small buttons are text-height, so every row is identical.
                let text_height = ui.text_style_height(&egui::TextStyle::Body);
                let button_height = (text_height + 2.0 * ui.spacing().button_padding.y)
                    .max(ui.spacing().interact_size.y);
                let row_h = text_height.max(button_height);
                // Virtualized rows: only the rows visible in the scroll viewport are laid out each frame.
                // A large artifact inventory renders a handful of widgets instead of one per artifact.
                egui::ScrollArea::vertical()
                    .auto_shrink([false; 2])
                    .show_rows(ui, row_h, artifacts.len(), |ui, row_range| {
                        for row in row_range {
                            let entry = &artifacts[row];
                            let tier = artifact_tier(entry.seed);
                            let values = compute_artifact_values(entry.seed, entry.subtype, tier);
                            let rarity = artifact_rarity(&values);
                            let is_selected = selected == Some(entry.inv_idx);
                            let label = format!(
                                "{} (T{}{})",
                                entry.name,
                                tier,
                                if rarity > 0 {
                                    format!(", R{}", rarity)
                                } else {
                                    String::new()
                                }
                            );
                            ui.horizontal(|ui| {
                                let label_w = (ui.available_width() - row_buttons_w).max(40.0);
                                if ui
                                    .add_sized(
                                        [label_w, row_h],
                                        egui::Button::selectable(is_selected, label).truncate(),
                                    )
                                    .clicked()
                                {
                                    if !is_selected {
                                        selected_changed = true;
                                        // A different artifact means a different search: reset the sort to closeness.
                                        self.artifact_result_sort_key = ResultSortKey::Closeness;
                                        self.artifact_result_sort_desc = false;
                                        self.artifact_result_sub_sort_key =
                                            ResultSortKey::Closeness;
                                        self.artifact_result_sub_sort_desc = false;
                                        self.artifact_use_sub_sort = false;
                                        self.artifact_result_group_by = ResultGroupBy::None;
                                        self.artifact_collapsed_groups.clear();
                                    }
                                    selected = Some(entry.inv_idx);
                                }
                                ui.small_button("Remove")
                                    .on_hover_text("Remove this artifact from the inventory")
                                    .clicked()
                                    .then(|| self.artifact_pending_remove = Some(entry.inv_idx));
                                ui.small_button("Clone")
                                    .on_hover_text("Duplicate this artifact")
                                    .clicked()
                                    .then(|| self.artifact_pending_clone = Some(entry.inv_idx));
                                ui.small_button("/\\")
                                    .on_hover_text("Move this artifact up")
                                    .clicked()
                                    .then(|| {
                                        self.artifact_pending_move = Some((entry.inv_idx, -1))
                                    });
                                ui.small_button("\\/")
                                    .on_hover_text("Move this artifact down")
                                    .clicked()
                                    .then(|| self.artifact_pending_move = Some((entry.inv_idx, 1)));
                                // Right padding so the last button does not touch the sidebar edge.
                                ui.add_space(6.0);
                            });
                        }
                    });
            });

        // Save the left panel width when resized.
        let actual_width = left_panel.response.rect.width();
        if (actual_width - self.config.artifact_list_width).abs() > 0.1 {
            self.config.artifact_list_width = actual_width;
            self.config_save_timer = 0.5;
        }

        // Selection data, shared by the right sidebar and the central panel.
        let sel_idx = selected;
        let selection = sel_idx.and_then(|i| artifacts.iter().find(|e| e.inv_idx == i));

        if let Some(entry) = selection {
            let sel_idx = entry.inv_idx;
            let seed = entry.seed;
            let subtype = entry.subtype;
            let tier = artifact_tier(seed);
            let values = compute_artifact_values(seed, subtype, tier);
            let subtype_name = loot_names::get_subtype_name(6, subtype);
            let mut search_changed = selected_changed;

            // The tier range the current search scope covers, used by the editor panels for possibility checks and min/max buttons.
            let (search_min_tier, search_max_tier) = search_tier_range(
                self.artifact_search_scope,
                tier,
                self.artifact_min_tier,
                self.artifact_max_tier,
            );

            // Right sidebar: the two editor panels, resizable, defaulting to 40% of the remaining width.
            let full_width = ui.available_width();
            let sidebar_width = if self.config.artifact_sidebar_width > 0.0 {
                self.config.artifact_sidebar_width.max(320.0)
            } else {
                (full_width * 0.4).max(360.0)
            };
            let right_panel = egui::Panel::right("artifact_sidebar")
                .frame(egui::Frame::side_top_panel(&ui.style()).inner_margin(egui::Margin::same(2)))
                .resizable(true)
                .default_size(sidebar_width)
                .min_size(320.0)
                .max_size(full_width * 0.8)
                .size_range(320.0..=full_width * 0.8)
                .show(ui, |ui| {
                    let editors_h = ((ui.available_height() - 15.0) / 2.0).max(120.0);

                    ui.allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), editors_h),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            artifact_editor_panel(
                                ui,
                                "can_editor",
                                "Partial match",
                                &mut self.artifact_can_values,
                                drag_sensitivity,
                                subtype,
                                search_min_tier,
                                search_max_tier,
                                &values,
                                &resalter_boosts,
                                editors_h,
                                &mut search_changed,
                            );
                        },
                    );
                    ui.add_space(7.0);
                    ui.allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), editors_h),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            artifact_editor_panel(
                                ui,
                                "must_editor",
                                "Must match",
                                &mut self.artifact_desired_values,
                                drag_sensitivity,
                                subtype,
                                search_min_tier,
                                search_max_tier,
                                &values,
                                &resalter_boosts,
                                editors_h,
                                &mut search_changed,
                            );
                        },
                    );
                });

            // Save the sidebar width when resized.
            let actual_width = right_panel.response.rect.width();
            if (actual_width - self.config.artifact_sidebar_width).abs() > 0.1 {
                self.config.artifact_sidebar_width = actual_width;
                self.config_save_timer = 0.5;
            }

            // Central panel: the selected artifact header, search controls and the results list.
            egui::CentralPanel::default()
                .frame(egui::Frame::central_panel(&ui.style()).inner_margin(egui::Margin::same(2)))
                .show(ui, |ui| {
                    ui.heading(&entry.name);
                    ui.label(format!("Type: Charm - {}", subtype_name));
                    ui.label(format!(
                        "Rarity: {}",
                        match artifact_rarity(&values) {
                            0 => "Common".to_string(),
                            1 => "Rare".to_string(),
                            2 => "Very Rare".to_string(),
                            3 => "Legendary".to_string(),
                            _ => "Epic".to_string(),
                        }
                    ));
                    ui.separator();

                    artifact_header(
                        ui,
                        &mut self.artifact_match_search,
                        &mut self.artifact_search_scope,
                        &mut self.artifact_min_tier,
                        &mut self.artifact_max_tier,
                        drag_sensitivity,
                        tier,
                        seed,
                        sel_idx,
                        save,
                        &mut search_changed,
                    );
                    // Remember the tier scope and sort settings when the config option is enabled.
                    if self.config.remember_artifact_search {
                        let changed = self.config.artifact_search_scope
                            != self.artifact_search_scope
                            || self.config.artifact_result_sort_key
                                != self.artifact_result_sort_key
                            || self.config.artifact_result_sort_desc
                                != self.artifact_result_sort_desc
                            || self.config.artifact_result_sub_sort_key
                                != self.artifact_result_sub_sort_key
                            || self.config.artifact_result_sub_sort_desc
                                != self.artifact_result_sub_sort_desc
                            || self.config.artifact_use_sub_sort != self.artifact_use_sub_sort
                            || self.config.artifact_result_group_by
                                != self.artifact_result_group_by;
                        self.config.artifact_search_scope = self.artifact_search_scope;
                        self.config.artifact_result_sort_key = self.artifact_result_sort_key;
                        self.config.artifact_result_sort_desc = self.artifact_result_sort_desc;
                        self.config.artifact_result_sub_sort_key =
                            self.artifact_result_sub_sort_key;
                        self.config.artifact_result_sub_sort_desc =
                            self.artifact_result_sub_sort_desc;
                        self.config.artifact_use_sub_sort = self.artifact_use_sub_sort;
                        self.config.artifact_result_group_by = self.artifact_result_group_by;
                        if changed {
                            self.config_save_timer = 0.1;
                        }
                    }
                    ui.separator();

                    // The header can change the seed (tier/seed drags, reroll).
                    // Re-read it and the tier so the search follows the new seed/tier.
                    let seed = save
                        .equipment
                        .inventory_items
                        .get(sel_idx)
                        .map(artifact_seed)
                        .unwrap_or(seed);
                    let tier = artifact_tier(seed);
                    if seed != entry.seed {
                        search_changed = true;
                    }

                    // Live search: recompute both match lists whenever a setting changed.
                    if search_changed {
                        recompute_matches(
                            &mut self.artifact_exact_matches,
                            &mut self.artifact_partial_matches,
                            &self.artifact_desired_values,
                            &self.artifact_can_values,
                            subtype,
                            self.artifact_search_scope,
                            tier,
                            self.artifact_min_tier,
                            self.artifact_max_tier,
                            &resalter_boosts,
                        );
                        // A new result set starts at the size-based cap again.
                        self.artifact_result_limit = None;
                        search_changed = false;
                    }

                    // Apply a chosen seed from a match list (pending state set by the Apply button click, processed here so the lists can update).
                    if let Some(new_seed) = self.artifact_pending_apply.take()
                        && let Some(item) = save.equipment.inventory_items.get_mut(sel_idx)
                    {
                        item.artifact_seed = new_seed;
                        item.upgrade = new_seed;
                    }
                    // Add a brand-new artifact with the chosen seed to the inventory.
                    if let Some(new_seed) = self.artifact_pending_add.take() {
                        let loot_idx = save
                            .equipment
                            .inventory_items
                            .get(sel_idx)
                            .map(|i| i.loot_idx)
                            .unwrap_or(0);
                        save.equipment.inventory_items.push(Item {
                            loot_idx,
                            count: 1,
                            upgrade: new_seed,
                            stock_piled: false,
                            artifact_seed: new_seed,
                            item_version: 0,
                            rarity: 1,
                        });
                    }
                    // Add a brand-new stockpiled artifact with the chosen seed.
                    if let Some(new_seed) = self.artifact_pending_add_stockpile.take() {
                        let loot_idx = save
                            .equipment
                            .inventory_items
                            .get(sel_idx)
                            .map(|i| i.loot_idx)
                            .unwrap_or(0);
                        save.equipment.inventory_items.push(Item {
                            loot_idx,
                            count: 1,
                            upgrade: new_seed,
                            stock_piled: true,
                            artifact_seed: new_seed,
                            item_version: 0,
                            rarity: 1,
                        });
                    }

                    let scope_text = match self.artifact_search_scope {
                        SearchTierScope::StaticTier => format!("tier {}", tier),
                        SearchTierScope::MinMax => format!(
                            "tiers {}-{}",
                            self.artifact_min_tier, self.artifact_max_tier
                        ),
                        SearchTierScope::AllTiers => "all tiers".to_string(),
                    };

                    // The results list fill the rest of the central panel.
                    artifact_result_list(
                        ui,
                        "results_list",
                        "Results",
                        &scope_text,
                        &self.artifact_match_search,
                        &self.artifact_exact_matches,
                        &self.artifact_partial_matches,
                        &mut self.artifact_show_partial,
                        &mut self.artifact_show_all_stats,
                        subtype,
                        &resalter_boosts,
                        &mut self.artifact_result_sort_key,
                        &mut self.artifact_result_sort_desc,
                        &mut self.artifact_result_sub_sort_key,
                        &mut self.artifact_result_sub_sort_desc,
                        &mut self.artifact_use_sub_sort,
                        &mut self.artifact_result_group_by,
                        &mut self.artifact_collapsed_groups,
                        &self.artifact_desired_values,
                        &self.artifact_can_values,
                        Some(sel_idx),
                        &mut self.artifact_pending_apply,
                        &mut self.artifact_pending_add,
                        &mut self.artifact_pending_add_stockpile,
                        &mut self.artifact_result_limit,
                        self.config.always_load_all_results,
                        ui.available_height().max(120.0),
                    );

                    // A search change triggered inside the panels must still recompute.
                    if search_changed {
                        recompute_matches(
                            &mut self.artifact_exact_matches,
                            &mut self.artifact_partial_matches,
                            &self.artifact_desired_values,
                            &self.artifact_can_values,
                            subtype,
                            self.artifact_search_scope,
                            tier,
                            self.artifact_min_tier,
                            self.artifact_max_tier,
                            &resalter_boosts,
                        );
                        // A new result set starts at the size-based cap again.
                        self.artifact_result_limit = None;
                    }
                });
        } else {
            egui::CentralPanel::default()
                .frame(egui::Frame::central_panel(&ui.style()).inner_margin(egui::Margin::same(2)))
                .show(ui, |ui| {
                    ui.label("Select an artifact.");
                });
        }

        self.selected_artifact = selected;

        ui.add_space(16.0);
        ui.separator();
        self.show_talismans_ui(ui, save);
    }

    /// The Resalter artifact boost overrides for the current game path, cached so the JSON is not re-read from disk every frame.
    /// Returns an owned copy so the caller can hold it across closures that also borrow `self`.
    fn resalter_boosts_cache(&mut self) -> HashMap<i32, ArtifactBoostOverride> {
        let path = self.config.sas2_game_path.clone();
        if self
            .resalter_boosts_cache
            .as_ref()
            .is_some_and(|(cached_path, _)| Some(cached_path) == path.as_ref())
        {
            return self.resalter_boosts_cache.as_ref().unwrap().1.clone();
        }
        let boosts = path
            .as_deref()
            .map(load_resalter_artifact_boosts)
            .unwrap_or_default();
        self.resalter_boosts_cache = Some((path.unwrap_or_default(), boosts.clone()));
        boosts
    }

    /// Show equipped talismans and the effective charm values they produce.
    fn show_talismans_ui(&self, ui: &mut Ui, save: &SaveData) {
        ui.heading("Equipped Talismans");
        ui.add(
            egui::Label::new(
                "Charm boosts are computed from the flags of equipped talismans: each flag counts how many equipped talismans share it, giving a tier of 1.0 / 1.25 / 1.35 / 1.4. \
                 The effective value is that tier times the flag's vanilla magnitude. \
                 Nothing here is stored in the save.",
            )
            .wrap(),
        );
        ui.add_space(8.0);

        let catalog = self.catalog.as_ref();
        let items = &save.equipment.inventory_items;
        let equipped = &save.equipment.equipped_items;

        // Collect equipped talismans (slots 7/8/9/20) with their flags.
        let mut talisman_flags: Vec<(String, Vec<i32>)> = Vec::new();
        for slot in CHARM_SLOTS {
            let Some(&inv_idx) = equipped.get(slot as usize) else {
                continue;
            };
            if inv_idx < 0 || inv_idx as usize >= items.len() {
                continue;
            }
            let item = &items[inv_idx as usize];
            let Some(def) = catalog.and_then(|c| c.loot_defs.get(item.loot_idx as usize)) else {
                continue;
            };
            if def.type_ != 6 || def.sub_type > 2 {
                continue;
            }
            let name = def
                .title
                .first()
                .filter(|t| !t.is_empty())
                .cloned()
                .unwrap_or_else(|| format!("Item {}", item.loot_idx));
            talisman_flags.push((name, def.flags.clone()));
        }

        if talisman_flags.is_empty() {
            ui.label("No talismans equipped (ring/amulet/dagger slots).");
            return;
        }

        // Count flags across equipped talismans.
        let mut flag_counts: std::collections::BTreeMap<i32, i32> =
            std::collections::BTreeMap::new();
        for (_, flags) in &talisman_flags {
            for flag in flags {
                *flag_counts.entry(*flag).or_insert(0) += 1;
            }
        }

        // Equipped talismans list
        ui.label(egui::RichText::new("Equipped:").strong());
        for (name, flags) in &talisman_flags {
            let flag_names: Vec<&str> = flags
                .iter()
                .map(|f| loot_names::get_flag_name(6, *f))
                .collect();
            ui.label(format!("{}: {}", name, flag_names.join(", ")));
        }

        ui.add_space(8.0);
        ui.label(egui::RichText::new("Effective charm values:").strong());

        egui::ScrollArea::vertical()
            .max_height(300.0)
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                egui::Grid::new("charm_values")
                    .num_columns(3)
                    .spacing([16.0, 4.0])
                    .striped(true)
                    .show(ui, |ui| {
                        ui.label(egui::RichText::new("Boost").strong());
                        ui.label(egui::RichText::new("Count").strong());
                        ui.label(egui::RichText::new("Effective").strong());
                        ui.end_row();

                        for (flag, count) in &flag_counts {
                            let name = loot_names::get_flag_name(6, *flag);
                            let unit = charm_unit(*flag);
                            let suffix = match unit {
                                CharmUnit::Percent => "%",
                                CharmUnit::Flat => "",
                            };
                            let effective = charm_effective(*flag, *count);
                            let vanilla = charm_vanilla(*flag);
                            ui.label(format!("[{}] {}", flag, name));
                            ui.label(count.to_string());
                            ui.label(format!(
                                "{:.1}{} (vanilla {:.1}{})",
                                effective, suffix, vanilla, suffix
                            ));
                            ui.end_row();
                        }
                    });
            });
    }
}
