//! Noise on a sphere: the same number always gives the same clouds, mountains and cracks.

pub type V = [f64; 3];

/// The point, larger or smaller, elsewhere.
pub fn at([x, y, z]: V, scale: f64, [a, b, c]: V) -> V {
    [x * scale + a, y * scale + b, z * scale + c]
}

pub fn mix(a: f64, b: f64, k: f64) -> f64 {
    a + (b - a) * k
}

pub fn unit(v: f64) -> f64 {
    v.clamp(0.0, 1.0)
}

/// From 0 at `a` to 1 at `b`, without a corner.
pub fn step(a: f64, b: f64, v: f64) -> f64 {
    let t = unit((v - a) / (b - a));
    t * t * (3.0 - 2.0 * t)
}

/// Draws that are always the same for a seed (mulberry32).
pub struct Dice(u32);

impl Dice {
    pub fn new(seed: u32) -> Self {
        Self(seed)
    }

    pub fn roll(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let a = self.0;
        let mut t = (a ^ (a >> 15)).wrapping_mul(1 | a);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }

    /// Anywhere on the sphere.
    pub fn place(&mut self) -> V {
        let y = self.roll() * 2.0 - 1.0;
        self.turn(y)
    }

    /// Anywhere at this height.
    pub fn turn(&mut self, y: f64) -> V {
        let (angle, wide) = (self.roll() * std::f64::consts::TAU, (1.0 - y * y).sqrt());
        [wide * angle.cos(), y, wide * angle.sin()]
    }
}

const SLOPES: [V; 16] = [
    [1.0, 1.0, 0.0],
    [-1.0, 1.0, 0.0],
    [1.0, -1.0, 0.0],
    [-1.0, -1.0, 0.0],
    [1.0, 0.0, 1.0],
    [-1.0, 0.0, 1.0],
    [1.0, 0.0, -1.0],
    [-1.0, 0.0, -1.0],
    [0.0, 1.0, 1.0],
    [0.0, -1.0, 1.0],
    [0.0, 1.0, -1.0],
    [0.0, -1.0, -1.0],
    [1.0, 1.0, 0.0],
    [0.0, -1.0, 1.0],
    [-1.0, 1.0, 0.0],
    [0.0, -1.0, -1.0],
];

/// Turned between two octaves: no line shows where they would all meet.
fn turned([x, y, z]: V, scale: f64, by: V) -> V {
    at([0.8 * y + 0.6 * z, -0.8 * x + 0.36 * y - 0.48 * z, -0.6 * x - 0.48 * y + 0.64 * z], scale, by)
}

pub struct Noise([u8; 512]);

impl Noise {
    pub fn new(dice: &mut Dice) -> Self {
        let mut once: Vec<u8> = (0..=255).collect();
        for i in (1..256).rev() {
            once.swap(i, (dice.roll() * (i + 1) as f64) as usize);
        }
        Self(std::array::from_fn(|i| once[i & 255]))
    }

    fn pick(&self, i: i32) -> i32 {
        i32::from(self.0[(i & 511) as usize])
    }

    /// Smooth, between -1 and 1.
    pub fn smooth(&self, [x, y, z]: V) -> f64 {
        let (fx, fy, fz) = (x.floor(), y.floor(), z.floor());
        let (x, y, z) = (x - fx, y - fy, z - fz);
        let [cx, cy, cz] = [fx, fy, fz].map(|v| v as i32 & 255);
        let ease = |t: f64| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
        let (u, v, w) = (ease(x), ease(y), ease(z));
        let (a, b) = (self.pick(cx) + cy, self.pick((cx + 1) & 255) + cy);
        let [aa, ab, ba, bb] = [a, a + 1, b, b + 1].map(|i| self.pick(i) + cz);
        let corner = |i: i32, x: f64, y: f64, z: f64| {
            let [a, b, c] = SLOPES[(self.pick(i) & 15) as usize];
            a * x + b * y + c * z
        };
        let layer = |up: i32, z: f64| {
            mix(
                mix(corner(aa + up, x, y, z), corner(ba + up, x - 1.0, y, z), u),
                mix(corner(ab + up, x, y - 1.0, z), corner(bb + up, x - 1.0, y - 1.0, z), u),
                v,
            )
        };
        mix(layer(0, z), layer(1, z - 1.0), w)
    }

    /// Finer and finer, each octave `gain` times weaker than the one before.
    pub fn rough(&self, mut p: V, octaves: u32, gain: f64) -> f64 {
        let (mut force, mut sum) = (0.5, 0.0);
        for _ in 0..octaves {
            sum += force * self.smooth(p);
            p = turned(p, 2.03, [1.7, 5.1, 2.9]);
            force *= gain;
        }
        sum
    }

    pub fn cloudy(&self, p: V, octaves: u32) -> f64 {
        self.rough(p, octaves, 0.5)
    }

    /// Mountain chains.
    pub fn ridges(&self, mut p: V, octaves: u32) -> f64 {
        let (mut force, mut sum, mut held) = (0.5, 0.0, 1.0);
        for _ in 0..octaves {
            let edge = (1.0 - self.smooth(p).abs() * 1.5).max(0.0).powi(2);
            sum += force * edge * held;
            held = unit(edge * 1.7);
            p = turned(p, 2.1, [3.7, 1.3, 6.1]);
            force *= 0.5;
        }
        sum
    }

    /// Distance to the edge between two plates, and a number for the plate.
    pub fn plates(&self, [x, y, z]: V) -> (f64, f64) {
        let [cx, cy, cz] = [x, y, z].map(f64::floor);
        let (mut first, mut second, mut plate) = (9.0, 9.0, 0);
        for i in -1..=1 {
            for j in -1..=1 {
                for k in -1..=1 {
                    let near = |a: i32| self.pick(a & 255);
                    let a = near(near(near(cx as i32 + i) + cy as i32 + j) + cz as i32 + k);
                    let b = self.pick(a + 1);
                    let c = self.pick(b + 1);
                    let away = |cell: f64, by: i32, inside: i32, v: f64| cell + f64::from(by) + f64::from(inside) / 255.0 - v;
                    let (dx, dy, dz) = (away(cx, i, a, x), away(cy, j, b, y), away(cz, k, c, z));
                    let far = (dx * dx + dy * dy + dz * dz).sqrt();
                    if far < first {
                        (second, first, plate) = (first, far, a);
                    } else if far < second {
                        second = far;
                    }
                }
            }
        }
        (second - first, f64::from(plate) / 255.0)
    }
}
