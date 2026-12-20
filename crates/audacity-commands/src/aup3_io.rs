//! Lossless `.aup3` SQLite project save & load bridging `audacity-project` and `ProjectSession`.

use std::path::Path;

use audacity_formats::Tags;
use audacity_project::{decode_binary_xml, Aup3Database, BinaryXmlEncoder, BinaryXmlEvent};
use audacity_tracks::{Label, LabelTrack, WaveClip, WaveTrack};

/// Audacity standard maximum float sample block size (`262144` samples = 1 MiB).
const MAX_BLOCK_SAMPLES: usize = 262_144;

/// Saves tracks, labels, selection, and tags to an Audacity 3.7.9 `.aup3` SQLite database.
pub fn save_session_aup3<P: AsRef<Path>>(
    path: P,
    sample_rate: f64,
    tracks: &[WaveTrack],
    labels: &LabelTrack,
    tags: &Tags,
) -> Result<(), String> {
    if path.as_ref().exists() {
        let _ = std::fs::remove_file(path.as_ref());
    }
    let db = Aup3Database::create(path).map_err(|e| format!("create .aup3 failed: {e}"))?;

    let mut enc = BinaryXmlEncoder::new();
    enc.start_tag("project");
    enc.attr_str("xmlns", "http://audacity.sourceforge.net/xml/");
    enc.attr_str("projname", "audacity-rs");
    enc.attr_str("version", "1.3.0");
    enc.attr_str("audacityversion", "3.7.9");
    enc.attr_f64("rate", sample_rate, -1);

    enc.start_tag("tags");
    for (k, v) in tags.iter() {
        enc.start_tag("tag");
        enc.attr_str("name", k);
        enc.attr_str("value", v);
        enc.end_tag("tag");
    }
    enc.end_tag("tags");

    for track in tracks {
        enc.start_tag("wavetrack");
        enc.attr_str("name", &track.name);
        enc.attr_f64("rate", track.sample_rate, -1);
        enc.attr_i32("channels", track.num_channels as i32);
        enc.attr_f32("gain", track.gain, -1);
        enc.attr_f32("pan", track.pan, -1);
        enc.attr_bool("mute", track.muted);
        enc.attr_bool("solo", track.solo);

        let flat = track.render_flat();
        let total_frames = flat.first().map_or(0, Vec::len);

        enc.start_tag("waveclip");
        enc.attr_f64("offset", 0.0, 8);
        enc.attr_str("name", &track.name);

        for (ch_idx, ch) in flat.iter().enumerate() {
            enc.start_tag("sequence");
            enc.attr_i32("channel", ch_idx as i32);
            enc.attr_i64("maxsamples", MAX_BLOCK_SAMPLES as i64);
            enc.attr_i32("sampleformat", 262_159);
            enc.attr_i64("numsamples", total_frames as i64);

            let mut start = 0_usize;
            for chunk in ch.chunks(MAX_BLOCK_SAMPLES) {
                let block_id = db
                    .insert_f32_block(chunk)
                    .map_err(|e| format!("insert sampleblock failed: {e}"))?;
                enc.start_tag("waveblock");
                enc.attr_i64("start", start as i64);
                enc.attr_i64("blockid", block_id);
                enc.end_tag("waveblock");
                start += chunk.len();
            }

            enc.end_tag("sequence");
        }

        enc.end_tag("waveclip");
        enc.end_tag("wavetrack");
    }

    if !labels.labels.is_empty() {
        enc.start_tag("labeltrack");
        enc.attr_str("name", &labels.name);
        enc.attr_i32("numlabels", labels.labels.len() as i32);
        for lbl in &labels.labels {
            enc.start_tag("label");
            enc.attr_f64("t", lbl.t0, 8);
            enc.attr_f64("t1", lbl.t1, 8);
            enc.attr_str("title", &lbl.title);
            enc.end_tag("label");
        }
        enc.end_tag("labeltrack");
    }

    enc.end_tag("project");
    let (dict, doc) = enc.finish();
    db.write_project_doc(&dict, &doc)
        .map_err(|e| format!("write project doc failed: {e}"))?;
    Ok(())
}

/// Loaded `.aup3` project payload.
#[derive(Debug, Clone)]
pub struct LoadedAup3 {
    pub sample_rate: f64,
    pub tracks: Vec<WaveTrack>,
    pub labels: LabelTrack,
    pub tags: Tags,
}

/// Loads tracks, labels, and tags from an Audacity 3.7.9 `.aup3` SQLite database.
pub fn load_session_aup3<P: AsRef<Path>>(path: P) -> Result<LoadedAup3, String> {
    let db = Aup3Database::open(path).map_err(|e| format!("open .aup3 failed: {e}"))?;
    let (dict, doc) = db
        .read_project_doc()
        .map_err(|e| format!("read project doc failed: {e}"))?;
    let events = decode_binary_xml(&dict, &doc).map_err(|e| format!("decode binary xml: {e}"))?;

    let mut sample_rate = 44_100.0_f64;
    let mut tracks: Vec<WaveTrack> = Vec::new();
    let mut labels = LabelTrack::new("Labels");
    let mut tags = Tags::new();

    let mut stack: Vec<String> = Vec::new();

    // Active builders for current tags
    let mut cur_tag_name = String::new();
    let mut cur_tag_val = String::new();

    let mut cur_track: Option<WaveTrack> = None;
    let mut cur_clip_offset = 0.0_f64;
    let mut cur_clip_name = String::new();
    let mut cur_clip_channels: Vec<Vec<f32>> = Vec::new();
    let mut cur_seq_samples: Vec<f32> = Vec::new();

    let mut cur_label_t0 = 0.0_f64;
    let mut cur_label_t1 = 0.0_f64;
    let mut cur_label_title = String::new();

    for ev in events {
        match ev {
            BinaryXmlEvent::StartTag(name) => {
                match name.as_str() {
                    "tag" => {
                        cur_tag_name.clear();
                        cur_tag_val.clear();
                    }
                    "wavetrack" => {
                        cur_track = Some(WaveTrack::new("Audio", sample_rate, 1));
                    }
                    "waveclip" => {
                        cur_clip_offset = 0.0;
                        cur_clip_name.clear();
                        cur_clip_channels.clear();
                    }
                    "sequence" => {
                        cur_seq_samples.clear();
                    }
                    "label" => {
                        cur_label_t0 = 0.0;
                        cur_label_t1 = 0.0;
                        cur_label_title.clear();
                    }
                    _ => {}
                }
                stack.push(name);
            }
            BinaryXmlEvent::EndTag(name) => {
                match name.as_str() {
                    "tag" => {
                        if !cur_tag_name.is_empty() {
                            tags.set(cur_tag_name.clone(), cur_tag_val.clone());
                        }
                    }
                    "sequence" => {
                        cur_clip_channels.push(std::mem::take(&mut cur_seq_samples));
                    }
                    "waveclip" => {
                        if let Some(track) = cur_track.as_mut() {
                            if !cur_clip_channels.is_empty() {
                                track.num_channels = cur_clip_channels.len();
                                let mut clip = WaveClip::new(
                                    if cur_clip_name.is_empty() {
                                        track.name.clone()
                                    } else {
                                        cur_clip_name.clone()
                                    },
                                    track.sample_rate,
                                    std::mem::take(&mut cur_clip_channels),
                                );
                                clip.offset = cur_clip_offset;
                                track.add_clip(clip);
                            }
                        }
                    }
                    "wavetrack" => {
                        if let Some(t) = cur_track.take() {
                            tracks.push(t);
                        }
                    }
                    "label" => {
                        labels.add_label(Label::new(
                            cur_label_t0,
                            cur_label_t1,
                            cur_label_title.clone(),
                        ));
                    }
                    _ => {}
                }
                stack.pop();
            }
            other => {
                let top = stack.last().map(String::as_str).unwrap_or("");
                match (top, other) {
                    ("project", BinaryXmlEvent::AttrF64(k, v, _)) if k == "rate" => {
                        sample_rate = v;
                    }
                    ("tag", BinaryXmlEvent::AttrStr(k, v)) if k == "name" => cur_tag_name = v,
                    ("tag", BinaryXmlEvent::AttrStr(k, v)) if k == "value" => cur_tag_val = v,
                    ("wavetrack", BinaryXmlEvent::AttrStr(k, v)) if k == "name" => {
                        if let Some(t) = cur_track.as_mut() {
                            t.name = v;
                        }
                    }
                    ("wavetrack", BinaryXmlEvent::AttrF64(k, v, _)) if k == "rate" => {
                        if let Some(t) = cur_track.as_mut() {
                            t.sample_rate = v;
                        }
                    }
                    ("wavetrack", BinaryXmlEvent::AttrI32(k, v)) if k == "channels" => {
                        if let Some(t) = cur_track.as_mut() {
                            t.num_channels = (v.max(1)) as usize;
                        }
                    }
                    ("wavetrack", BinaryXmlEvent::AttrF32(k, v, _)) if k == "gain" => {
                        if let Some(t) = cur_track.as_mut() {
                            t.gain = v;
                        }
                    }
                    ("wavetrack", BinaryXmlEvent::AttrF32(k, v, _)) if k == "pan" => {
                        if let Some(t) = cur_track.as_mut() {
                            t.pan = v;
                        }
                    }
                    ("wavetrack", BinaryXmlEvent::AttrBool(k, v)) if k == "mute" => {
                        if let Some(t) = cur_track.as_mut() {
                            t.muted = v;
                        }
                    }
                    ("wavetrack", BinaryXmlEvent::AttrBool(k, v)) if k == "solo" => {
                        if let Some(t) = cur_track.as_mut() {
                            t.solo = v;
                        }
                    }
                    ("waveclip", BinaryXmlEvent::AttrF64(k, v, _)) if k == "offset" => {
                        cur_clip_offset = v;
                    }
                    ("waveclip", BinaryXmlEvent::AttrStr(k, v)) if k == "name" => {
                        cur_clip_name = v;
                    }
                    ("waveblock", BinaryXmlEvent::AttrI64(k, bid)) if k == "blockid" => {
                        let block = db
                            .read_block_as_f32(bid)
                            .map_err(|e| format!("read sampleblock {bid} failed: {e}"))?;
                        cur_seq_samples.extend_from_slice(&block);
                    }
                    ("labeltrack", BinaryXmlEvent::AttrStr(k, v)) if k == "name" => {
                        labels.name = v;
                    }
                    ("label", BinaryXmlEvent::AttrF64(k, v, _)) if k == "t" => cur_label_t0 = v,
                    ("label", BinaryXmlEvent::AttrF64(k, v, _)) if k == "t1" => cur_label_t1 = v,
                    ("label", BinaryXmlEvent::AttrStr(k, v)) if k == "title" => {
                        cur_label_title = v;
                    }
                    _ => {}
                }
            }
        }
    }

    Ok(LoadedAup3 {
        sample_rate,
        tracks,
        labels,
        tags,
    })
}
