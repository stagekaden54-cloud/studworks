//! Minimal Roblox FileMesh loader (version 2.00 binary).
//!
//! Matches `Rendering/GfxBase/FileMeshData.cpp` / `MeshFileStructs.h`.

use std::fs;
use std::path::Path;

/// Vertex layout: position + normal (no UV for solid-color body parts).
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct LitVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
}

#[derive(Clone, Debug)]
pub struct LoadedMesh {
    pub vertices: Vec<LitVertex>,
    pub indices: Vec<u32>,
}

/// Load a `version 2.00` binary `.mesh` file into GPU-ready buffers.
pub fn load_mesh_file(path: &Path) -> Result<LoadedMesh, String> {
    let data = fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    parse_mesh_v2(&data).map_err(|e| format!("{}: {e}", path.display()))
}

fn parse_mesh_v2(data: &[u8]) -> Result<LoadedMesh, String> {
    const MAGIC: &[u8] = b"version 2.00\n";
    if data.len() < MAGIC.len() + 12 {
        return Err("file too small".into());
    }
    if &data[..MAGIC.len()] != MAGIC {
        // Accept CRLF or missing newline edge cases for v2 only.
        if !data.starts_with(b"version 2.00") {
            return Err("not a version 2.00 mesh".into());
        }
    }
    let nl = data
        .iter()
        .position(|&b| b == b'\n')
        .ok_or_else(|| "missing version newline".to_string())?;
    let mut off = nl + 1;

    // FileMeshHeader (packed):
    // u16 cbSize, u8 cbVerticesStride, u8 cbFaceStride, u32 num_vertices, u32 num_faces
    if off + 12 > data.len() {
        return Err("truncated header".into());
    }
    let cb_size = u16::from_le_bytes([data[off], data[off + 1]]);
    let cb_v = data[off + 2];
    let cb_f = data[off + 3];
    let num_vertices = u32::from_le_bytes(data[off + 4..off + 8].try_into().unwrap());
    let num_faces = u32::from_le_bytes(data[off + 8..off + 12].try_into().unwrap());
    off += 12;

    if cb_size != 12 {
        return Err(format!("unexpected header size {cb_size}"));
    }
    if cb_v != 36 {
        return Err(format!("unexpected vertex stride {cb_v}"));
    }
    if cb_f != 12 {
        return Err(format!("unexpected face stride {cb_f}"));
    }
    if num_vertices == 0 || num_faces == 0 {
        return Err("empty mesh".into());
    }

    let v_bytes = num_vertices as usize * 36;
    let f_bytes = num_faces as usize * 12;
    if off + v_bytes + f_bytes > data.len() {
        return Err("truncated vertex/face data".into());
    }

    let mut vertices = Vec::with_capacity(num_vertices as usize);
    for i in 0..num_vertices as usize {
        let base = off + i * 36;
        let mut floats = [0f32; 9];
        for (k, slot) in floats.iter_mut().enumerate() {
            let b = base + k * 4;
            *slot = f32::from_le_bytes(data[b..b + 4].try_into().unwrap());
        }
        // floats: vx,vy,vz, nx,ny,nz, tu,tv,tw
        let mut n = [floats[3], floats[4], floats[5]];
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if len > 1e-6 {
            n[0] /= len;
            n[1] /= len;
            n[2] /= len;
        } else {
            n = [0.0, 1.0, 0.0];
        }
        vertices.push(LitVertex {
            position: [floats[0], floats[1], floats[2]],
            normal: n,
        });
    }
    off += v_bytes;

    let mut indices = Vec::with_capacity(num_faces as usize * 3);
    for i in 0..num_faces as usize {
        let base = off + i * 12;
        let a = u32::from_le_bytes(data[base..base + 4].try_into().unwrap());
        let b = u32::from_le_bytes(data[base + 4..base + 8].try_into().unwrap());
        let c = u32::from_le_bytes(data[base + 8..base + 12].try_into().unwrap());
        if a >= num_vertices || b >= num_vertices || c >= num_vertices {
            return Err("face index out of range".into());
        }
        indices.push(a);
        indices.push(b);
        indices.push(c);
    }

    Ok(LoadedMesh { vertices, indices })
}

/// Unit cube as head fallback (centered, size 1).
pub fn unit_cube() -> LoadedMesh {
    // 24 unique verts (per-face normals), 12 tris
    let faces = [
        // +X
        ([1.0, -1.0, -1.0], [1.0, 0.0, 0.0]),
        ([1.0, -1.0, 1.0], [1.0, 0.0, 0.0]),
        ([1.0, 1.0, 1.0], [1.0, 0.0, 0.0]),
        ([1.0, -1.0, -1.0], [1.0, 0.0, 0.0]),
        ([1.0, 1.0, 1.0], [1.0, 0.0, 0.0]),
        ([1.0, 1.0, -1.0], [1.0, 0.0, 0.0]),
        // -X
        ([-1.0, -1.0, 1.0], [-1.0, 0.0, 0.0]),
        ([-1.0, -1.0, -1.0], [-1.0, 0.0, 0.0]),
        ([-1.0, 1.0, -1.0], [-1.0, 0.0, 0.0]),
        ([-1.0, -1.0, 1.0], [-1.0, 0.0, 0.0]),
        ([-1.0, 1.0, -1.0], [-1.0, 0.0, 0.0]),
        ([-1.0, 1.0, 1.0], [-1.0, 0.0, 0.0]),
        // +Y
        ([-1.0, 1.0, -1.0], [0.0, 1.0, 0.0]),
        ([1.0, 1.0, -1.0], [0.0, 1.0, 0.0]),
        ([1.0, 1.0, 1.0], [0.0, 1.0, 0.0]),
        ([-1.0, 1.0, -1.0], [0.0, 1.0, 0.0]),
        ([1.0, 1.0, 1.0], [0.0, 1.0, 0.0]),
        ([-1.0, 1.0, 1.0], [0.0, 1.0, 0.0]),
        // -Y
        ([-1.0, -1.0, 1.0], [0.0, -1.0, 0.0]),
        ([1.0, -1.0, 1.0], [0.0, -1.0, 0.0]),
        ([1.0, -1.0, -1.0], [0.0, -1.0, 0.0]),
        ([-1.0, -1.0, 1.0], [0.0, -1.0, 0.0]),
        ([1.0, -1.0, -1.0], [0.0, -1.0, 0.0]),
        ([-1.0, -1.0, -1.0], [0.0, -1.0, 0.0]),
        // +Z
        ([1.0, -1.0, 1.0], [0.0, 0.0, 1.0]),
        ([-1.0, -1.0, 1.0], [0.0, 0.0, 1.0]),
        ([-1.0, 1.0, 1.0], [0.0, 0.0, 1.0]),
        ([1.0, -1.0, 1.0], [0.0, 0.0, 1.0]),
        ([-1.0, 1.0, 1.0], [0.0, 0.0, 1.0]),
        ([1.0, 1.0, 1.0], [0.0, 0.0, 1.0]),
        // -Z
        ([-1.0, -1.0, -1.0], [0.0, 0.0, -1.0]),
        ([1.0, -1.0, -1.0], [0.0, 0.0, -1.0]),
        ([1.0, 1.0, -1.0], [0.0, 0.0, -1.0]),
        ([-1.0, -1.0, -1.0], [0.0, 0.0, -1.0]),
        ([1.0, 1.0, -1.0], [0.0, 0.0, -1.0]),
        ([-1.0, 1.0, -1.0], [0.0, 0.0, -1.0]),
    ];
    let vertices: Vec<LitVertex> = faces
        .into_iter()
        .map(|(position, normal)| LitVertex { position, normal })
        .collect();
    let indices: Vec<u32> = (0..vertices.len() as u32).collect();
    LoadedMesh { vertices, indices }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_cube_has_geometry() {
        let m = unit_cube();
        assert_eq!(m.vertices.len(), 36);
        assert_eq!(m.indices.len(), 36);
    }
}
