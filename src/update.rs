//! Asks GitHub once per start whether there is a newer save editor, if the user allowed it.

use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

pub const PAGE: &str = "https://github.com/xamionex/salty-save-editor/releases/latest";
const API: &str = "https://api.github.com/repos/xamionex/salty-save-editor/releases/latest";

/// The newer version arrives here, if there is one. Without internet nothing arrives.
pub fn check(ctx: eframe::egui::Context) -> Receiver<String> {
    let (send, receive) = channel();
    std::thread::spawn(move || {
        if let Some(version) = latest().filter(|v| is_newer(v, env!("CARGO_PKG_VERSION")))
            && send.send(version).is_ok()
        {
            ctx.request_repaint();
        }
    });
    receive
}

fn latest() -> Option<String> {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .build();
    let mut answer = ureq::Agent::new_with_config(config)
        .get(API)
        .header("User-Agent", "salty-save-editor")
        .call()
        .ok()?;
    let release: serde_json::Value =
        serde_json::from_str(&answer.body_mut().read_to_string().ok()?).ok()?;
    Some(release["tag_name"].as_str()?.trim_start_matches('v').to_string())
}

fn is_newer(version: &str, current: &str) -> bool {
    match (numbers(version), numbers(current)) {
        (Some(version), Some(current)) => version > current,
        _ => false,
    }
}

fn numbers(version: &str) -> Option<Vec<u32>> {
    version.split('.').map(|part| part.parse().ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_higher_version_numbers_are_newer() {
        assert!(is_newer("2.10.0", "2.9.1"));
        assert!(is_newer("3.0.0", "2.9.1"));
        assert!(!is_newer("2.2.0", "2.2.0"));
        assert!(!is_newer("2.1.9", "2.2.0"));
        assert!(!is_newer("build-e696b0d", "2.2.0"));
    }
}
