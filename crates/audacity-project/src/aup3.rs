//! Lossless `.aup3` SQLite project database reader and writer.
//!
//! Matches Audacity 3.7.9's exact SQLite schema (`project`, `autosave`, `sampleblocks`),
//! `application_id = 'AUDY'`, `user_version`, and `page_size = 65536`.

use std::path::Path;

use audacity_math::SampleFormat;
use rusqlite::{params, Connection};

use crate::sample_block::{calc_summary, decode_sample_blob, f32_slice_to_le_bytes};

/// SQLite `PRAGMA application_id` identifying an Audacity `.aup3` file (`'A','U','D','Y'`).
pub const AUDACITY_APPLICATION_ID: i32 =
    ((b'A' as i32) << 24) | ((b'U' as i32) << 16) | ((b'D' as i32) << 8) | (b'Y' as i32);

/// SQLite `PRAGMA user_version` for Audacity 3.7.9 (`PACK(3, 7, 9, 0)`).
pub const AUDACITY_USER_VERSION: i32 = (3 << 24) | (7 << 16) | (9 << 8);

/// Standard `.aup3` SQLite page size (64 KiB).
pub const AUDACITY_PAGE_SIZE: i32 = 65_536;

/// Handle to an Audacity 3.7.9 `.aup3` SQLite database.
pub struct Aup3Database {
    conn: Connection,
}

impl Aup3Database {
    /// Creates or opens an `.aup3` database on disk with Audacity's exact schema.
    pub fn create<P: AsRef<Path>>(path: P) -> rusqlite::Result<Self> {
        let conn = Connection::open(path)?;
        let db = Self { conn };
        db.init_schema()?;
        Ok(db)
    }

    /// Creates an in-memory `.aup3` database (useful for tests & temporary projects).
    pub fn create_in_memory() -> rusqlite::Result<Self> {
        let conn = Connection::open_in_memory()?;
        let db = Self { conn };
        db.init_schema()?;
        Ok(db)
    }

    /// Opens an existing `.aup3` database and verifies its `AUDY` application ID.
    pub fn open<P: AsRef<Path>>(path: P) -> rusqlite::Result<Self> {
        let conn = Connection::open(path)?;
        let app_id: i32 = conn.query_row("PRAGMA application_id;", [], |r| r.get(0))?;
        if app_id != AUDACITY_APPLICATION_ID {
            return Err(rusqlite::Error::InvalidParameterName(format!(
                "not an Audacity .aup3 file (application_id={app_id:#x}, expected {AUDACITY_APPLICATION_ID:#x})"
            )));
        }
        Ok(Self { conn })
    }

    fn init_schema(&self) -> rusqlite::Result<()> {
        self.conn.execute_batch(&format!(
            "PRAGMA page_size = {AUDACITY_PAGE_SIZE};
             PRAGMA application_id = {AUDACITY_APPLICATION_ID};
             PRAGMA user_version = {AUDACITY_USER_VERSION};
             CREATE TABLE IF NOT EXISTS project (
                 id   INTEGER PRIMARY KEY,
                 dict BLOB,
                 doc  BLOB
             );
             CREATE TABLE IF NOT EXISTS autosave (
                 id   INTEGER PRIMARY KEY,
                 dict BLOB,
                 doc  BLOB
             );
             CREATE TABLE IF NOT EXISTS sampleblocks (
                 blockid      INTEGER PRIMARY KEY AUTOINCREMENT,
                 sampleformat INTEGER,
                 summin       REAL,
                 summax       REAL,
                 sumrms       REAL,
                 summary256   BLOB,
                 summary64k   BLOB,
                 samples      BLOB
             );"
        ))
    }

    /// Inserts an immutable `f32` audio sample block and its multi-scale summaries, returning `blockid`.
    pub fn insert_f32_block(&self, samples: &[f32]) -> rusqlite::Result<i64> {
        let summary = calc_summary(samples);
        let s256 = f32_slice_to_le_bytes(&summary.summary256);
        let s64k = f32_slice_to_le_bytes(&summary.summary64k);
        let raw = f32_slice_to_le_bytes(samples);

        self.conn.execute(
            "INSERT INTO sampleblocks (sampleformat, summin, summax, sumrms, summary256, summary64k, samples)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                SampleFormat::Float as i64,
                f64::from(summary.sum_min),
                f64::from(summary.sum_max),
                f64::from(summary.sum_rms),
                s256,
                s64k,
                raw
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Reads a sample block by `blockid`, decoding Int16/Int24/Float to `Vec<f32>`.
    pub fn read_block_as_f32(&self, block_id: i64) -> rusqlite::Result<Vec<f32>> {
        let (fmt_code, blob): (u32, Vec<u8>) = self.conn.query_row(
            "SELECT sampleformat, samples FROM sampleblocks WHERE blockid = ?1",
            params![block_id],
            |row| Ok((row.get::<_, i64>(0)? as u32, row.get(1)?)),
        )?;
        let fmt = SampleFormat::from_aup3_code(fmt_code).unwrap_or(SampleFormat::Float);
        Ok(decode_sample_blob(fmt, &blob))
    }

    /// Writes the `(dict, doc)` binary XML blobs into the `project` table (`id = 1`).
    pub fn write_project_doc(&self, dict: &[u8], doc: &[u8]) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO project (id, dict, doc) VALUES (1, ?1, ?2)",
            params![dict, doc],
        )?;
        Ok(())
    }

    /// Reads `(dict, doc)` from the `project` table (`id = 1`).
    pub fn read_project_doc(&self) -> rusqlite::Result<(Vec<u8>, Vec<u8>)> {
        self.conn
            .query_row("SELECT dict, doc FROM project WHERE id = 1", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
    }

    /// Lists all `blockid`s currently stored in `sampleblocks`.
    pub fn list_block_ids(&self) -> rusqlite::Result<Vec<i64>> {
        let mut stmt = self
            .conn
            .prepare("SELECT blockid FROM sampleblocks ORDER BY blockid")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        rows.collect()
    }
}
