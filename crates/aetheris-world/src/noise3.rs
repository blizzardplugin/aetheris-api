//! Ruído inteiro tridimensional sem estado compartilhado nem alocações.
const Q: i64 = 65536;

pub(crate) fn hash(seed: u64, x: i64, y: i64, z: i64) -> u64 {
    let mut value = seed
        ^ (x as u64).wrapping_mul(0x9e3779b97f4a7c15)
        ^ (y as u64).wrapping_mul(0xd6e8feb86659fd93)
        ^ (z as u64).wrapping_mul(0xbf58476d1ce4e5b9);
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d049bb133111eb);
    value ^ (value >> 31)
}
fn smooth(t: i64) -> i64 {
    t * t * (3 * Q - 2 * t) / (Q * Q)
}
fn lerp(a: i64, b: i64, t: i64) -> i64 {
    a + (b - a) * t / Q
}
pub(crate) struct Noise3 {
    seed: u64,
}
impl Noise3 {
    pub(crate) fn new(seed: i32, domain: u64) -> Self {
        Self {
            seed: seed as u32 as u64 ^ domain,
        }
    }
    pub(crate) fn sample(&self, position: [i64; 3], scale: [i64; 3]) -> i64 {
        let [x, y, z] = position;
        let [sx, sy, sz] = scale;
        let gx = x.div_euclid(sx);
        let gy = y.div_euclid(sy);
        let gz = z.div_euclid(sz);
        let tx = smooth(x.rem_euclid(sx) * Q / sx);
        let ty = smooth(y.rem_euclid(sy) * Q / sy);
        let tz = smooth(z.rem_euclid(sz) * Q / sz);
        let at = |dx, dy, dz| (hash(self.seed, gx + dx, gy + dy, gz + dz) >> 48) as i64 - 32768;
        let plane = |dz| {
            lerp(
                lerp(at(0, 0, dz), at(1, 0, dz), tx),
                lerp(at(0, 1, dz), at(1, 1, dz), tx),
                ty,
            )
        };
        lerp(plane(0), plane(1), tz)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lattice_samples_negative_interpolation_and_domains_are_stable() {
        let noise = Noise3::new(-42, 0x1234);
        let scale = [24, 16, 24];
        for x in -3..=3 {
            let expected = (hash(noise.seed, x, -1, 2) >> 48) as i64 - 32768;
            assert_eq!(noise.sample([x * 24, -16, 48], scale), expected);
        }
        for x in -49..49 {
            let a = noise.sample([x, 7, -25], scale);
            let b = noise.sample([x + 1, 7, -25], scale);
            assert!((-32768..32768).contains(&a));
            assert!((a - b).abs() < 5000);
        }
        assert_ne!(
            noise.sample([1, 2, 3], scale),
            Noise3::new(-42, 0x5678).sample([1, 2, 3], scale)
        );
    }
}
