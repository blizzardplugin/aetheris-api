//! Improved Perlin and the Java 48-bit LCG. No platform RNG or mutable world RNG.
#[derive(Clone)]
pub(super) struct Random(u64);
impl Random {
    pub fn new(seed: u64) -> Self {
        Self((seed ^ 0x5deece66d) & ((1 << 48) - 1))
    }
    fn bits(&mut self, n: u32) -> u32 {
        self.0 = self.0.wrapping_mul(0x5deece66d).wrapping_add(11) & ((1 << 48) - 1);
        (self.0 >> (48 - n)) as u32
    }
    pub fn int(&mut self, bound: u32) -> u32 {
        assert!(bound > 0 && bound <= i32::MAX as u32);
        if bound.is_power_of_two() {
            return ((u64::from(bound) * u64::from(self.bits(31))) >> 31) as u32;
        }
        loop {
            let bits = self.bits(31);
            let value = bits % bound;
            if bits.wrapping_sub(value).wrapping_add(bound - 1) <= i32::MAX as u32 {
                return value;
            }
        }
    }
    pub fn word(&mut self) -> u32 {
        self.bits(32)
    }
    pub fn double(&mut self) -> f64 {
        ((u64::from(self.bits(26)) << 27) + u64::from(self.bits(27))) as f64 / (1u64 << 53) as f64
    }
}
struct Perlin {
    perm: [u8; 512],
    offset: [f64; 3],
}
impl Perlin {
    fn new(random: &mut Random) -> Self {
        let offset = std::array::from_fn(|_| random.double() * 256.);
        let mut perm = [0; 512];
        for (i, p) in perm[..256].iter_mut().enumerate() {
            *p = i as u8;
        }
        for i in 0..256 {
            let j = i + random.int((256 - i) as u32) as usize;
            perm.swap(i, j);
            perm[i + 256] = perm[i];
        }
        Self { perm, offset }
    }
    fn sample(&self, point: [f64; 3]) -> f64 {
        fn fade(t: f64) -> f64 {
            t * t * t * (t * (t * 6. - 15.) + 10.)
        }
        fn lerp(t: f64, a: f64, b: f64) -> f64 {
            a + t * (b - a)
        }
        fn grad(hash: u8, x: f64, y: f64, z: f64) -> f64 {
            let h = hash & 15;
            let u = if h < 8 { x } else { y };
            let v = if h < 4 {
                y
            } else if h == 12 || h == 14 {
                x
            } else {
                z
            };
            (if h & 1 == 0 { u } else { -u }) + if h & 2 == 0 { v } else { -v }
        }
        let p: [f64; 3] = std::array::from_fn(|i| point[i] + self.offset[i]);
        let cell: [usize; 3] = std::array::from_fn(|i| (p[i].floor() as i64 & 255) as usize);
        let [x, y, z] = std::array::from_fn(|i| p[i] - p[i].floor());
        let [u, v, w] = [fade(x), fade(y), fade(z)];
        let [ix, iy, iz] = cell;
        let a = usize::from(self.perm[ix]) + iy;
        let b = usize::from(self.perm[ix + 1]) + iy;
        let aa = usize::from(self.perm[a]) + iz;
        let ab = usize::from(self.perm[a + 1]) + iz;
        let ba = usize::from(self.perm[b]) + iz;
        let bb = usize::from(self.perm[b + 1]) + iz;
        lerp(
            w,
            lerp(
                v,
                lerp(
                    u,
                    grad(self.perm[aa], x, y, z),
                    grad(self.perm[ba], x - 1., y, z),
                ),
                lerp(
                    u,
                    grad(self.perm[ab], x, y - 1., z),
                    grad(self.perm[bb], x - 1., y - 1., z),
                ),
            ),
            lerp(
                v,
                lerp(
                    u,
                    grad(self.perm[aa + 1], x, y, z - 1.),
                    grad(self.perm[ba + 1], x - 1., y, z - 1.),
                ),
                lerp(
                    u,
                    grad(self.perm[ab + 1], x, y - 1., z - 1.),
                    grad(self.perm[bb + 1], x - 1., y - 1., z - 1.),
                ),
            ),
        )
    }
}
pub(super) struct Octaves(Vec<Perlin>);
impl Octaves {
    pub fn new(random: &mut Random, count: usize) -> Self {
        Self((0..count).map(|_| Perlin::new(random)).collect())
    }
    pub fn sample(&self, point: [f64; 3], scale: [f64; 3]) -> f64 {
        let mut frequency = 1.;
        let mut value = 0.;
        for octave in &self.0 {
            let p = std::array::from_fn(|i| {
                let p = point[i] * scale[i] * frequency;
                // Preserve the fractional component when wrapping large horizontal inputs.
                if i == 1 {
                    p
                } else {
                    p - p.floor() + (p.floor() as i64 % 16_777_216) as f64
                }
            });
            value += octave.sample(p) / frequency;
            frequency *= 0.5;
        }
        value
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn java_random_published_sequence_and_rejection_path() {
        let mut r = Random::new(0);
        assert_eq!(r.word() as i32, -1155484576);
        assert_eq!(r.word() as i32, -723955400);
        assert_eq!(r.word() as i32, 1033096058);
        let mut r = Random::new(0);
        assert!((r.double() - 0.730967787376657).abs() < 1e-15);
        for bound in [1, 2, 17, 1_073_741_825, i32::MAX as u32] {
            for _ in 0..1000 {
                assert!(r.int(bound) < bound);
            }
        }
    }
}
