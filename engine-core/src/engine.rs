use crate::World;

/// Top-level owner of the engine's local world.
///
/// The runtime is deliberately small in this milestone. Future systems can
/// be attached here without coupling the world model to a specific platform.
#[derive(Debug, Default)]
pub struct Engine {
    world: World,
}

impl Engine {
    /// Creates an engine with an empty world.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns an immutable reference to the active world.
    pub fn world(&self) -> &World {
        &self.world
    }

    /// Returns a mutable reference to the active world.
    pub fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }
}
