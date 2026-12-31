//! What was seen lately, for what a turned picture lacks ([`crate::betweens`]).
//!
//! What the camera goes round, the player, stands as a picture is turned on, and beside them comes into view what was behind
//! them. No picture of now has that; made up, it was a strip that waved or blurred along their outline. But the camera turned to
//! where it looks, and on the way it saw most of it: so some of the title's own frames are kept, smaller, each with its depth
//! and its camera, a few degrees apart, and the gap is looked up in them. (NVIDIA fills the holes of its Frame Warp from the
//! frames before too.)

use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Graphics::Direct3D12::ID3D12Resource;

type M4 = [[f64; 4]; 4];

/// How many are kept.
pub(crate) const KEPT: usize = 8;
/// And how many pairs of textures there are at most: some are still read as others take their place.
const TEXTURES: usize = KEPT + 2;
/// One is kept where none looks so near its way (radians) from so near its place (metres), or that one is as old as that.
const APART: f64 = 0.1;
const ASIDE: f64 = 0.6;
const FRESH: Duration = Duration::from_millis(1000);
/// None is used from farther off, or that old: the light is another by then, and who stood there is gone.
const FAR: f64 = 4.0;
const OLD: Duration = Duration::from_secs(20);

/// A frame's colours and its depth, the nearest about each place.
pub(crate) struct Plate {
    pub(crate) color: ID3D12Resource,
    pub(crate) depth: ID3D12Resource,
}
// SAFETY: D3D12 resources are free-threaded.
unsafe impl Send for Plate {}
// SAFETY: as above.
unsafe impl Sync for Plate {}

/// A camera: its space to the world and to its clip space, and back. Vectors are rows.
#[derive(Clone, Copy)]
pub(crate) struct Eye {
    pub(crate) to_world: M4,
    pub(crate) from_world: M4,
    pub(crate) to_clip: M4,
    pub(crate) from_clip: M4,
}

fn mul(a: &M4, b: &M4) -> M4 {
    [0, 1, 2, 3].map(|r| [0, 1, 2, 3].map(|c| (0..4).map(|k| a[r][k] * b[k][c]).sum()))
}

impl Eye {
    /// Its clip space to `other`'s.
    fn to(&self, other: &Eye) -> M4 {
        mul(&mul(&mul(&self.from_clip, &self.to_world), &other.from_world), &other.to_clip)
    }
    /// How far off `other` is: the angle between where they look, and metres.
    fn off(&self, other: &Eye) -> (f64, f64) {
        let along = (0..3).map(|k| self.to_world[2][k] * other.to_world[2][k]).sum::<f64>();
        let far = (0..3).map(|k| (self.to_world[3][k] - other.to_world[3][k]).powi(2)).sum::<f64>().sqrt();
        (along.clamp(-1.0, 1.0).acos(), far)
    }
}

struct Kept<P> {
    eye: Eye,
    at: Instant,
    plate: Arc<P>,
}

/// The frames that are kept, over textures `P`.
pub(crate) struct Memory<P = Plate> {
    kept: Vec<Kept<P>>,
    plates: Vec<Arc<P>>,
    /// The size and format they are for.
    of: (u32, u32, i32),
}

impl<P> Default for Memory<P> {
    fn default() -> Self {
        Memory { kept: Vec::new(), plates: Vec::new(), of: (0, 0, 0) }
    }
}

impl<P> Memory<P> {
    /// After a cut nothing seen before is of the same place, or not in the same light.
    pub(crate) fn forget(&mut self) {
        self.kept.clear();
    }

    /// Lets go of all; what lists may still name is given back.
    pub(crate) fn clear(&mut self) -> Vec<Arc<P>> {
        self.kept.clear();
        std::mem::take(&mut self.plates)
    }

    /// The textures for a frame of `of` seen by `eye`, if it is one to keep: to be drawn into, and [`Memory::keep`] called then.
    /// Those of another size come back in `old`.
    pub(crate) fn take(&mut self, eye: &Eye, now: Instant, of: (u32, u32, i32), old: &mut Vec<Arc<P>>, make: impl FnOnce() -> Option<P>) -> Option<Arc<P>> {
        if self.of != of {
            old.extend(self.clear());
            self.of = of;
        }
        self.kept.retain(|k| now.saturating_duration_since(k.at) < OLD && k.eye.off(eye).1 < FAR);
        let near = |k: &Kept<P>| {
            let (angle, far) = k.eye.off(eye);
            angle < APART && far < ASIDE
        };
        // (Not the nearest anew with each frame: in a slow turn that one would go along, and nothing be left behind.)
        if self.kept.iter().any(|k| near(k) && now.saturating_duration_since(k.at) < FRESH) {
            return None;
        }
        self.kept.retain(|k| !near(k));
        if self.kept.len() >= KEPT {
            let oldest = (0..self.kept.len()).min_by_key(|&i| self.kept[i].at)?;
            self.kept.remove(oldest);
        }
        // (One that no list may still read: only this holds it.)
        if let Some(free) = self.plates.iter().find(|p| Arc::strong_count(p) == 1) {
            return Some(free.clone());
        }
        if self.plates.len() >= TEXTURES {
            return None;
        }
        let made = Arc::new(make()?);
        self.plates.push(made.clone());
        Some(made)
    }

    pub(crate) fn keep(&mut self, eye: Eye, at: Instant, plate: Arc<P>) {
        self.kept.push(Kept { eye, at, plate });
    }

    /// Those there are, the nearest to `eye` first, each with the way from its clip space to theirs.
    pub(crate) fn from(&self, eye: &Eye) -> Vec<(Arc<P>, M4)> {
        let mut all: Vec<_> = self.kept.iter().map(|k| (k.eye.off(eye), k)).filter(|((_, far), _)| *far < FAR).collect();
        all.sort_by(|a, b| a.0.0.total_cmp(&b.0.0));
        all.iter().map(|(_, k)| (k.plate.clone(), eye.to(&k.eye))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: M4 = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
    fn eye(degrees: f64, x: f64) -> Eye {
        let (s, c) = degrees.to_radians().sin_cos();
        let to_world = [[c, 0.0, -s, 0.0], [0.0, 1.0, 0.0, 0.0], [s, 0.0, c, 0.0], [x, 0.0, 0.0, 1.0]];
        let from_world = [[c, 0.0, s, 0.0], [0.0, 1.0, 0.0, 0.0], [-s, 0.0, c, 0.0], [-x * c, 0.0, -x * s, 1.0]];
        Eye { to_world, from_world, to_clip: ONE, from_clip: ONE }
    }

    /// Over a turn, slow or fast, what is kept lies behind it a few degrees apart, and its textures are used again.
    #[test]
    fn a_turn_leaves_a_trail() {
        for step in [0.5f64, 3.0, 15.0] {
            let (mut memory, start, mut made, mut old) = (Memory::<u32>::default(), Instant::now(), 0, Vec::new());
            for k in 0..200 {
                let (eye, now) = (eye(f64::from(k) * step, 0.0), start + Duration::from_millis(50 * k as u64));
                if let Some(plate) = memory.take(&eye, now, (1, 1, 1), &mut old, || { made += 1; Some(made) }) {
                    memory.keep(eye, now, plate);
                }
            }
            let last = eye(199.0 * step, 0.0);
            let mut off: Vec<f64> = memory.kept.iter().map(|k| k.eye.off(&last).0.to_degrees()).collect();
            off.sort_by(f64::total_cmp);
            assert!(memory.kept.len() == KEPT && made <= KEPT as u32 + 1, "{step}: {} {made}", memory.kept.len());
            assert!(off[7] - off[0] > 30.0 && off.windows(2).all(|w| w[1] - w[0] > 5.0), "{step}: {off:?}");
        }
    }

    /// Textures still read are not drawn into, those of far off are not used, and another size starts anew.
    #[test]
    fn what_is_read_is_left_alone() {
        let (mut memory, at, mut old) = (Memory::<u32>::default(), Instant::now(), Vec::new());
        let (mut held, mut n) = (Vec::new(), 0);
        for k in 0..40 {
            let eye = eye(f64::from(k) * 10.0, 0.0);
            if let Some(plate) = memory.take(&eye, at, (1, 1, 1), &mut old, || { n += 1; Some(n) }) {
                assert!(!held.iter().any(|h| Arc::ptr_eq(h, &plate)));
                held.push(plate.clone());
                memory.keep(eye, at, plate);
            }
        }
        assert_eq!(held.len(), TEXTURES);
        assert!(memory.from(&eye(0.0, 9.0)).is_empty() && !memory.from(&eye(0.0, 0.0)).is_empty());
        assert!(memory.take(&eye(0.0, 0.0), at, (2, 1, 1), &mut old, || Some(99)).is_some_and(|p| *p == 99));
        assert_eq!(old.len(), TEXTURES);
    }

    /// The way from one camera to another goes there.
    #[test]
    fn the_way_to_what_was_seen() {
        let m = eye(20.0, 1.0).to(&eye(20.0, 1.0));
        assert!(m.as_flattened().iter().zip(ONE.as_flattened()).all(|(a, b)| (a - b).abs() < 1e-12));
    }
}
