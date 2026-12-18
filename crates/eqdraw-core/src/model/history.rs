//! bounded snapshot undo/redo

use std::collections::VecDeque;

use super::document::Document;

/// maximum number of snapshots kept per direction.
pub const MAX_ENTRIES: usize = 200;

/// maximum estimated bytes kept per direction.
pub const MAX_BYTES: usize = 8 * 1024 * 1024;

/// snapshot undo/redo history.
#[derive(Clone, Debug)]
pub struct History {
    undo: VecDeque<(Document, usize)>,
    redo: VecDeque<(Document, usize)>,
    undo_bytes: usize,
    redo_bytes: usize,
    max_entries: usize,
    max_bytes: usize,
}

impl Default for History {
    fn default() -> Self {
        Self::new()
    }
}

impl History {
    /// creates a history with the default limits.
    #[must_use]
    pub fn new() -> Self {
        Self::with_limits(MAX_ENTRIES, MAX_BYTES)
    }

    /// creates a history with explicit limits, mainly for tests and tuning.
    #[must_use]
    pub fn with_limits(max_entries: usize, max_bytes: usize) -> Self {
        Self {
            undo: VecDeque::new(),
            redo: VecDeque::new(),
            undo_bytes: 0,
            redo_bytes: 0,
            max_entries: max_entries.max(1),
            max_bytes: max_bytes.max(1),
        }
    }

    /// records the state *before* a change and invalidates redo.
    pub fn commit(&mut self, current: &Document) {
        self.redo.clear();
        self.redo_bytes = 0;
        push(
            &mut self.undo,
            &mut self.undo_bytes,
            current,
            self.max_entries,
            self.max_bytes,
        );
    }

    /// moves `current` to the redo stack and returns the previous state.
    pub fn undo(&mut self, current: &Document) -> Option<Document> {
        let (snapshot, size) = self.undo.pop_back()?;
        self.undo_bytes = self.undo_bytes.saturating_sub(size);
        push(
            &mut self.redo,
            &mut self.redo_bytes,
            current,
            self.max_entries,
            self.max_bytes,
        );
        Some(snapshot)
    }

    /// moves `current` to the undo stack and returns the re-applied state.
    pub fn redo(&mut self, current: &Document) -> Option<Document> {
        let (snapshot, size) = self.redo.pop_back()?;
        self.redo_bytes = self.redo_bytes.saturating_sub(size);
        push(
            &mut self.undo,
            &mut self.undo_bytes,
            current,
            self.max_entries,
            self.max_bytes,
        );
        Some(snapshot)
    }

    /// returns `true` when [`History::undo`] has work to do.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// returns `true` when [`History::redo`] has work to do.
    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// number of undo snapshots.
    #[must_use]
    pub fn undo_len(&self) -> usize {
        self.undo.len()
    }

    /// number of redo snapshots.
    #[must_use]
    pub fn redo_len(&self) -> usize {
        self.redo.len()
    }

    /// estimated bytes held by undo snapshots.
    #[must_use]
    pub fn undo_bytes(&self) -> usize {
        self.undo_bytes
    }

    /// drops both stacks.
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.undo_bytes = 0;
        self.redo_bytes = 0;
    }
}

fn push(
    stack: &mut VecDeque<(Document, usize)>,
    bytes: &mut usize,
    document: &Document,
    max_entries: usize,
    max_bytes: usize,
) {
    let size = document.size_estimate();
    stack.push_back((document.clone(), size));
    *bytes = bytes.saturating_add(size);
    while stack.len() > max_entries || *bytes > max_bytes {
        let Some((_, removed)) = stack.pop_front() else {
            break;
        };
        *bytes = bytes.saturating_sub(removed);
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{History, MAX_ENTRIES};
    use crate::model::Document;

    fn document(value: i32) -> Document {
        let mut document = Document::new("test");
        document.add(format!("y=x+{value}")).expect("added");
        document
    }

    #[test]
    fn undo_and_redo_walk_the_snapshots() {
        let mut history = History::new();
        let first = document(1);
        history.commit(&first);
        let second = document(2);
        assert!(history.can_undo());
        assert!(!history.can_redo());

        let restored = history.undo(&second).expect("undo");
        assert_eq!(restored.expressions[0].source, "y=x+1");
        assert!(history.can_redo());

        let reapplied = history.redo(&restored).expect("redo");
        assert_eq!(reapplied.expressions[0].source, "y=x+2");
        assert!(history.can_undo());
        assert!(!history.can_redo());
    }

    #[test]
    fn commit_clears_redo() {
        let mut history = History::new();
        let first = document(1);
        let second = document(2);
        history.commit(&first);
        let _ = history.undo(&second);
        assert!(history.can_redo());
        history.commit(&first);
        assert!(!history.can_redo());
    }

    #[test]
    fn entry_limit_drops_the_oldest() {
        let mut history = History::new();
        for value in 0..(MAX_ENTRIES + 20) {
            history.commit(&document(value as i32));
        }
        assert_eq!(history.undo_len(), MAX_ENTRIES);
    }

    #[test]
    fn byte_limit_is_enforced() {
        let mut history = History::with_limits(100, 64 * 1024);
        for value in 0..50 {
            let mut document = document(value);
            document.title = "x".repeat(8 * 1024);
            history.commit(&document);
        }
        assert!(history.undo_bytes() <= 64 * 1024);
        assert!(history.undo_len() < 50);
    }

    #[test]
    fn an_empty_history_returns_nothing() {
        let mut history = History::new();
        assert!(history.undo(&document(1)).is_none());
        assert!(history.redo(&document(1)).is_none());
        history.clear();
    }
}
