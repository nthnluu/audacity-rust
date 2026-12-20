//! Real-time hardware audio playback engine backed by `cpal` (CoreAudio / WASAPI / ALSA).

use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Arc, Mutex,
};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

/// Thread-safe real-time stereo audio player with live playhead position & pause/loop support.
pub struct AudioPlayer {
    buffer: Arc<Mutex<(Vec<f32>, Vec<f32>)>>,
    sample_rate: Arc<AtomicUsize>,
    playhead: Arc<AtomicUsize>,
    playing: Arc<AtomicBool>,
    looping: Arc<AtomicBool>,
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
            playing: Arc::new(AtomicBool::new(false)),
            looping: Arc::new(AtomicBool::new(false)),
            stream: None,
        }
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

    pub fn stop(&mut self) {
        self.playing.store(false, Ordering::Relaxed);
        self.stream = None;
        self.playhead.store(0, Ordering::Relaxed);
    }

    pub fn pause(&mut self) {
        self.playing.store(false, Ordering::Relaxed);
    }

    pub fn play(&mut self) -> Result<(), String> {
        self.playing.store(true, Ordering::Relaxed);
        if self.stream.is_some() {
            return Ok(());
        }

        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| "no audio output device found".to_owned())?;
        let config = device
            .default_output_config()
            .map_err(|e| format!("output config error: {e}"))?;
        let channels = config.channels() as usize;
        let dev_rate = config.sample_rate().0 as f64;

        let buf = Arc::clone(&self.buffer);
        let sr_atom = Arc::clone(&self.sample_rate);
        let head = Arc::clone(&self.playhead);
        let playing = Arc::clone(&self.playing);
        let looping = Arc::clone(&self.looping);

        let stream = device
            .build_output_stream(
                &config.into(),
                move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    if !playing.load(Ordering::Relaxed) {
                        data.fill(0.0);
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
                        return;
                    }
                    let src_rate = sr_atom.load(Ordering::Relaxed).max(1) as f64;
                    let step = src_rate / dev_rate;
                    let mut pos_f = head.load(Ordering::Relaxed) as f64;

                    for frame in data.chunks_mut(channels) {
                        let idx = pos_f as usize;
                        if idx >= total {
                            if looping.load(Ordering::Relaxed) {
                                pos_f = 0.0;
                            } else {
                                frame.fill(0.0);
                                playing.store(false, Ordering::Relaxed);
                                continue;
                            }
                        }
                        let i = (pos_f as usize).min(total - 1);
                        let l = left[i];
                        let r = right[i];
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
