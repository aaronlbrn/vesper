//! A finished game becomes a planet. Its maps (colours, then relief and shine) are made once, the first time the
//! page asks for them, and kept: the page only has to light them.
//!
//! The name says everything about the planet, `lava-14-100-1a2b`: kind, hue, strength of the colour, seed. The page
//! chooses it once for a game. Served as `vesper-art/planet/<name>-color` and `-data`, see `artwork_protocol.rs`.

mod noise;
mod worlds;

use noise::unit;
use std::f64::consts::{PI, TAU};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use worlds::{Kind, Surface, World};

/// In the name of the files. To change, here and in planet-painter.ts, when the same recipe no longer gives the same maps.
const VERSION: u32 = 1;
/// On a 4K television, the planet in the middle is 1000 pixels wide.
const WIDTH: usize = 1536;
const HEIGHT: usize = WIDTH / 2;
const COLOR: &str = "color";
const DATA: &str = "data";

struct Maps {
    /// Blue, green, red
    color: Vec<u8>,
    /// Shine, slope to the north, slope to the east
    data: Vec<u8>,
}

fn dir() -> PathBuf {
    crate::settings::data_dir().join("planets")
}

fn world_of(name: &str) -> Option<World> {
    let mut parts = name.split('-');
    let kind = match parts.next()? {
        "earth" => Kind::Earth,
        "giant" => Kind::Giant,
        "lava" => Kind::Lava,
        "ice" => Kind::Ice,
        "desert" => Kind::Desert,
        "moon" => Kind::Moon,
        "mist" => Kind::Mist,
        _ => return None,
    };
    let number = |text: &str, most: u16| text.parse().ok().filter(|n: &u16| *n <= most && n.to_string() == text);
    let hue = number(parts.next()?, 359)?;
    let strength = number(parts.next()?, 100)?;
    let text = parts.next()?;
    let seed = u32::from_str_radix(text, 16).ok().filter(|seed| format!("{seed:x}") == text)?;
    parts.next().is_none().then_some(World { kind, hue, strength, seed })
}

/// The map behind `<planet>-color` or `<planet>-data`, made now if it never was.
pub fn file_of(name: &str) -> Option<PathBuf> {
    file_in(&dir(), name)
}

fn file_in(dir: &Path, name: &str) -> Option<PathBuf> {
    let (planet, map) = name.rsplit_once('-').filter(|(_, map)| [COLOR, DATA].contains(map))?;
    let world = world_of(planet)?;
    let file = |map: &str| dir.join(format!("{planet}-{map}-{VERSION}.jpg"));
    let wanted = file(map);
    if wanted.is_file() {
        return Some(wanted);
    }
    // One planet at a time, already on several cores. The other map is asked for at the same moment: it waits here
    static MAKING: Mutex<()> = Mutex::new(());
    let _making = MAKING.lock().unwrap_or_else(|e| e.into_inner());
    if !wanted.is_file() {
        let maps = make(&worlds::surface(world), WIDTH, HEIGHT);
        for (map, pixels) in [(COLOR, &maps.color), (DATA, &maps.data)] {
            if let Err(err) = write(&file(map), pixels) {
                crate::logs::error(format!("Planète non enregistrée : {err}"));
                return None;
            }
        }
    }
    Some(wanted)
}

fn write(to: &Path, pixels: &[u8]) -> Result<(), String> {
    let text = |e: std::io::Error| e.to_string();
    fs::create_dir_all(to.parent().unwrap_or(to)).map_err(text)?;
    let partial = to.with_extension("part");
    crate::art_copies::write_jpeg(pixels, (WIDTH as u32, HEIGHT as u32), &partial)?;
    fs::rename(&partial, to).map_err(text)
}

/// Runs `line` for each row, on half of the processor.
fn by_rows<T: Send>(rows: &mut [T], width: usize, line: impl Fn(usize, &mut [T]) + Sync) {
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 8);
    let waiting = Mutex::new(rows.chunks_mut(width).enumerate());
    std::thread::scope(|scope| {
        for _ in 0..cores {
            scope.spawn(|| loop {
                let next = waiting.lock().unwrap_or_else(|e| e.into_inner()).next();
                let Some((j, row)) = next else { return };
                line(j, row);
            });
        }
    });
}

fn byte(v: f64) -> u8 {
    (255.0 * v).round() as u8
}

fn make(surface: &Surface, width: usize, height: usize) -> Maps {
    let north = |j: usize| PI * (0.5 - (j as f64 + 0.5) / height as f64);
    let mut ground = vec![([0u8; 3], 0.0f64, 0.0f64); width * height];
    by_rows(&mut ground, width, |j, row| {
        let (y, wide) = north(j).sin_cos();
        for (i, spot) in row.iter_mut().enumerate() {
            let around = TAU * (i as f64 + 0.5) / width as f64;
            let here = surface([wide * around.cos(), y, wide * around.sin()]);
            let [r, g, b] = here.color.map(|v| byte(unit(v).powf(1.0 / 2.2)));
            *spot = ([b, g, r], here.height, unit(here.shine));
        }
    });
    let mut data = Vec::with_capacity(width * height * 3);
    for j in 0..height {
        let dx = TAU * north(j).cos().max(0.12) / width as f64;
        let dy = PI / height as f64;
        let row = |j: usize| &ground[j * width..(j + 1) * width];
        let (above, here, below) = (row(j.saturating_sub(1)), row(j), row((j + 1).min(height - 1)));
        for i in 0..width {
            let east = (here[(i + 1) % width].1 - here[(i + width - 1) % width].1) / (2.0 * dx);
            let up = (above[i].1 - below[i].1) / (2.0 * dy);
            let slope = |v: f64| byte(0.5 + 0.5 * (v * 1.1).tanh());
            data.extend([byte(here[i].2), slope(up), slope(east)]);
        }
    }
    Maps { color: ground.iter().flat_map(|spot| spot.0).collect(), data }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KINDS: [&str; 7] = ["earth", "giant", "lava", "ice", "desert", "moon", "mist"];

    fn small(name: &str) -> Maps {
        make(&worlds::surface(world_of(name).unwrap()), 128, 64)
    }

    #[test]
    fn a_name_is_the_whole_planet_and_nothing_else() {
        assert!(world_of("lava-14-100-1a2b").is_some());
        assert!(world_of("moon-0-0-0").is_some());
        for refused in [
            "", "lava", "lava-14-100", "lava-14-100-", "sun-14-100-1a2b", "lava-360-100-1a2b", "lava-14-101-1a2b",
            "lava-014-100-1a2b", "lava-+14-100-1a2b", "lava-14-100-1A2B", "lava-14-100-01a2b", "lava-14-100-1a2b3c4d5",
            "lava-14-100-1a2b-x", "../lava-14-100-1a2b", "lava-14-100-..\\1a2b",
        ] {
            assert!(world_of(refused).is_none(), "{refused}");
        }
    }

    #[test]
    fn a_planet_is_always_the_same_and_never_flat() {
        for kind in KINDS {
            let maps = small(&format!("{kind}-210-70-1a2b"));
            let again = small(&format!("{kind}-210-70-1a2b"));
            assert!(maps.color == again.color && maps.data == again.data, "{kind}");
            assert!(maps.color != small(&format!("{kind}-210-70-1a2c")).color, "{kind}: another game, another planet");
            for channel in 0..3 {
                let values = || maps.color.iter().skip(channel).step_by(3);
                let spread = values().max().unwrap() - values().min().unwrap();
                assert!(spread > 25, "{kind}: {spread}");
            }
            // The clouds of a gas giant barely stand out
            assert!(maps.data.iter().skip(1).step_by(3).any(|slope| slope.abs_diff(128) > 2), "{kind} has no relief");
        }
    }

    #[test]
    fn the_map_closes_on_itself() {
        let (width, height) = (128, 64);
        for kind in KINDS {
            let maps = small(&format!("{kind}-30-80-77"));
            let apart = |a: usize, b: usize| -> f64 {
                let far = |j: usize| (0..3).map(|c| maps.color[(j * width + a) * 3 + c].abs_diff(maps.color[(j * width + b) * 3 + c]) as f64).sum::<f64>();
                (0..height).map(far).sum()
            };
            let inside = (0..width - 1).map(|i| apart(i, i + 1)).fold(0.0, f64::max);
            assert!(apart(width - 1, 0) <= inside * 1.2, "{kind}: the two edges do not meet");
        }
    }

    #[cfg(windows)]
    #[test]
    fn both_maps_are_made_once_then_kept() {
        let dir = std::env::temp_dir().join(format!("vesper_planets_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for refused in ["moon-20-30-7", "moon-20-30-7-shape", "color", "../moon-20-30-7-color"] {
            assert!(file_in(&dir, refused).is_none(), "{refused}");
        }
        assert!(!dir.exists());

        let color = file_in(&dir, "moon-20-30-7-color").unwrap();
        let kept: Vec<_> = fs::read_dir(&dir).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
        assert_eq!(kept.len(), 2, "{kept:?}");
        let made = fs::metadata(&color).unwrap().modified().unwrap();
        let bytes = fs::read(&color).unwrap();
        assert_eq!(crate::art_copies::drawn::read(&bytes).size, (WIDTH as u32, HEIGHT as u32));
        let frame = bytes.windows(2).position(|marker| marker == [0xFF, 0xC0]).unwrap();
        assert_eq!(bytes[frame + 11], 0x11, "colours are kept at full size");
        assert!(file_in(&dir, "moon-20-30-7-data").unwrap().is_file());
        assert_eq!(file_in(&dir, "moon-20-30-7-color").unwrap(), color);
        assert_eq!(fs::metadata(&color).unwrap().modified().unwrap(), made);
        fs::remove_dir_all(&dir).unwrap();
    }
}
