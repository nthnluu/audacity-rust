//! Project Undo/Redo history stack matching `libraries/lib-project-history/UndoManager.cpp`.

/// One snapshot on the undo history stack.
#[derive(Debug, Clone)]
pub struct UndoEntry<T> {
    pub state: T,
    pub long_description: String,
    pub short_description: String,
}

/// Manages undo/redo snapshots, state consolidation, and unsaved-change tracking.
#[derive(Debug, Clone)]
pub struct UndoManager<T> {
    stack: Vec<UndoEntry<T>>,
    current: Option<usize>,
    saved: Option<usize>,
    last_action: String,
    may_consolidate: bool,
}

impl<T> Default for UndoManager<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> UndoManager<T> {
    pub fn new() -> Self {
        Self {
            stack: Vec::new(),
            current: None,
            saved: None,
            last_action: String::new(),
            may_consolidate: false,
        }
    }

    pub fn num_states(&self) -> usize {
        self.stack.len()
    }

    pub fn current_index(&self) -> Option<usize> {
        self.current
    }

    pub fn current_state(&self) -> Option<&T> {
        self.current
            .and_then(|idx| self.stack.get(idx))
            .map(|e| &e.state)
    }

    pub fn can_undo(&self) -> bool {
        matches!(self.current, Some(i) if i > 0)
    }

    pub fn can_redo(&self) -> bool {
        matches!(self.current, Some(i) if i + 1 < self.stack.len())
    }

    pub fn mark_saved(&mut self) {
        self.saved = self.current;
    }

    pub fn has_unsaved_changes(&self) -> bool {
        self.current != self.saved
    }

    pub fn push_state(
        &mut self,
        state: T,
        long_desc: impl Into<String>,
        short_desc: impl Into<String>,
        consolidate: bool,
    ) {
        let long_desc = long_desc.into();
        let short_desc = short_desc.into();

        if consolidate && self.may_consolidate && self.last_action == long_desc {
            if let Some(idx) = self.current {
                self.stack[idx].state = state;
                if self.saved == Some(idx) {
                    self.saved = None;
                }
                return;
            }
        }

        self.may_consolidate = true;
        if let Some(idx) = self.current {
            self.stack.truncate(idx + 1);
            if let Some(s) = self.saved {
                if s > idx {
                    self.saved = None;
                }
            }
        }

        self.stack.push(UndoEntry {
            state,
            long_description: long_desc.clone(),
            short_description: short_desc,
        });
        self.current = Some(self.stack.len() - 1);
        self.last_action = long_desc;
    }

    pub fn undo(&mut self) -> Option<&T> {
        if let Some(idx) = self.current {
            if idx > 0 {
                self.current = Some(idx - 1);
                self.may_consolidate = false;
                return Some(&self.stack[idx - 1].state);
            }
        }
        None
    }

    pub fn redo(&mut self) -> Option<&T> {
        if let Some(idx) = self.current {
            if idx + 1 < self.stack.len() {
                self.current = Some(idx + 1);
                self.may_consolidate = false;
                return Some(&self.stack[idx + 1].state);
            }
        }
        None
    }

    pub fn descriptions(&self) -> Vec<&str> {
        self.stack
            .iter()
            .map(|e| e.short_description.as_str())
            .collect()
    }

    /// Jumps directly to history index `idx` (for Audacity's interactive Undo History window).
    pub fn jump_to(&mut self, idx: usize) -> Option<&T> {
        if idx < self.stack.len() {
            self.current = Some(idx);
            self.may_consolidate = false;
            return Some(&self.stack[idx].state);
        }
        None
    }
}
