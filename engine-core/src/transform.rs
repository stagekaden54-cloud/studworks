use serde::{Deserialize, Serialize};

/// Position, Euler rotation (degrees), and scale for a world object.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transform {
    /// Translation along the world X, Y, and Z axes.
    pub position: [f32; 3],
    /// Rotation around the X, Y, and Z axes, in degrees.
    pub rotation_degrees: [f32; 3],
    /// Scale along the local X, Y, and Z axes.
    pub scale: [f32; 3],
}

impl Transform {
    /// Creates a transform from its position, rotation, and scale.
    pub const fn new(position: [f32; 3], rotation_degrees: [f32; 3], scale: [f32; 3]) -> Self {
        Self {
            position,
            rotation_degrees,
            scale,
        }
    }

    /// Returns true when every component is finite.
    pub fn is_finite(self) -> bool {
        self.position
            .into_iter()
            .chain(self.rotation_degrees)
            .chain(self.scale)
            .all(f32::is_finite)
    }
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            position: [0.0; 3],
            rotation_degrees: [0.0; 3],
            scale: [1.0; 3],
        }
    }
}
