//! Timeline horizontal pixel-to-time geometry and zoom clamping.
//!
//! Ported from `libraries/lib-screen-geometry/ZoomInfo.cpp`.

pub const BORDER_THICKNESS: i32 = 1;
pub const SHADOW_THICKNESS: i32 = 0;
pub const LEFT_INSET: i32 = 4;
pub const RIGHT_INSET: i32 = LEFT_INSET;
pub const LEFT_MARGIN: i32 = LEFT_INSET + BORDER_THICKNESS;
pub const RIGHT_MARGIN: i32 = RIGHT_INSET + SHADOW_THICKNESS + BORDER_THICKNESS;
pub const TRACK_INFO_WIDTH: i32 = 155 - LEFT_MARGIN;

pub const MAX_ZOOM: f64 = 6_000_000.0;
pub const MIN_ZOOM: f64 = 0.001;

/// Horizontal timeline viewport state matching Audacity's `ZoomInfo`.
#[derive(Debug, Clone)]
pub struct ZoomInfo {
    /// Leftmost visible timeline position in seconds.
    pub hpos: f64,
    /// Pixels per second.
    zoom: f64,
    pub width: i32,
    pub vruler_width: i32,
}

impl ZoomInfo {
    pub fn new(start: f64, pixels_per_second: f64) -> Self {
        Self {
            hpos: start,
            zoom: pixels_per_second,
            width: 0,
            vruler_width: 36,
        }
    }

    pub const fn default_zoom() -> f64 {
        44_100.0 / 512.0
    }

    pub const fn max_zoom() -> f64 {
        MAX_ZOOM
    }

    pub const fn min_zoom() -> f64 {
        MIN_ZOOM
    }

    #[inline]
    pub fn zoom(&self) -> f64 {
        self.zoom
    }

    pub fn set_zoom(&mut self, pixels_per_second: f64) {
        self.zoom = pixels_per_second.clamp(MIN_ZOOM, MAX_ZOOM);
    }

    pub fn zoom_by(&mut self, multiplier: f64) {
        self.set_zoom(self.zoom * multiplier);
    }

    pub fn zoom_in_available(&self) -> bool {
        self.zoom < MAX_ZOOM
    }

    pub fn zoom_out_available(&self) -> bool {
        self.zoom > MIN_ZOOM
    }

    /// Converts a screen X coordinate (`position`) to project time in seconds.
    #[inline]
    pub fn position_to_time(&self, position: i64, origin: i64) -> f64 {
        self.hpos + ((position - origin) as f64) / self.zoom
    }

    /// Converts a project time in seconds to a screen X coordinate with `i64` saturation.
    #[inline]
    pub fn time_to_position(&self, project_time: f64, origin: i64) -> i64 {
        let t = 0.5 + self.zoom * (project_time - self.hpos) + (origin as f64);
        if t < (i64::MIN as f64) {
            return i64::MIN;
        }
        if t >= (i64::MAX as f64) {
            return i64::MAX;
        }
        t.floor() as i64
    }

    #[inline]
    pub fn time_range_to_pixel_width(&self, time_range: f64) -> f64 {
        time_range * self.zoom
    }

    #[inline]
    pub fn absolute_offset(&self, offset: f64) -> f64 {
        (0.5 + self.hpos * self.zoom + offset).floor()
    }

    pub const fn vruler_offset(&self) -> i32 {
        TRACK_INFO_WIDTH + LEFT_MARGIN
    }

    pub const fn left_offset(&self) -> i32 {
        self.vruler_offset() + self.vruler_width + 1
    }

    pub fn tracks_usable_width(&self) -> i32 {
        (self.width - (self.left_offset() + RIGHT_MARGIN)).max(0)
    }

    pub fn screen_end_time(&self) -> f64 {
        self.position_to_time(i64::from(self.tracks_usable_width()), 0)
    }
}
