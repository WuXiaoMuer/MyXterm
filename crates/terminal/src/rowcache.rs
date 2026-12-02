//! What a renderer built for each visible row (shaped text, background rectangles), kept while the row's content
//! version ([`SnapshotLine::version`]) is unchanged, so an unchanged row costs no text building, shaping or
//! highlighting (F-PERF-1 step 3). One slot per visible row; nothing grows with time.
//!
//! Generic so the cache-hit path can be checked headless with a counting allocator (`tests/frame_alloc.rs`); the
//! desktop renderer stores GPUI shaped lines in it.

use crate::SnapshotLine;

/// Per-row cache, keyed by row version and by a frame-wide `K` (everything else the value depends on: font, size,
/// colours, highlighting). A different `K` drops every row. One cache per [`crate::Snapshot`]: versions mean "same
/// content" only within one snapshot.
#[derive(Debug)]
pub struct RowCache<K, T> {
    key: Option<K>,
    slots: Vec<Option<(u64, T)>>,
    built: usize,
}

impl<K, T> Default for RowCache<K, T> {
    fn default() -> Self {
        RowCache {
            key: None,
            slots: Vec::new(),
            built: 0,
        }
    }
}

impl<K: PartialEq + Clone, T> RowCache<K, T> {
    /// Starts a frame of `rows` visible rows drawn with `key`.
    pub fn begin(&mut self, key: &K, rows: usize) {
        if self.key.as_ref() != Some(key) {
            self.slots.clear();
            match &mut self.key {
                Some(k) => k.clone_from(key),
                None => self.key = Some(key.clone()),
            }
        }
        self.slots.resize_with(rows, || None);
    }

    /// What was built for visible row `row` showing `line`: the kept value if the row's version is unchanged,
    /// otherwise `make(line)` (stored for the next frames). `None` for a row outside the frame. Lines that were never
    /// versioned (`version` 0, from [`crate::Session::snapshot`]) are built every time.
    pub fn row(
        &mut self,
        row: usize,
        line: &SnapshotLine,
        make: impl FnOnce(&SnapshotLine) -> T,
    ) -> Option<&T> {
        let slot = self.slots.get_mut(row)?;
        let fresh = matches!(slot, Some((v, _)) if *v == line.version && line.version != 0);
        if !fresh {
            *slot = Some((line.version, make(line)));
            self.built += 1;
        }
        slot.as_ref().map(|(_, t)| t)
    }

    /// Rows built (cache misses) since the last call.
    pub fn take_built(&mut self) -> usize {
        std::mem::take(&mut self.built)
    }

    /// Drops everything and gives the memory back (a tab that is no longer shown).
    pub fn release(&mut self) {
        self.slots = Vec::new();
        self.key = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, version: u64) -> SnapshotLine {
        SnapshotLine {
            text: text.into(),
            version,
            ..SnapshotLine::default()
        }
    }

    #[test]
    fn a_row_is_rebuilt_only_when_its_version_or_the_frame_key_changes() {
        let mut c: RowCache<u32, String> = RowCache::default();
        c.begin(&1, 2);
        let a = line("a", 5);
        assert_eq!(c.row(0, &a, |l| l.text.clone()).unwrap(), "a");
        assert_eq!(c.row(0, &a, |_| "rebuilt".into()).unwrap(), "a");
        assert_eq!(c.take_built(), 1);
        // New version → rebuilt.
        let a2 = line("a2", 6);
        assert_eq!(c.row(0, &a2, |l| l.text.clone()).unwrap(), "a2");
        // Another key (font, colours) → everything rebuilt.
        c.begin(&2, 2);
        assert_eq!(c.row(0, &a2, |_| "new key".into()).unwrap(), "new key");
        // Outside the frame.
        assert!(c.row(2, &a2, |_| String::new()).is_none());
        // Unversioned lines are never kept.
        let raw = line("raw", 0);
        c.row(1, &raw, |_| "x".into());
        assert_eq!(c.row(1, &raw, |_| "y".into()).unwrap(), "y");
        c.release();
        c.begin(&2, 1);
        assert_eq!(
            c.row(0, &a2, |_| "after release".into()).unwrap(),
            "after release"
        );
    }
}
