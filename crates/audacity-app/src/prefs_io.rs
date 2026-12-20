//! Persistent user preferences (`audacity-rs.cfg`) saved across application restarts.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

/// Persistent user configuration loaded at startup and saved on change.
#[derive(Debug, Clone)]
pub struct SavedPrefs {
    pub light_theme: bool,
    pub sample_rate: f64,
    pub preview_length_sec: f64,
    pub short_seek_sec: f64,
    pub show_clipping: bool,
    pub show_rms: bool,
    pub beats_ruler: bool,
    pub output_device: Option<String>,
    pub input_device: Option<String>,
}

impl Default for SavedPrefs {
    fn default() -> Self {
        Self {
            light_theme: true,
            sample_rate: 44_100.0,
            preview_length_sec: 6.0,
            short_seek_sec: 1.0,
            show_clipping: false,
            show_rms: true,
            beats_ruler: false,
            output_device: None,
            input_device: None,
        }
    }
}

fn config_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(
        PathBuf::from(home)
            .join(".config")
            .join("audacity-rs")
            .join("audacity-rs.cfg"),
    )
}

impl SavedPrefs {
    pub fn load() -> Self {
        let mut prefs = Self::default();
        let Some(path) = config_path() else {
            return prefs;
        };
        let Ok(text) = fs::read_to_string(path) else {
            return prefs;
        };
        let mut map = BTreeMap::new();
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('[') {
                continue;
            }
            if let Some((k, v)) = trimmed.split_once('=') {
                map.insert(k.trim().to_owned(), v.trim().to_owned());
            }
        }
        if let Some(v) = map.get("Theme") {
            prefs.light_theme = v != "dark";
        }
        if let Some(v) = map
            .get("DefaultSampleRate")
            .and_then(|s| s.parse::<f64>().ok())
        {
            prefs.sample_rate = v.clamp(8_000.0, 384_000.0);
        }
        if let Some(v) = map
            .get("EffectsPreviewLen")
            .and_then(|s| s.parse::<f64>().ok())
        {
            prefs.preview_length_sec = v.clamp(0.5, 30.0);
        }
        if let Some(v) = map.get("ShortSeekSec").and_then(|s| s.parse::<f64>().ok()) {
            prefs.short_seek_sec = v.clamp(0.1, 10.0);
        }
        if let Some(v) = map.get("ShowClipping") {
            prefs.show_clipping = v == "1" || v.eq_ignore_ascii_case("true");
        }
        if let Some(v) = map.get("ShowRMS") {
            prefs.show_rms = v == "1" || v.eq_ignore_ascii_case("true");
        }
        if let Some(v) = map.get("BeatsRuler") {
            prefs.beats_ruler = v == "1" || v.eq_ignore_ascii_case("true");
        }
        if let Some(v) = map.get("PlaybackDevice") {
            if !v.is_empty() {
                prefs.output_device = Some(v.clone());
            }
        }
        if let Some(v) = map.get("RecordingDevice") {
            if !v.is_empty() {
                prefs.input_device = Some(v.clone());
            }
        }
        prefs
    }

    pub fn save(&self) {
        let Some(path) = config_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let body = format!(
            "[GUI]\nTheme={}\nShowClipping={}\nShowRMS={}\nBeatsRuler={}\n\n\
             [AudioIO]\nDefaultSampleRate={}\nEffectsPreviewLen={}\nShortSeekSec={}\n\
             PlaybackDevice={}\nRecordingDevice={}\n",
            if self.light_theme { "light" } else { "dark" },
            if self.show_clipping { 1 } else { 0 },
            if self.show_rms { 1 } else { 0 },
            if self.beats_ruler { 1 } else { 0 },
            self.sample_rate as u32,
            self.preview_length_sec,
            self.short_seek_sec,
            self.output_device.as_deref().unwrap_or(""),
            self.input_device.as_deref().unwrap_or(""),
        );
        let _ = fs::write(path, body);
    }
}
