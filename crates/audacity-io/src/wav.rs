//! Canonical RIFF/WAVE PCM encoder & decoder (16-bit, 24-bit, 32-bit IEEE float).

use std::fs;
use std::path::Path;

use audacity_tracks::WaveTrack;

/// Output PCM bit depth for WAV export.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WavFormat {
    Pcm16,
    Pcm24,
    Float32,
}

/// Encodes channel-planar `f32` audio into a canonical 44-byte-header RIFF/WAVE byte buffer.
pub fn encode_wav(channels: &[Vec<f32>], sample_rate: u32, format: WavFormat) -> Vec<u8> {
    let num_ch = channels.len() as u16;
    let num_frames = channels.first().map_or(0, Vec::len);
    let audio_fmt: u16 = match format {
        WavFormat::Float32 => 3,
        WavFormat::Pcm16 | WavFormat::Pcm24 => 1,
    };
    let bits: u16 = match format {
        WavFormat::Pcm16 => 16,
        WavFormat::Pcm24 => 24,
        WavFormat::Float32 => 32,
    };
    let block_align = num_ch * (bits / 8);
    let byte_rate = sample_rate * u32::from(block_align);
    let data_bytes = (num_frames * usize::from(block_align)) as u32;

    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16_u32.to_le_bytes());
    out.extend_from_slice(&audio_fmt.to_le_bytes());
    out.extend_from_slice(&num_ch.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());

    for frame in 0..num_frames {
        for ch in channels {
            let s = ch[frame];
            match format {
                WavFormat::Float32 => out.extend_from_slice(&s.to_le_bytes()),
                WavFormat::Pcm16 => {
                    let cl = s.clamp(-1.0, 1.0);
                    let v = (cl * 32_768.0_f32).round_ties_even() as i32;
                    let clamped = v.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
                    out.extend_from_slice(&clamped.to_le_bytes());
                }
                WavFormat::Pcm24 => {
                    let cl = s.clamp(-1.0, 1.0);
                    let v = (cl * 8_388_608.0_f32).round_ties_even() as i32;
                    let iv = v.clamp(-8_388_608, 8_388_607);
                    let b = iv.to_le_bytes();
                    out.extend_from_slice(&b[..3]);
                }
            }
        }
    }
    out
}

/// Writes channel-planar `f32` audio to a `.wav` file on disk.
pub fn export_wav_file<P: AsRef<Path>>(
    path: P,
    channels: &[Vec<f32>],
    sample_rate: u32,
    format: WavFormat,
) -> std::io::Result<()> {
    let bytes = encode_wav(channels, sample_rate, format);
    fs::write(path, bytes)
}

/// Imports any audio file supported by Symphonia (WAV, FLAC, MP3, OGG/Vorbis, AIFF, AAC/M4A)
/// into a `WaveTrack`.
pub fn import_audio_file<P: AsRef<Path>>(path: P) -> Result<WaveTrack, String> {
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::codecs::DecoderOptions;
    use symphonia::core::errors::Error as SymError;
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;

    let path_ref = path.as_ref();
    let file = fs::File::open(path_ref).map_err(|e| format!("open failed: {e}"))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());

    let mut hint = Hint::new();
    if let Some(ext) = path_ref.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| format!("probe failed: {e}"))?;

    let mut format = probed.format;
    let track = format
        .default_track()
        .ok_or_else(|| "no audio track found".to_owned())?;
    let track_id = track.id;
    let sample_rate = f64::from(track.codec_params.sample_rate.unwrap_or(44_100));
    let mut num_channels = track.codec_params.channels.map(|c| c.count()).unwrap_or(1);

    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| format!("decoder init failed: {e}"))?;

    let mut channels: Vec<Vec<f32>> = vec![Vec::new(); num_channels];

    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymError::ResetRequired) => {
                decoder.reset();
                continue;
            }
            Err(e) => return Err(format!("packet read failed: {e}")),
        };
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(SymError::DecodeError(_)) => continue,
            Err(e) => return Err(format!("decode failed: {e}")),
        };
        let spec = *decoded.spec();
        if spec.channels.count() != num_channels {
            num_channels = spec.channels.count();
            channels.resize(num_channels, Vec::new());
        }
        let mut sbuf = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
        sbuf.copy_interleaved_ref(decoded);
        for frame in sbuf.samples().chunks_exact(num_channels) {
            for (ch, &sample) in frame.iter().enumerate() {
                channels[ch].push(sample);
            }
        }
    }

    let name = path_ref
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Imported Audio");
    Ok(WaveTrack::from_channels(name, sample_rate, channels))
}
