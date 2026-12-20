//! Real-time hardware audio playback engine backed by `cpal` (CoreAudio / WASAPI / ALSA).

use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Arc, Mutex,
};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use crate::meter::{measure_peak_rms, MeterReading};

/// Lists available audio output device names on the host system.
pub fn list_output_devices() -> Vec<String> {
    let host = cpal::default_host();
    host.output_devices()
        .map(|devs| devs.filter_map(|d| d.name().ok()).collect())
        .unwrap_or_default()
}

/// Thread-safe real-time stereo audio player with selection-bounded playback, live VU meters,
/// device selection, pause & loop support.
pub struct AudioPlayer {
    buffer: Arc<Mutex<(Vec<f32>, Vec<f32>)>>,
    sample_rate: Arc<AtomicUsize>,
    playhead: Arc<AtomicUsize>,
    range_start: Arc<AtomicUsize>,
    range_end: Arc<AtomicUsize>,
    playing: Arc<AtomicBool>,
    looping: Arc<AtomicBool>,
    live_meter: Arc<Mutex<(MeterReading, MeterReading)>>,
    device_name: Option<String>,
    stream: Option<cpal::Stream>,
}

impl Default for AudioPlayer {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioPlayer {
    pub fn new() -> Self {
        Self {
            buffer: Arc::new(Mutex::new((Vec::new(), Vec::new()))),
            sample_rate: Arc::new(AtomicUsize::new(48_000)),
            playhead: Arc::new(AtomicUsize::new(0)),
            range_start: Arc::new(AtomicUsize::new(0)),
            range_end: Arc::new(AtomicUsize::new(0)),
            playing: Arc::new(AtomicBool::new(false)),
            looping: Arc::new(AtomicBool::new(false)),
            live_meter: Arc::new(Mutex::new((measure_peak_rms(&[]), measure_peak_rms(&[])))),
            device_name: None,
            stream: None,
        }
    }

    pub fn set_output_device(&mut self, name: Option<String>) {
        self.device_name = name;
        self.stop();
    }

    pub fn output_device_name(&self) -> Option<&str> {
        self.device_name.as_deref()
    }

    /// Returns live `(left, right)` playback VU meter readings while playing.
    pub fn live_meters(&self) -> (MeterReading, MeterReading) {
        if !self.is_playing() {
            return (measure_peak_rms(&[]), measure_peak_rms(&[]));
        }
        self.live_meter
            .lock()
            .map(|g| *g)
            .unwrap_or_else(|_| (measure_peak_rms(&[]), measure_peak_rms(&[])))
    }

    pub fn load_stereo(&mut self, left: Vec<f32>, right: Vec<f32>, sample_rate: u32) {
        if let Ok(mut guard) = self.buffer.lock() {
            *guard = (left, right);
        }
        self.sample_rate
            .store(sample_rate as usize, Ordering::Relaxed);
    }

    pub fn is_playing(&self) -> bool {
        self.playing.load(Ordering::Relaxed)
    }

    pub fn set_looping(&self, looping: bool) {
        self.looping.store(looping, Ordering::Relaxed);
    }

    pub fn playhead_seconds(&self) -> f64 {
        let sr = self.sample_rate.load(Ordering::Relaxed).max(1) as f64;
        (self.playhead.load(Ordering::Relaxed) as f64) / sr
    }

    pub fn seek_seconds(&self, seconds: f64) {
        let sr = self.sample_rate.load(Ordering::Relaxed).max(1) as f64;
        let frame = (seconds.max(0.0) * sr).round() as usize;
        self.playhead.store(frame, Ordering::Relaxed);
    }

    /// Configures the active playback bounds `[start_sec, end_sec]` (`None` = play to end)
    /// and positions the playhead at `start_sec`.
    pub fn set_play_range(&self, start_sec: f64, end_sec: Option<f64>) {
        let sr = self.sample_rate.load(Ordering::Relaxed).max(1) as f64;
        let s0 = (start_sec.max(0.0) * sr).round() as usize;
        let s1 = end_sec
            .map(|e| (e.max(start_sec.max(0.0)) * sr).round() as usize)
            .unwrap_or(0);
        self.range_start.store(s0, Ordering::Relaxed);
        self.range_end.store(s1, Ordering::Relaxed);
        self.playhead.store(s0, Ordering::Relaxed);
    }

    pub fn stop(&mut self) {
        self.playing.store(false, Ordering::Relaxed);
        self.stream = None;
        let r_start = self.range_start.load(Ordering::Relaxed);
        self.playhead.store(r_start, Ordering::Relaxed);
    }

    pub fn pause(&mut self) {
        self.playing.store(false, Ordering::Relaxed);
    }

    /// Plays only the specified time range `[start_sec, end_sec]` (or from `start_sec` to end if `None`).
    pub fn play_range(&mut self, start_sec: f64, end_sec: Option<f64>) -> Result<(), String> {
        self.set_play_range(start_sec, end_sec);
        self.play()
    }

    pub fn play(&mut self) -> Result<(), String> {
        self.playing.store(true, Ordering::Relaxed);
        if self.stream.is_some() {
            return Ok(());
        }

        let host = cpal::default_host();
        let device = if let Some(ref target) = self.device_name {
            host.output_devices()
                .ok()
                .and_then(|mut devs| devs.find(|d| d.name().ok().as_deref() == Some(target)))
                .or_else(|| host.default_output_device())
        } else {
            host.default_output_device()
        }
        .ok_or_else(|| "no audio output device found".to_owned())?;
        let config = device
            .default_output_config()
            .map_err(|e| format!("output config error: {e}"))?;
        let channels = config.channels() as usize;
        let dev_rate = config.sample_rate().0 as f64;

        let buf = Arc::clone(&self.buffer);
        let sr_atom = Arc::clone(&self.sample_rate);
        let head = Arc::clone(&self.playhead);
        let r_start_atom = Arc::clone(&self.range_start);
        let r_end_atom = Arc::clone(&self.range_end);
        let playing = Arc::clone(&self.playing);
        let looping = Arc::clone(&self.looping);
        let meter_arc = Arc::clone(&self.live_meter);

        let stream = device
            .build_output_stream(
                &config.into(),
                move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    if !playing.load(Ordering::Relaxed) {
                        data.fill(0.0);
                        if let Ok(mut m) = meter_arc.lock() {
                            *m = (measure_peak_rms(&[]), measure_peak_rms(&[]));
                        }
                        return;
                    }
                    let Ok(guard) = buf.lock() else {
                        data.fill(0.0);
                        return;
                    };
                    let (ref left, ref right) = *guard;
                    let total = left.len().min(right.len());
                    if total == 0 {
                        data.fill(0.0);
                        playing.store(false, Ordering::Relaxed);
                        return;
                    }
                    let src_rate = sr_atom.load(Ordering::Relaxed).max(1) as f64;
                    let step = src_rate / dev_rate;
                    let r_start = r_start_atom.load(Ordering::Relaxed).min(total);
                    let r_end_raw = r_end_atom.load(Ordering::Relaxed);
                    let limit = if r_end_raw > r_start {
                        r_end_raw.min(total)
                    } else {
                        total
                    };
                    let mut pos_f = head.load(Ordering::Relaxed) as f64;
                    if (pos_f as usize) >= limit {
                        pos_f = r_start as f64;
                    }

                    let mut l_peak = 0.0_f32;
                    let mut r_peak = 0.0_f32;
                    let mut l_sq = 0.0_f64;
                    let mut r_sq = 0.0_f64;
                    let mut n_out = 0_usize;

                    for frame in data.chunks_mut(channels) {
                        if !playing.load(Ordering::Relaxed) {
                            frame.fill(0.0);
                            continue;
                        }
                        let idx = pos_f as usize;
                        if idx >= limit {
                            if looping.load(Ordering::Relaxed) && limit > r_start {
                                pos_f = r_start as f64;
                            } else {
                                frame.fill(0.0);
                                playing.store(false, Ordering::Relaxed);
                                pos_f = r_start as f64;
                                continue;
                            }
                        }
                        let i = (pos_f as usize).min(total - 1);
                        let l = left[i];
                        let r = right[i];
                        l_peak = l_peak.max(l.abs());
                        r_peak = r_peak.max(r.abs());
                        l_sq += f64::from(l) * f64::from(l);
                        r_sq += f64::from(r) * f64::from(r);
                        n_out += 1;
                        if channels >= 2 {
                            frame[0] = l;
                            frame[1] = r;
                            for extra in frame.iter_mut().skip(2) {
                                *extra = 0.0;
                            }
                        } else if channels == 1 {
                            frame[0] = 0.5 * (l + r);
                        }
                        pos_f += step;
                    }
                    head.store(pos_f as usize, Ordering::Relaxed);

                    if let Ok(mut m) = meter_arc.lock() {
                        if n_out > 0 {
                            let l_rms = (l_sq / (n_out as f64)).sqrt() as f32;
                            let r_rms = (r_sq / (n_out as f64)).sqrt() as f32;
                            let to_db = |v: f32| {
                                if v > 1e-12 {
                                    20.0 * f64::from(v).log10()
                                } else {
                                    -120.0
                                }
                            };
                            *m = (
                                MeterReading {
                                    peak: l_peak,
                                    rms: l_rms,
                                    peak_db: to_db(l_peak),
                                    rms_db: to_db(l_rms),
                                },
                                MeterReading {
                                    peak: r_peak,
                                    rms: r_rms,
                                    peak_db: to_db(r_peak),
                                    rms_db: to_db(r_rms),
                                },
                            );
                        } else {
                            *m = (measure_peak_rms(&[]), measure_peak_rms(&[]));
                        }
                    }
                },
                |err| eprintln!("audio output stream error: {err}"),
                None,
            )
            .map_err(|e| format!("failed to build output stream: {e}"))?;

        stream
            .play()
            .map_err(|e| format!("failed to start audio playback: {e}"))?;
        self.stream = Some(stream);
        Ok(())
    }
}
