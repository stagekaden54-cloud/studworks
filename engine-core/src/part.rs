/// A basic block-like object that can be placed in a world.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    name: String,
    anchored: bool,
}

impl Part {
    /// Creates a part with a name and anchored state.
    pub fn new(name: impl Into<String>, anchored: bool) -> Self {
        Self {
            name: name.into(),
            anchored,
        }
    }

    /// Returns the part's display/debug name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns whether the part is fixed in place.
    pub fn is_anchored(&self) -> bool {
        self.anchored
    }

    /// Changes whether the part is fixed in place.
    pub fn set_anchored(&mut self, anchored: bool) {
        self.anchored = anchored;
    }
}
