//! `tile.map.terrain` height field (unit `mc_terrain_2`) and `.water`.

use crate::TERRAIN_SAMPLES;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct Terrain {
    /// Grid resolution stored in the file (60 = 60 cells, 61 samples).
    pub cells: usize,
    /// Row-major heights, `samples × samples`, metres.
    pub heights: Vec<f32>,
}

#[derive(Debug, thiserror::Error)]
pub enum TerrainError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("terrain file too short: {0} bytes")]
    Short(usize),
}

impl Terrain {
    pub fn flat() -> Terrain {
        Terrain {
            cells: TERRAIN_SAMPLES - 1,
            heights: vec![0.0; TERRAIN_SAMPLES * TERRAIN_SAMPLES],
        }
    }

    pub fn parse(bytes: &[u8]) -> Result<Terrain, TerrainError> {
        if bytes.len() < 4 {
            return Err(TerrainError::Short(bytes.len()));
        }
        let cells = u32::from_le_bytes(bytes[0..4].try_into().unwrap()) as usize;
        // (no cells: nothing to sample between; `sample` clamps into 0..cells)
        if cells == 0 {
            return Err(TerrainError::Short(bytes.len()));
        }
        let samples = cells + 1;
        // a damaged header must not overflow the size it asks for
        let need = samples
            .checked_mul(samples)
            .and_then(|n| n.checked_mul(4))
            .and_then(|n| n.checked_add(4));
        let Some(need) = need.filter(|n| bytes.len() >= *n) else {
            return Err(TerrainError::Short(bytes.len()));
        };
        // (a damaged file's NaN or infinite height would poison every sample around it -
        // objects, wheels and the ground itself standing on NaN; it reads as flat there)
        let heights = bytes[4..need]
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes(c.try_into().unwrap()))
            .map(|h| if h.is_finite() { h } else { 0.0 })
            .collect();
        Ok(Terrain { cells, heights })
    }

    /// The file as OMSI writes it: the cell count, then the heights row by row.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(4 + self.heights.len() * 4);
        out.extend_from_slice(&(self.cells as u32).to_le_bytes());
        for h in &self.heights {
            out.extend_from_slice(&h.to_le_bytes());
        }
        out
    }

    pub fn load(path: &Path) -> Result<Terrain, TerrainError> {
        Ok(Self::parse(&omsi_cfg::vfs::read(path)?)?)
    }

    pub fn samples(&self) -> usize {
        self.cells + 1
    }

    #[inline]
    pub fn height_at(&self, ix: usize, iy: usize) -> f32 {
        self.heights[iy * self.samples() + ix]
    }

    /// Height at tile-local coordinates (metres, 0..300) on the ground as drawn: each cell
    /// is two triangles split along the diagonal from its (i, j) to its (i+1, j+1) corner,
    /// as OMSI splits them (its `.map.terrain_0.rdy` vertex cache). Objects, people and
    /// wheels stand on that; a bilinear patch differs from it by centimetres on a curved
    /// slope and by half the step beside a kerb.
    pub fn sample(&self, x: f32, y: f32) -> f32 {
        let n = self.cells as f32;
        let fx = (x / crate::tile_size() as f32 * n).clamp(0.0, n - 1e-4);
        let fy = (y / crate::tile_size() as f32 * n).clamp(0.0, n - 1e-4);
        let (ix, iy) = (fx.floor() as usize, fy.floor() as usize);
        let (u, v) = (fx - ix as f32, fy - iy as f32);
        let h00 = self.height_at(ix, iy);
        let h10 = self.height_at(ix + 1, iy);
        let h01 = self.height_at(ix, iy + 1);
        let h11 = self.height_at(ix + 1, iy + 1);
        if u >= v {
            h00 + (h10 - h00) * u + (h11 - h10) * v
        } else {
            h00 + (h11 - h01) * u + (h01 - h00) * v
        }
    }

    /// Bilinear height at tile-local coordinates (metres, 0..300).
    pub fn sample_bilinear(&self, x: f32, y: f32) -> f32 {
        let n = self.cells as f32;
        let fx = (x / crate::tile_size() as f32 * n).clamp(0.0, n - 1e-4);
        let fy = (y / crate::tile_size() as f32 * n).clamp(0.0, n - 1e-4);
        let ix = fx.floor() as usize;
        let iy = fy.floor() as usize;
        let tx = fx - ix as f32;
        let ty = fy - iy as f32;
        let h00 = self.height_at(ix, iy);
        let h10 = self.height_at(ix + 1, iy);
        let h01 = self.height_at(ix, iy + 1);
        let h11 = self.height_at(ix + 1, iy + 1);
        (h00 * (1.0 - tx) + h10 * tx) * (1.0 - ty) + (h01 * (1.0 - tx) + h11 * tx) * ty
    }
}

/// `tile.map.water`: a count followed by four floats (water height per quadrant/edge).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Water {
    pub count: u32,
    pub values: Vec<f32>,
}

impl Water {
    pub fn parse(bytes: &[u8]) -> Water {
        if bytes.len() < 4 {
            return Water::default();
        }
        let count = u32::from_le_bytes(bytes[0..4].try_into().unwrap());
        let values = bytes[4..]
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes(c.try_into().unwrap()))
            .map(|h| if h.is_finite() { h } else { 0.0 })
            .collect();
        Water { count, values }
    }

    /// The four corner heights of the tile's one water surface, in the order
    /// south-west, south-east, north-west, north-east; `None` when the file does not
    /// hold exactly that one surface (Omsi.exe takes the heights only at count 1).
    pub fn corners(&self) -> Option<[f32; 4]> {
        (self.count == 1 && self.values.len() >= 4).then(|| {
            [
                self.values[0],
                self.values[1],
                self.values[2],
                self.values[3],
            ]
        })
    }
}

/// Height of a tile's water surface at tile fractions `u` (west to east) and `v`
/// (south to north), on the surface as drawn: the quad of the four `corners` (see
/// [`Water::corners`]) split along the diagonal from the south-west to the north-east
/// corner, as Omsi.exe splits it. A sloping surface - a river running downhill across
/// the tile - is not at the corners' mean height away from the middle: taken at the
/// mean, the map picture flooded the uphill bank and left the downhill reach dry, and
/// the ambience heard water where the drawn surface lies under the ground.
pub fn water_surface_height(corners: [f32; 4], u: f32, v: f32) -> f32 {
    let (u, v) = (u.clamp(0.0, 1.0), v.clamp(0.0, 1.0));
    let [h00, h10, h01, h11] = corners;
    if u >= v {
        h00 + (h10 - h00) * u + (h11 - h10) * v
    } else {
        h00 + (h11 - h01) * u + (h01 - h00) * v
    }
}

/// `tile.map.prt`: precache list - scenery object file followed by min id, max id and -1.
pub fn parse_prt(text: &str) -> Vec<(String, i64, i64)> {
    let lines: Vec<&str> = text.lines().map(|l| l.trim_end()).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i + 3 < lines.len() + 1 && i + 2 < lines.len() {
        let file = lines[i].to_string();
        if file.trim().is_empty() {
            i += 1;
            continue;
        }
        let a = omsi_cfg::parse_i64(lines[i + 1]);
        let b = omsi_cfg::parse_i64(lines[i + 2]);
        out.push((file, a, b));
        i += 4;
    }
    out
}

#[cfg(test)]
mod damaged_tests {
    #[test]
    fn a_terrain_of_no_cells_is_refused() {
        assert!(super::Terrain::parse(&[0, 0, 0, 0, 0, 0, 0, 0]).is_err());
    }

    #[test]
    fn a_damaged_height_reads_as_flat_not_nan() {
        // one cell, four samples: a good height, NaN, infinity and another good one
        let mut bytes = 1u32.to_le_bytes().to_vec();
        for h in [2.0f32, f32::NAN, f32::INFINITY, 3.0] {
            bytes.extend_from_slice(&h.to_le_bytes());
        }
        let t = super::Terrain::parse(&bytes).unwrap();
        assert_eq!(t.heights, vec![2.0, 0.0, 0.0, 3.0]);
        assert!(t.sample(150.0, 150.0).is_finite());
        let mut bytes = 1u32.to_le_bytes().to_vec();
        for h in [f32::NAN, 1.5] {
            bytes.extend_from_slice(&h.to_le_bytes());
        }
        assert_eq!(super::Water::parse(&bytes).values, vec![0.0, 1.5]);
    }

    #[test]
    fn a_sloping_water_surface_is_not_at_its_mean_height() {
        use super::water_surface_height;
        // a river falling from the north edge (10 m) to the south edge (0 m): the
        // corners' mean is 5 m everywhere, the drawn surface is not
        let corners = [0.0, 0.0, 10.0, 10.0];
        assert_eq!(water_surface_height(corners, 0.5, 0.0), 0.0);
        assert_eq!(water_surface_height(corners, 0.5, 1.0), 10.0);
        assert_eq!(water_surface_height(corners, 0.5, 0.5), 5.0);
        assert_eq!(water_surface_height(corners, 0.25, 0.25), 2.5);
        // one raised corner: on the drawn diagonal (south-west to north-east) it is
        // not felt, in its own triangle it pulls linearly - not bilinearly
        let corners = [0.0, 10.0, 0.0, 0.0];
        assert_eq!(water_surface_height(corners, 0.5, 0.5), 0.0);
        assert_eq!(water_surface_height(corners, 0.75, 0.25), 5.0);
        assert_eq!(water_surface_height(corners, 0.25, 0.75), 0.0);
        // the corners themselves, and the count gate on reading them
        let mut bytes = 1u32.to_le_bytes().to_vec();
        for h in [1.0f32, 2.0, 3.0, 4.0] {
            bytes.extend_from_slice(&h.to_le_bytes());
        }
        let w = super::Water::parse(&bytes);
        assert_eq!(w.corners(), Some([1.0, 2.0, 3.0, 4.0]));
        assert_eq!(water_surface_height(w.corners().unwrap(), 1.0, 0.0), 2.0);
        assert_eq!(water_surface_height(w.corners().unwrap(), 0.0, 1.0), 3.0);
        bytes[0] = 2;
        assert_eq!(super::Water::parse(&bytes).corners(), None);
    }
}
