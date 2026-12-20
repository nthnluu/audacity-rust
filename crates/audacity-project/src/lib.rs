//! # audacity-project
//!
//! Lossless Audacity 3.7.9 `.aup3` SQLite database I/O, `SqliteSampleBlock` multi-scale
//! summary calculation, `ProjectSerializer` binary XML encoding/decoding, and `UndoManager`.

pub mod aup3;
pub mod binary_xml;
pub mod sample_block;
pub mod undo;

pub use aup3::{Aup3Database, AUDACITY_APPLICATION_ID, AUDACITY_PAGE_SIZE, AUDACITY_USER_VERSION};
pub use binary_xml::{decode_binary_xml, BinaryXmlEncoder, BinaryXmlEvent};
pub use sample_block::{calc_summary, decode_sample_blob, f32_slice_to_le_bytes, BlockSummary};
pub use undo::{UndoEntry, UndoManager};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aup3_sqlite_round_trip() {
        let db = Aup3Database::create_in_memory().expect("create in-memory .aup3");
        let audio: Vec<f32> = (0..1024).map(|i| ((i as f32) * 0.05).sin()).collect();
        let bid = db.insert_f32_block(&audio).expect("insert sample block");
        let loaded = db.read_block_as_f32(bid).expect("read sample block");
        assert_eq!(audio, loaded);

        let mut enc = BinaryXmlEncoder::new();
        enc.start_tag("project");
        enc.attr_str("version", "1.3.0");
        enc.attr_f64("rate", 48_000.0, -1);
        enc.end_tag("project");
        let (dict, doc) = enc.finish();
        db.write_project_doc(&dict, &doc)
            .expect("write project doc");
        let (d2, doc2) = db.read_project_doc().expect("read project doc");
        let events = decode_binary_xml(&d2, &doc2).expect("decode binary xml");
        assert_eq!(events.len(), 4);
        assert_eq!(events[0], BinaryXmlEvent::StartTag("project".into()));
    }

    #[test]
    fn undo_manager_consolidate_and_branch() {
        let mut um = UndoManager::new();
        um.push_state(1, "Init", "Init", false);
        um.mark_saved();
        assert!(!um.has_unsaved_changes());

        um.push_state(2, "Move", "Move", true);
        um.push_state(3, "Move", "Move", true);
        assert_eq!(um.num_states(), 2);
        assert_eq!(um.current_state(), Some(&3));
        assert!(um.has_unsaved_changes());

        assert_eq!(um.undo(), Some(&1));
        assert!(!um.has_unsaved_changes());
        assert_eq!(um.redo(), Some(&3));
    }
}
