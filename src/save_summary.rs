//! What the save list shows about one save file.

use sas_parser::{GameSave, SaveData, sas1};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

/// What the portrait of a save is drawn from.
#[derive(Clone, Debug)]
pub enum Looks {
    Sas1(Arc<sas1::SaveData>),
    Sas2(Arc<SaveData>),
}

#[derive(Clone, Debug)]
pub struct Summary {
    pub name: String,
    pub level: i32,
    /// New game plus cycle, 0 on the first playthrough.
    pub ng: i64,
    /// "Enhanced" or "Classic" for Salt and Sanctuary, "Hazeburnt" for a hazeburnt Salt and Sacrifice character.
    pub mode: Option<&'static str>,
    pub salt: i64,
    pub money: i64,
    /// "gold" or "silver".
    pub money_name: &'static str,
    pub seconds: f64,
    pub looks: Looks,
}

pub fn summarize(save: &GameSave) -> Summary {
    match save {
        GameSave::Sas1(save) => Summary {
            name: save.name.clone(),
            level: save.stats.level,
            ng: i64::from(save.playthrough_number),
            mode: Some(if save.is_enhanced {
                "Enhanced"
            } else {
                "Classic"
            }),
            salt: i64::from(save.salt),
            money: i64::from(save.gold),
            money_name: "gold",
            seconds: save.elapsed_time_ticks as f64 / 10_000_000.0,
            looks: Looks::Sas1(Arc::new(save.clone())),
        },
        GameSave::Sas2(save) => Summary {
            name: save.name.clone(),
            level: save.stats.level,
            ng: save.flags.ng_level as i64,
            mode: save.stats.hazeburnt.then_some("Hazeburnt"),
            salt: save.stats.xp,
            money: save.stats.silver,
            money_name: "silver",
            seconds: save.stats.time_played,
            looks: Looks::Sas2(Arc::new(save.clone())),
        },
    }
}

/// The two largest units of a play time, such as "1d 4h" or "12m 5s".
pub fn humanize(seconds: f64) -> String {
    let total = seconds.max(0.0) as u64;
    let (days, hours, minutes, seconds) = (
        total / 86_400,
        total / 3_600 % 24,
        total / 60 % 60,
        total % 60,
    );
    if days > 0 {
        format!("{days}d {hours}h {minutes}m")
    } else if hours > 0 {
        format!("{hours}h {minutes}m")
    } else if minutes > 0 {
        format!("{minutes}m {seconds}s")
    } else {
        format!("{seconds}s")
    }
}

/// How long ago `time` was, in its largest unit.
pub fn ago(time: SystemTime, now: SystemTime) -> String {
    let seconds = now.duration_since(time).unwrap_or_default().as_secs();
    let (count, unit) = match seconds {
        0..60 => return "just now".to_string(),
        60..3_600 => (seconds / 60, "minute"),
        3_600..86_400 => (seconds / 3_600, "hour"),
        86_400..2_592_000 => (seconds / 86_400, "day"),
        2_592_000..31_536_000 => (seconds / 2_592_000, "month"),
        _ => (seconds / 31_536_000, "year"),
    };
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} {unit}{plural} ago")
}

/// The slot the game shows for `datN.slv`, counting from 1.
pub fn slot(path: &Path) -> Option<u64> {
    let (number, _) = crate::save_location::save_sort_key(path);
    number.checked_add(1)
}

pub fn date(time: SystemTime) -> String {
    chrono::DateTime::<chrono::Local>::from(time)
        .format("%Y-%m-%d %H:%M")
        .to_string()
}

#[derive(Clone, Debug)]
pub struct SaveCard {
    pub path: PathBuf,
    pub modified: SystemTime,
    pub summary: Result<Summary, String>,
}

fn read_summary(path: &Path) -> Result<Summary, String> {
    let data = fs::read(path).map_err(|error| error.to_string())?;
    // A damaged file must not take the whole list down, even where the parser panics.
    std::panic::catch_unwind(|| GameSave::from_bytes(&data))
        .map_err(|_| "This save is damaged.".to_string())?
        .map(|save| summarize(&save))
        .map_err(|error| error.to_string())
}

/// Read the saves in `dir` in slot order, followed by other files by name.
pub fn read_cards(dir: &Path) -> Vec<SaveCard> {
    let mut cards: Vec<SaveCard> = crate::save_folders::save_files(dir)
        .into_iter()
        .map(|path| SaveCard {
            modified: crate::save_folders::modified(&path),
            summary: read_summary(&path),
            path,
        })
        .collect();
    cards.sort_by_key(|card| crate::save_location::save_sort_key(&card.path));
    cards
}
