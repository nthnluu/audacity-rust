//! Point and region annotations (`LabelTrack`) matching Audacity's `LabelTrack.cpp`.

/// A point (`t0 == t1`) or region (`t0 < t1`) text marker on the timeline.
#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    pub t0: f64,
    pub t1: f64,
    pub title: String,
}

impl Label {
    pub fn new(t0: f64, t1: f64, title: impl Into<String>) -> Self {
        let (a, b) = if t1 < t0 { (t1, t0) } else { (t0, t1) };
        Self {
            t0: a,
            t1: b,
            title: title.into(),
        }
    }

    pub fn is_point(&self) -> bool {
        self.t0 == self.t1
    }
}

/// Ordered collection of timeline labels.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LabelTrack {
    pub name: String,
    pub labels: Vec<Label>,
}

impl LabelTrack {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            labels: Vec::new(),
        }
    }

    pub fn add_label(&mut self, label: Label) {
        self.labels.push(label);
        self.labels.sort_by(|a, b| a.t0.total_cmp(&b.t0));
    }

    pub fn shift_labels(&mut self, delta: f64) {
        for lbl in &mut self.labels {
            lbl.t0 = (lbl.t0 + delta).max(0.0);
            lbl.t1 = (lbl.t1 + delta).max(lbl.t0);
        }
    }

    /// Updates labels when time range `[t0, t1]` is deleted from the project.
    pub fn delete_range(&mut self, t0: f64, t1: f64) {
        let dur = (t1 - t0).max(0.0);
        self.labels.retain_mut(|lbl| {
            if lbl.t1 <= t0 {
                true
            } else if lbl.t0 >= t1 {
                lbl.t0 -= dur;
                lbl.t1 -= dur;
                true
            } else if lbl.t0 >= t0 && lbl.t1 <= t1 {
                false
            } else {
                if lbl.t0 > t0 {
                    lbl.t0 = t0;
                }
                if lbl.t1 > t1 {
                    lbl.t1 -= dur;
                } else {
                    lbl.t1 = t0;
                }
                true
            }
        });
    }
}
