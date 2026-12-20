//! # audacity-geometry
//!
//! Timeline pixel/zoom geometry (`ZoomInfo`), vertical/spectral axis scaling
//! (`NumberScale`), and time-frequency selection invariants (`SelectedRegion`)—ported
//! from Audacity 3.7.9 and differentially verified against upstream C++.

pub mod number_scale;
pub mod selected_region;
pub mod zoom_info;

pub use number_scale::{NumberScale, NumberScaleType};
pub use selected_region::{SelectedRegion, UNDEFINED_FREQUENCY};
pub use zoom_info::{ZoomInfo, MAX_ZOOM, MIN_ZOOM};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_round_trip() {
        let z = ZoomInfo::new(2.0, 100.0);
        let px = z.time_to_position(4.5, 10);
        assert_eq!(px, 260);
        assert!((z.position_to_time(px, 10) - 4.5).abs() < 1e-12);
    }

    #[test]
    fn mel_and_bark_round_trip() {
        for &hz in &[50.0_f32, 440.0, 2000.0, 12000.0] {
            let mel = NumberScale::hz_to_mel(hz);
            assert!((NumberScale::mel_to_hz(mel) - hz).abs() < 0.1);
            let bark = NumberScale::hz_to_bark(hz);
            assert!((NumberScale::bark_to_hz(bark) - hz).abs() < 0.5);
        }
    }
}
