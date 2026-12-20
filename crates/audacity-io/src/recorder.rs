//! Real-time hardware audio recording engine backed by `cpal` (CoreAudio / WASAPI / ALSA).

use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Arc, Mutex,
};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use crate::meter::{measure_peak_rms, MeterReading};

/// Lists available audio input (microphone / interface) device names on the host system.
pub fn list_input_devices() -> Vec<String> {
    let host = cpal::default_host();
    host.input_devices()
        .map(|devs| devs.filter_map(|d| d.name().ok()).collect())
        .unwrap_or_default()
}

/// Thread-safe real-time audio recorder capturing from the selected or default input device.
pub struct AudioRecorder {
    channels: Arc<Mutex<Vec<Vec<f32>>>>,
    sample_rate: Arc<AtomicUsize>,
    recording: Arc<AtomicBool>,
    live_meter: Arc<Mutex<(MeterReading, MeterReading)>>,
    device_name: Option<String>,
    stream: Option<cpal::Stream>,
}

impl Default for AudioRecorder {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioRecorder {
    pub fn new() -> Self {
        Self {
            channels: Arc::new(Mutex::new(Vec::new())),
            sample_rate: Arc::new(AtomicUsize::new(44_100)),
            recording: Arc::new(AtomicBool::new(false)),
            live_meter: Arc::new(Mutex::new((measure_peak_rms(&[]), measure_peak_rms(&[])))),
            device_name: None,
            stream: None,
        }
    }

    pub fn set_input_device(&mut self, name: Option<String>) {
        self.device_name = name;
    }

    pub fn input_device_name(&self) -> Option<&str> {
        self.device_name.as_deref()
    }

    /// Returns a snapshot of channel 0 samples for live growing waveform preview while recording.
    pub fn live_preview_samples(&self) -> Vec<f32> {
        self.channels
            .lock()
            .ok()
            .and_then(|g| g.first().cloned())
            .unwrap_or_default()
    }

    pub fn is_recording(&self) -> bool {
        self.recording.load(Ordering::Relaxed)
    }

    pub fn sample_rate(&self) -> f64 {
        self.sample_rate.load(Ordering::Relaxed).max(1) as f64
    }

    /// Returns live `(left, right)` input VU meter readings while recording.
    pub fn live_meters(&self) -> (MeterReading, MeterReading) {
        self.live_meter
            .lock()
            .map(|g| *g)
            .unwrap_or_else(|_| (measure_peak_rms(&[]), measure_peak_rms(&[])))
    }

    /// Returns total recorded duration in seconds so far.
    pub fn recorded_seconds(&self) -> f64 {
        let frames = self
            .channels
            .lock()
            .ok()
            .and_then(|g| g.first().map(Vec::len))
            .unwrap_or(0);
        (frames as f64) / self.sample_rate()
    }

    /// Starts capturing live audio from the selected (or default) input device.
    pub fn start(&mut self) -> Result<f64, String> {
        let host = cpal::default_host();
        let device = if let Some(ref target) = self.device_name {
            host.input_devices()
                .ok()
                .and_then(|mut devs| devs.find(|d| d.name().ok().as_deref() == Some(target)))
                .or_else(|| host.default_input_device())
        } else {
            host.default_input_device()
        }
        .ok_or_else(|| "no audio input device found".to_owned())?;
        let config = device
            .default_input_config()
            .map_err(|e| format!("input config error: {e}"))?;

        let sr = config.sample_rate().0;
        let num_ch = (config.channels() as usize).clamp(1, 2);
        self.sample_rate.store(sr as usize, Ordering::Relaxed);
        if let Ok(mut guard) = self.channels.lock() {
            *guard = vec![Vec::new(); num_ch];
        }
        self.recording.store(true, Ordering::Relaxed);

        let ch_buf = Arc::clone(&self.channels);
        let rec_flag = Arc::clone(&self.recording);
        let meter_arc = Arc::clone(&self.live_meter);
        let dev_ch = config.channels() as usize;

        let push_interleaved = move |samples: &[f32]| {
            if !rec_flag.load(Ordering::Relaxed) || dev_ch == 0 {
                return;
            }
            let mut l_chunk = Vec::with_capacity(samples.len() / dev_ch);
            let mut r_chunk = Vec::with_capacity(samples.len() / dev_ch);
            for frame in samples.chunks(dev_ch) {
                let l = frame[0];
                let r = if dev_ch >= 2 { frame[1] } else { l };
                l_chunk.push(l);
                r_chunk.push(r);
            }
            if let Ok(mut m) = meter_arc.lock() {
                *m = (measure_peak_rms(&l_chunk), measure_peak_rms(&r_chunk));
            }
            if let Ok(mut guard) = ch_buf.lock() {
                if !guard.is_empty() {
                    guard[0].extend_from_slice(&l_chunk);
                }
                if guard.len() >= 2 {
                    guard[1].extend_from_slice(&r_chunk);
                }
            }
        };

        let err_fn = |err| eprintln!("audio input stream error: {err}");

        let stream = match config.sample_format() {
            cpal::SampleFormat::F32 => {
                let cb = push_interleaved;
                device.build_input_stream(
                    &config.into(),
                    move |data: &[f32], _: &cpal::InputCallbackInfo| cb(data),
                    err_fn,
                    None,
                )
            }
            cpal::SampleFormat::I16 => {
                let cb = push_interleaved;
                device.build_input_stream(
                    &config.into(),
                    move |data: &[i16], _: &cpal::InputCallbackInfo| {
                        let f: Vec<f32> = data.iter().map(|&s| f32::from(s) / 32768.0).collect();
                        cb(&f);
                    },
                    err_fn,
                    None,
                )
            }
            cpal::SampleFormat::U16 => {
                let cb = push_interleaved;
                device.build_input_stream(
                    &config.into(),
                    move |data: &[u16], _: &cpal::InputCallbackInfo| {
                        let f: Vec<f32> = data
                            .iter()
                            .map(|&s| (f32::from(s) - 32768.0) / 32768.0)
                            .collect();
                        cb(&f);
                    },
                    err_fn,
                    None,
                )
            }
            other => {
                self.recording.store(false, Ordering::Relaxed);
                return Err(format!("unsupported input sample format: {other:?}"));
            }
        }
        .map_err(|e| format!("failed to build input stream: {e}"))?;

        stream
            .play()
            .map_err(|e| format!("failed to start audio recording: {e}"))?;
        self.stream = Some(stream);
        Ok(f64::from(sr))
    }

    /// Stops recording and returns `(channels, sample_rate)` if any frames were captured.
    pub fn stop(&mut self) -> Option<(Vec<Vec<f32>>, f64)> {
        self.recording.store(false, Ordering::Relaxed);
        self.stream = None;
        let sr = self.sample_rate();
        let data = self
            .channels
            .lock()
            .ok()
            .map(|mut g| std::mem::take(&mut *g))?;
        if data.first().map_or(0, Vec::len) == 0 {
            return None;
        }
        Some((data, sr))
    }
}
