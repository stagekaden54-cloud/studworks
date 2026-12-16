//! Foundational, platform-independent types for the Studworks engine.
//!
//! This crate intentionally starts with a small scene model. Rendering,
//! physics, networking, and platform integrations will be layered on top
//! after the core data model is stable.

mod engine;
mod part;
mod transform;
mod world;

pub use engine::Engine;
pub use part::Part;
pub use transform::Transform;
pub use world::{Entity, World, WorldError};
