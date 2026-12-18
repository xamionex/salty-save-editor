//! Days, hours, minutes and seconds inputs for a play time.

use eframe::egui;

/// Split into days, hours, minutes and whole seconds, plus the fraction of a second.
pub fn split(seconds: f64) -> ([u64; 4], f64) {
    let seconds = seconds.max(0.0);
    let total = seconds as u64;
    let parts = [
        total / 86_400,
        total / 3_600 % 24,
        total / 60 % 60,
        total % 60,
    ];
    (parts, seconds - total as f64)
}

/// The reverse of [`split`]. Parts past their usual limit carry into the larger units.
pub fn join([days, hours, minutes, seconds]: [u64; 4], fraction: f64) -> f64 {
    let total = days
        .saturating_mul(86_400)
        .saturating_add(hours.saturating_mul(3_600))
        .saturating_add(minutes.saturating_mul(60))
        .saturating_add(seconds);
    total as f64 + fraction
}

/// A seconds input followed by the same time in days, hours, minutes and seconds. Returns true when edited.
pub fn time_played(ui: &mut egui::Ui, seconds: &mut f64) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        changed = ui
            .add(egui::DragValue::new(seconds).speed(1.0).range(0.0..=1e12))
            .changed();
        let (mut parts, fraction) = split(*seconds);
        let mut parts_changed = false;
        for (part, unit) in parts
            .iter_mut()
            .zip(["days", "hours", "minutes", "seconds"])
        {
            ui.label("|");
            parts_changed |= ui.add(egui::DragValue::new(part).speed(0.1)).changed();
            ui.label(unit);
        }
        if parts_changed {
            *seconds = join(parts, fraction);
            changed = true;
        }
    });
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_and_joins_without_losing_the_fraction() {
        let (parts, fraction) = split(90_061.25);
        assert_eq!(parts, [1, 1, 1, 1]);
        assert_eq!(join(parts, fraction), 90_061.25);
        assert_eq!(join([0, 25, 0, 0], 0.0), 90_000.0);
    }
}
