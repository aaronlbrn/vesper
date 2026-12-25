//! The seven kinds of worlds. Each one gives, for a point of the sphere, its colour, its height and how much it shines.

use super::noise::{at, mix, step, unit, Dice, Noise, V};

/// What the maps are made from. The same recipe always gives the same planet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct World {
    pub kind: Kind,
    /// Degrees
    pub hue: u16,
    /// Hundredths
    pub strength: u16,
    pub seed: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Earth,
    Giant,
    Lava,
    Ice,
    Desert,
    Moon,
    Mist,
}

pub struct Ground {
    /// Real light: red, green, blue
    pub color: V,
    pub height: f64,
    /// Reflection of the sea and the ice, or glow of the lava
    pub shine: f64,
}

pub type Surface = Box<dyn Fn(V) -> Ground + Sync>;

const SNOW: V = [0.86, 0.90, 0.96];

/* Colours are mixed in real light */

fn light(hue: f64, strength: f64, brightness: f64) -> V {
    let (hue, s, l) = (hue.rem_euclid(360.0), unit(strength), unit(brightness));
    [0.0, 8.0, 4.0].map(|n| {
        let k = (n + hue / 30.0) % 12.0;
        (l - s * l.min(1.0 - l) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)).powf(2.2)
    })
}

fn blend(a: V, b: V, k: f64) -> V {
    std::array::from_fn(|i| mix(a[i], b[i], k))
}

fn times(a: V, k: f64) -> V {
    a.map(|v| v * k)
}

fn ramp(stops: &[(f64, V)], v: f64) -> V {
    stops
        .windows(2)
        .find(|two| v <= two[1].0)
        .map_or(stops[stops.len() - 1].1, |two| blend(two[0].1, two[1].1, unit((v - two[0].0) / (two[1].0 - two[0].0))))
}

/// The same place, pushed around by the noise: straight lines become coasts.
fn warped(n: &Noise, p: V, by: f64, scale: f64, shifts: [V; 3], octaves: u32) -> V {
    std::array::from_fn(|i| p[i] + by * n.cloudy(at(p, scale, shifts[i]), octaves))
}

pub fn surface(world: World) -> Surface {
    let (hue, strength) = (f64::from(world.hue), f64::from(world.strength) / 100.0);
    match world.kind {
        Kind::Earth => {
            let mut dice = Dice::new(world.seed ^ 0x5ea);
            let (sea, land) = (0.52 + 0.20 * dice.roll(), 85.0 + 65.0 * dice.roll());
            earth(hue, strength, world.seed, sea, land)
        }
        Kind::Giant => giant(hue, strength, world.seed, false),
        Kind::Mist => giant(hue, strength, world.seed, true),
        Kind::Lava => lava(hue, strength, world.seed),
        Kind::Ice => ice(hue, strength, world.seed),
        Kind::Desert => desert(hue, strength, world.seed),
        Kind::Moon => moon(hue, strength, world.seed),
    }
}

/// Seas, continents, mountains and snow. `sea` is the share under water, `land` the hue of the forests.
pub(super) fn earth(hue: f64, strength: f64, seed: u32, sea: f64, land: f64) -> Surface {
    let n = Noise::new(&mut Dice::new(seed));
    let k = strength.max(0.25);
    let raw = move |n: &Noise, p: V| {
        let q = warped(n, p, 0.55, 1.3, [[9.0, 0.0, 0.0], [0.0, 31.0, 0.0], [0.0, 0.0, 57.0]], 4);
        n.rough(at(q, 1.35, [3.0, 0.0, 0.0]), 9, 0.53)
    };
    let shore = {
        let mut dice = Dice::new(seed.wrapping_add(5));
        let mut heights: Vec<f64> = (0..5000).map(|_| raw(&n, dice.place())).collect();
        heights.sort_by(f64::total_cmp);
        heights[(sea * 5000.0) as usize]
    };
    let deep = light(hue + 8.0, 0.80 * k + 0.1, 0.10);
    let open = light(hue + 2.0, 0.78 * k + 0.1, 0.22);
    let shelf = light(hue - 14.0, 0.70 * k + 0.12, 0.44);
    let sand = light(44.0, 0.36, 0.62);
    let lush = light(land, 0.34, 0.20);
    let grass = light(land - 18.0, 0.32, 0.33);
    let dry = light(38.0, 0.38, 0.47);
    let rock = light(26.0, 0.16, 0.36);
    let depths = [(-0.30, deep), (-0.09, open), (-0.016, shelf), (0.0, blend(shelf, sand, 0.35))];
    Box::new(move |p| {
        let h = raw(&n, p) - shore;
        let from_equator = p[1].abs();
        let ice = step(0.905, 0.955, from_equator + n.cloudy(at(p, 3.0, [70.0, 0.0, 0.0]), 6) * 0.22 + h.max(0.0) * 0.18);
        if h < 0.0 {
            let water = times(ramp(&depths, h), 1.0 + 0.18 * n.cloudy(at(p, 5.0, [0.0, 0.0, 20.0]), 4));
            return Ground { color: blend(water, SNOW, ice), height: ice * 0.008, shine: (1.0 - ice) * step(0.0, 0.006, -h) };
        }
        let dry_belt = 0.25 * (-(from_equator - 0.42).powi(2) / 0.02).exp();
        let wet = n.cloudy(at(p, 2.1, [40.0, 0.0, 0.0]), 6) + 0.10 - dry_belt;
        let peaks = n.ridges(at(p, 2.6, [5.0, 0.0, 0.0]), 8) * step(0.0, 0.22, h);
        let up = h * 0.9 + peaks * 0.42 * step(0.02, 0.24, h);
        let fine = n.cloudy(at(p, 18.0, [0.0; 3]), 5);
        let mut color = blend(blend(dry, grass, step(-0.12, 0.06, wet)), lush, step(0.02, 0.24, wet));
        color = blend(color, sand, (1.0 - step(0.004, 0.018, h)) * 0.75);
        color = blend(color, rock, step(0.17, 0.33, up));
        color = blend(color, SNOW, step(0.38, 0.47, up + from_equator * 0.12 + fine * 0.05));
        color = times(color, 0.94 + 0.75 * fine + 0.22 * n.cloudy(at(p, 6.0, [11.0, 0.0, 0.0]), 4));
        // The land rises from the sea: a step there would be a wall, all along the shore
        let height = (0.012 + fine * 0.012) * step(0.0, 0.03, h) + up * 0.16;
        Ground { color: blend(color, SNOW, ice), height: height.max(ice * 0.008), shine: 0.0 }
    })
}

struct Storm {
    center: V,
    size: f64,
    turn: f64,
}

/// Gas giant: bands carried by the winds, and storms. `soft` for a world under the mist.
fn giant(hue: f64, strength: f64, seed: u32, soft: bool) -> Surface {
    let mut dice = Dice::new(seed);
    let n = Noise::new(&mut dice);
    let k = strength.max(0.22);
    let tones = [
        (0.10, light(hue - 16.0, 0.66 * k, 0.24)),
        (0.34, light(hue - 4.0, 0.70 * k, 0.42)),
        (0.56, light(hue + 6.0, 0.62 * k, 0.60)),
        (0.78, light(hue + 18.0, 0.52 * k, 0.78)),
        (1.0, light(hue + 30.0, 0.40 * k, 0.90)),
    ];
    let storms: Vec<Storm> = (0..if soft { 2 } else { 9 })
        .map(|i| {
            let great = i == 0;
            let y = if great { -0.36 } else { (dice.roll() - 0.5) * 1.5 };
            let center = dice.turn(y);
            let size = if great { 0.24 } else { 0.05 + dice.roll() * 0.07 };
            let way = if dice.roll() > 0.5 { 1.0 } else { -1.0 };
            Storm { center, size, turn: way * if great { 5.2 } else { 3.4 } }
        })
        .collect();
    let wind = |y: f64| (y * 21.0 + 1.3).sin() * 0.6 + (y * 9.5 + 4.0).sin() * 0.55;
    Box::new(move |[mut x, mut y, mut z]| {
        let mut eye: f64 = 0.0;
        for s in &storms {
            let [sx, sy, sz] = s.center;
            let (dx, dy, dz) = (x - sx, (y - sy) * 1.7, z - sz);
            let d = (dx * dx + dy * dy + dz * dz).sqrt() / s.size;
            if d < 2.2 {
                let (sin, cos) = (s.turn * (-d * d * 1.3).exp()).sin_cos();
                let (tx, tz, long) = (-sz, sx, sx.hypot(sz).max(1e-9));
                let along = (dx * tx + dz * tz) / long;
                let moved = along * cos - dy * sin - along;
                x += moved * tx / long;
                z += moved * tz / long;
                y += (along * sin + dy * cos - dy) / 1.7;
                eye = eye.max((-d * d * 1.6).exp() * if s.size > 0.2 { 1.0 } else { 0.55 });
            }
        }
        // Back up the wind: the edges of the bands curl
        for i in 0..14 {
            let i = f64::from(i);
            let f = 2.4 + i * 0.55;
            let force = if soft { 0.030 } else { 0.0115 } / (1.0 + i * 0.10);
            const NEAR: f64 = 0.02;
            let read = |x: f64, y: f64, z: f64| n.smooth([x * f + 7.0, y * f * 1.5, z * f + i * 0.2]);
            let here = read(x, y, z);
            let gx = (read(x + NEAR, y, z) - here) / NEAR;
            let gy = (read(x, y + NEAR, z) - here) / NEAR;
            let gz = (read(x, y, z + NEAR) - here) / NEAR;
            // Turning around the slope keeps the point on the sphere
            x += (y * gz - z * gy) * force * 0.34;
            let up = y + (z * gx - x * gz) * force * 0.20;
            z += (x * gy - y * gx) * force * 0.34;
            y = up;
            let (sin, cos) = (wind(y) * 0.030).sin_cos();
            (x, z) = (x * cos - z * sin, x * sin + z * cos);
            let long = (x * x + y * y + z * z).sqrt();
            (x, y, z) = (x / long, y / long, z / long);
        }
        let from_equator = y.abs();
        let mut v = 0.52
            + 0.74 * n.smooth([3.3, y * 4.6, 1.1])
            + 0.42 * n.smooth([9.1, y * 11.0, 4.2])
            + 0.20 * n.smooth([2.7, y * 27.0, 8.8]);
        v += if soft { 0.55 } else { 0.22 } * n.cloudy([x * 3.0, y * 11.0, z * 3.0], 7)
            + 0.16 * n.cloudy([x * 7.0, y * 46.0, z * 7.0 + 3.0], 5);
        v = mix(v, 0.95, eye * 0.55);
        v = mix(v, 0.42 + 0.4 * n.cloudy(at([x, y, z], 4.0, [0.0; 3]), 5), step(0.74, 0.98, from_equator) * 0.7);
        Ground {
            color: times(ramp(&tones, unit(v)), 1.0 - 0.22 * step(0.6, 1.0, from_equator)),
            height: v * if soft { 0.004 } else { 0.007 },
            shine: 0.0,
        }
    })
}

/// A dark crust in plates, and the lava between them.
fn lava(hue: f64, strength: f64, seed: u32) -> Surface {
    let n = Noise::new(&mut Dice::new(seed));
    let k = strength.max(0.4);
    let dark = light(hue + 4.0, 0.14 * k, 0.07);
    let ash = light(hue + 14.0, 0.16 * k, 0.23);
    let heat_of = [
        (0.12, light(hue - 2.0, 0.95, 0.30)),
        (0.55, light(hue + 14.0, 1.0, 0.52)),
        (1.0, light(hue + 34.0, 1.0, 0.78)),
    ];
    Box::new(move |p| {
        let q = warped(&n, p, 0.30, 2.0, [[0.0, 0.0, 9.0], [21.0, 0.0, 0.0], [0.0, 33.0, 0.0]], 5);
        let (wide_edge, _) = n.plates(at(q, 2.6, [0.0; 3]));
        let (thin_edge, plate) = n.plates(at(q, 7.0, [4.0, 0.0, 0.0]));
        let zone = n.cloudy(at(p, 1.6, [50.0, 0.0, 0.0]), 5);
        let heat = unit(0.42 + zone * 2.3);
        let rivers = (-(wide_edge / (0.030 + 0.085 * heat)).powi(2) * 1.8).exp() * (0.45 + 0.75 * heat);
        let cracks = (-(thin_edge / 0.075).powi(2)).exp() * 0.75 * step(0.42, 0.85, heat);
        let pool = step(0.25, 0.38, zone + 0.12 * n.cloudy(at(p, 6.0, [0.0; 3]), 4));
        let glow = unit((rivers + cracks).max(pool * (0.72 + 0.6 * n.cloudy(at(p, 9.0, [0.0; 3]), 5))));
        let rough = n.ridges(at(p, 5.0, [2.0, 0.0, 0.0]), 7);
        let fine = n.cloudy(at(p, 22.0, [0.0; 3]), 4);
        let crust = times(blend(dark, ash, unit(rough * 1.1 - 0.12 + plate * 0.18)), 0.85 + 1.1 * fine + 0.2);
        Ground {
            color: blend(crust, ramp(&heat_of, glow), step(0.06, 0.40, glow)),
            height: (0.05 * rough + 0.02 * fine + 0.03 * step(0.0, 0.25, wide_edge)) * (1.0 - glow),
            shine: glow,
        }
    })
}

struct Fault {
    across: V,
    offset: f64,
    width: f64,
    force: f64,
}

/// An ice field split by long faults.
fn ice(hue: f64, strength: f64, seed: u32) -> Surface {
    const WHITE: V = [0.80, 0.88, 0.97];
    let mut dice = Dice::new(seed);
    let n = Noise::new(&mut dice);
    let k = strength.max(0.25);
    let pale = light(hue, 0.55 * k + 0.08, 0.74);
    let blue = light(hue + 4.0, 0.70 * k + 0.12, 0.42);
    let deep = light(hue + 10.0, 0.75 * k + 0.12, 0.20);
    let faults: Vec<Fault> = (0..46)
        .map(|_| Fault {
            across: dice.place(),
            offset: (dice.roll() - 0.5) * 1.1,
            width: 0.003 + 0.011 * dice.roll().powi(3),
            force: 0.35 + 0.65 * dice.roll(),
        })
        .collect();
    Box::new(move |p| {
        let q = warped(&n, p, 0.16, 2.2, [[0.0; 3], [13.0, 0.0, 0.0], [0.0, 27.0, 0.0]], 6);
        let (mut line, mut edge) = (0.0_f64, 0.0);
        for f in &faults {
            let [a, b, c] = f.across;
            let d = (q[0] * a + q[1] * b + q[2] * c - f.offset).abs() / f.width;
            if d < 6.0 {
                line = line.max((-d * d).exp() * f.force);
                edge += (-(d - 2.2).powi(2)).exp() * f.force * 0.6;
            }
        }
        let (plate_edge, _) = n.plates(at(q, 5.0, [0.0; 3]));
        let crack = (-(plate_edge / 0.028).powi(2)).exp() * 0.55;
        let sea = step(0.06, 0.30, n.cloudy(at(p, 1.5, [60.0, 0.0, 0.0]), 7));
        let fine = n.cloudy(at(p, 14.0, [0.0; 3]), 6);
        let hills = n.ridges(at(p, 4.0, [0.0, 0.0, 7.0]), 7);
        let mut color = blend(WHITE, pale, unit(0.35 + n.cloudy(at(p, 3.0, [0.0, 0.0, 5.0]), 7) * 1.7));
        color = blend(color, blue, sea * (0.55 + 0.4 * fine));
        color = blend(color, blue, crack * (0.4 + sea));
        color = blend(color, deep, line * 0.85);
        color = blend(color, WHITE, step(0.72, 0.93, p[1].abs() + fine * 0.22));
        Ground {
            color: times(color, 0.93 + 0.5 * fine),
            height: 0.020 * hills * (1.0 - sea * 0.7) + 0.012 * edge - 0.028 * line - 0.010 * crack + 0.006 * fine,
            shine: 0.35 + 0.45 * sea,
        }
    })
}

/// Sand, canyons, dunes and a few craters.
fn desert(hue: f64, strength: f64, seed: u32) -> Surface {
    let mut dice = Dice::new(seed);
    let n = Noise::new(&mut dice);
    let k = strength.max(0.3);
    let dark = light(hue - 12.0, 0.62 * k, 0.16);
    let pale = light(hue + 14.0, 0.56 * k, 0.74);
    let sands = [(-0.30, dark), (-0.08, light(hue - 6.0, 0.68 * k, 0.33)), (0.07, light(hue + 2.0, 0.64 * k, 0.52)), (0.32, pale)];
    let pits = Craters::new(&mut dice, 260, 0.012, 0.13, 2.4);
    Box::new(move |p| {
        let q = warped(&n, p, 0.42, 1.5, [[0.0, 0.0, 3.0], [17.0, 0.0, 0.0], [0.0, 29.0, 0.0]], 6);
        let h = n.cloudy(at(q, 1.5, [0.0; 3]), 9);
        let wall = (1.0 - n.smooth([q[0] * 1.25 + 8.0, q[1] * 1.9, q[2] * 1.25]).abs() * 8.5).max(0.0);
        let rift = wall.powf(1.6) * step(-0.15, 0.12, n.smooth(at(p, 1.1, [5.0, 0.0, 0.0])));
        let layers = (h * 46.0 + rift * 9.0).sin() * 0.5 + 0.5;
        let flats = 1.0 - step(-0.02, 0.10, h);
        let dune = (p[1] * 150.0 + n.cloudy(at(p, 5.0, [0.0; 3]), 5) * 34.0).sin() * 0.5 + 0.5;
        let fine = n.cloudy(at(p, 20.0, [0.0; 3]), 5);
        let dust = n.cloudy(at(p, 2.2, [44.0, 0.0, 0.0]), 7);
        let (pit, ray) = pits.at(p);
        let mut color = blend(ramp(&sands, h + dust * 0.35), dark, rift * 0.72);
        color = blend(color, pale, layers * 0.22 * step(0.02, 0.15, h) + ray * 0.25);
        color = blend(color, pale, flats * dune * 0.16);
        let cap = step(0.955, 0.982, p[1].abs() + dust * 0.06);
        Ground {
            color: blend(times(color, 0.92 + 0.72 * fine), [0.86, 0.86, 0.88], cap),
            height: 0.085 * h - 0.055 * rift + 0.0035 * layers * rift + 0.0022 * dune * flats + 0.007 * fine + 0.05 * pit,
            shine: 0.0,
        }
    })
}

/// Bare rock, two tones of ground and thousands of craters.
fn moon(hue: f64, strength: f64, seed: u32) -> Surface {
    let mut dice = Dice::new(seed);
    let n = Noise::new(&mut dice);
    let dark = light(hue, 0.20 * strength + 0.02, 0.20);
    let mid = light(hue, 0.18 * strength + 0.02, 0.42);
    let pale = light(hue + 10.0, 0.16 * strength + 0.02, 0.66);
    let big = Craters::new(&mut dice, 90, 0.07, 0.30, 2.0);
    let small = Craters::new(&mut dice, 2600, 0.010, 0.07, 2.6);
    Box::new(move |p| {
        let sea = step(0.03, 0.16, n.cloudy(at(p, 1.3, [9.0, 0.0, 0.0]), 7));
        let ((a, big_rays), (b, small_rays)) = (big.at(p), small.at(p));
        let h = n.cloudy(at(p, 3.2, [0.0; 3]), 8);
        let fine = n.cloudy(at(p, 24.0, [0.0; 3]), 5);
        let mut color = blend(blend(mid, pale, unit(0.35 + h * 1.5)), dark, sea * 0.78);
        color = blend(color, pale, unit(big_rays * 0.8 + small_rays * 0.55));
        Ground {
            color: times(color, 0.94 + 0.55 * fine + a * 0.9 + b * 1.5),
            height: 0.11 * a * (1.0 - sea * 0.35) + 0.075 * b + 0.028 * h * (1.0 - sea * 0.7) + 0.006 * fine,
            shine: 0.0,
        }
    })
}

#[derive(Clone, Copy)]
struct Crater {
    center: V,
    size: f64,
    /// Young enough to keep its bright rays
    fresh: bool,
    worn: f64,
    shift: f64,
}

/// Craters sorted by boxes: only those around a point are looked at.
struct Craters(Vec<Vec<Crater>>);

impl Craters {
    /// Boxes along each side, with a margin for the craters that stick out.
    const SIDE: usize = 28;

    fn cell(v: f64) -> usize {
        ((v + 1.0) * 7.0 + 7.0).clamp(0.0, (Self::SIDE - 1) as f64) as usize
    }

    fn index(x: usize, y: usize, z: usize) -> usize {
        (x * Self::SIDE + y) * Self::SIDE + z
    }

    fn new(dice: &mut Dice, count: usize, least: f64, most: f64, rarity: f64) -> Self {
        let mut boxes = vec![Vec::new(); Self::SIDE.pow(3)];
        for _ in 0..count {
            let center = dice.place();
            let size = least + (most - least) * dice.roll().powf(rarity * 2.2);
            let fresh = dice.roll() > 0.90;
            let crater = Crater { center, size, fresh, worn: 0.45 + 0.55 * dice.roll(), shift: dice.roll() * 50.0 };
            let reach = size * if fresh { 3.2 } else { 1.6 };
            let [xs, ys, zs] = center.map(|v| Self::cell(v - reach)..=Self::cell(v + reach));
            for x in xs {
                for y in ys.clone() {
                    for z in zs.clone() {
                        boxes[Self::index(x, y, z)].push(crater);
                    }
                }
            }
        }
        Self(boxes)
    }

    /// Relief, and bright rays around the young ones.
    fn at(&self, [x, y, z]: V) -> (f64, f64) {
        let (mut height, mut ray) = (0.0, 0.0_f64);
        for c in &self.0[Self::index(Self::cell(x), Self::cell(y), Self::cell(z))] {
            let (dx, dy, dz) = (x - c.center[0], y - c.center[1], z - c.center[2]);
            let d = (dx * dx + dy * dy + dz * dz).sqrt() / c.size;
            if d < 1.6 {
                let bowl = if d < 1.0 { -(1.0 - d * d) * 0.85 } else { 0.0 };
                let apron = if d > 1.0 { (-(d - 1.0) * 5.0).exp() * 0.16 } else { 0.0 };
                let rim = (-((d - 1.0) / 0.16).powi(2)).exp() * 0.42 + apron;
                let peak = if c.size > 0.12 && d < 0.22 { (1.0 - d / 0.22) * 0.32 } else { 0.0 };
                height += (bowl.max(-0.62) + rim + peak) * c.worn * (c.size * 9.0 + 0.25).min(1.0);
            }
            if c.fresh && d < 3.2 {
                let angle = dy.atan2(dx * c.center[2] - dz * c.center[0]);
                let spokes = ((angle * 7.0 + c.shift).sin() * (angle * 17.0 + c.shift * 2.0).sin()).max(0.0);
                ray = ray.max(unit(1.15 - d / 3.2) * (0.35 + 0.65 * spokes));
            }
        }
        (height, ray)
    }
}
