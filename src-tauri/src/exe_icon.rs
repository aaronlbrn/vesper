//! The cover of a game that no shop knows: the icon of its own program, on its colours.

use crate::stores::manual::{is_lnk_path, main_exes_in, resolve_lnk_shortcut};
use crate::stores::{DetectedGame, LaunchTarget};
use crate::switcher::process_path_matches_folder;
use std::path::{Path, PathBuf};
use std::thread;

const WIDTH: u32 = 600;
const HEIGHT: u32 = 900;
/// Middle of the icon, above the middle of the cover: the page writes the name of the game at the bottom
const MIDDLE: u32 = 380;
const LARGEST: u32 = 256;
/// Beyond that, a small icon would only be a blur
const MOST_ENLARGED: u32 = 3;
/// Programs of one folder looked at before giving up
const MOST_TRIED: usize = 4;

/// A square picture, rows of blue, green, red and opacity, the colours already multiplied by the opacity.
struct Icon {
    side: u32,
    pixels: Vec<u8>,
}

impl Icon {
    fn dots(&self) -> impl Iterator<Item = [f32; 4]> + '_ {
        self.pixels.as_chunks::<4>().0.iter().map(|dot| dot.map(|v| f32::from(v) / 255.0))
    }
}

/// The cover, as a JPEG file. `None` when the program of the game is not known, or has no icon.
pub fn cover_of(game: &DetectedGame) -> Option<Vec<u8>> {
    let game = game.clone();
    // On its own thread: a shortcut and a picture are not read under the same rules of Windows
    thread::spawn(move || {
        let icon = find_icon(&game)?;
        let file = std::env::temp_dir().join(format!("vesper_icon_{}_{:?}.jpg", std::process::id(), thread::current().id()));
        let written = crate::art_copies::write_jpeg(&draw(&icon), (WIDTH, HEIGHT), &file);
        let bytes = written.ok().and_then(|()| std::fs::read(&file).ok());
        let _ = std::fs::remove_file(&file);
        bytes
    })
    .join()
    .ok()
    .flatten()
}

fn find_icon(game: &DetectedGame) -> Option<Icon> {
    // Its program is the emulator, the same for all the games of a console
    if crate::emulation::is_emulated(&game.store_id) {
        return None;
    }
    let launched = match &game.launch_target {
        LaunchTarget::Executable { path, .. } => program_behind(Path::new(path)),
        LaunchTarget::ProtocolUri { .. } => None,
    };
    // Chosen by the player: this is the game, and its folder may hold others
    if game.store_id == "manual" || game.id.starts_with("steam:shortcut_") {
        return native::icon_of(&launched?);
    }
    // Outside the folder of the game, it is the launcher of the shop
    launched
        .filter(|exe| process_path_matches_folder(&exe.to_string_lossy(), &game.install_dir))
        .and_then(|exe| native::icon_of(&exe))
        .or_else(|| main_exes_in(Path::new(&game.install_dir)).iter().take(MOST_TRIED).find_map(|exe| native::icon_of(exe)))
}

fn program_behind(path: &Path) -> Option<PathBuf> {
    if is_lnk_path(path) {
        return resolve_lnk_shortcut(path).ok().map(|link| PathBuf::from(link.target_path));
    }
    Some(path.to_path_buf())
}

/// Side of the icon on the cover.
fn shown_side(side: u32) -> u32 {
    (side * MOST_ENLARGED).min(LARGEST)
}

/// Hue (0 to 1), how colourful and how light an icon is, both from 0 to 1.
fn colours_of(icon: &Icon) -> (f32, f32, f32) {
    let (mut sum, mut vivid, mut light, mut seen) = ([0.0f32; 3], 0.0, 0.0, 0.0);
    for [b, g, r, a] in icon.dots() {
        let spread = r.max(g).max(b) - r.min(g).min(b);
        // The grey parts say nothing of the colour
        for (total, v) in sum.iter_mut().zip([r, g, b]) {
            *total += v * spread;
        }
        vivid += spread;
        light += 0.2126 * r + 0.7152 * g + 0.0722 * b;
        seen += a;
    }
    let seen = seen.max(1.0);
    let [r, g, b] = sum;
    let (top, low) = (r.max(g).max(b), r.min(g).min(b));
    let spread = top - low;
    let sixth = if spread <= f32::EPSILON {
        return (0.6, 0.0, light / seen);
    } else if top == r {
        (g - b) / spread
    } else if top == g {
        (b - r) / spread + 2.0
    } else {
        (r - g) / spread + 4.0
    };
    ((sixth / 6.0).rem_euclid(1.0), (vivid / seen * 2.5).min(1.0), light / seen)
}

/// Red, green and blue of a colour given as on a web page.
fn hsl(hue: f32, saturation: f32, lightness: f32) -> [f32; 3] {
    let reach = saturation * lightness.min(1.0 - lightness);
    [0.0, 8.0, 4.0].map(|n| {
        let k = (n + hue * 12.0) % 12.0;
        lightness - reach * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    })
}

fn mix(from: [f32; 3], to: [f32; 3], share: f32) -> [f32; 3] {
    std::array::from_fn(|i| from[i] + (to[i] - from[i]) * share)
}

/// Rows of blue, green and red. The icon must already have the size it is shown at.
fn draw(icon: &Icon) -> Vec<u8> {
    let (hue, vivid, light) = colours_of(icon);
    let tint = |saturation: f32, lightness: f32| hsl(hue, saturation * vivid.max(0.15), lightness);
    let (top, bottom) = (tint(0.42, 0.24), tint(0.36, 0.09));
    // A black icon would be lost on a dark cover
    let (halo, strength) = if light < 0.22 { (tint(0.3, 0.72), 0.85) } else { (tint(0.55, 0.42), 0.6) };

    let (left, above) = ((WIDTH - icon.side) / 2, MIDDLE - icon.side / 2);
    let inside = |v: u32, from: u32| v.checked_sub(from).filter(|v| *v < icon.side);
    let mut out = Vec::with_capacity((WIDTH * HEIGHT * 3) as usize);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let slope = (x as f32 / WIDTH as f32 * 0.3 + y as f32 / HEIGHT as f32 * 0.7).min(1.0);
            let (dx, dy) = (x as f32 - WIDTH as f32 / 2.0, y as f32 - MIDDLE as f32);
            let near = (1.0 - (dx * dx + dy * dy).sqrt() / 360.0).max(0.0);
            let mut colour = mix(mix(top, bottom, slope), halo, near * near * (3.0 - 2.0 * near) * strength);
            if let (Some(ix), Some(iy)) = (inside(x, left), inside(y, above)) {
                let i = ((iy * icon.side + ix) * 4) as usize;
                let [b, g, r, a] = [0, 1, 2, 3].map(|n| f32::from(icon.pixels[i + n]) / 255.0);
                colour = std::array::from_fn(|n| [r, g, b][n] + colour[n] * (1.0 - a));
            }
            // A little noise: a dark gradient would show its steps on a TV
            let noise = (x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77)).wrapping_mul(0xC2B2_AE3D) >> 16;
            let noise = noise as f32 / 65535.0 - 0.5;
            for v in [colour[2], colour[1], colour[0]] {
                out.push((v * 255.0 + noise + 0.5).clamp(0.0, 255.0) as u8);
            }
        }
    }
    out
}

/// Place of the largest picture in a group of icons: its number, and its side.
fn largest_in(group: &[u8]) -> Option<(u16, u32)> {
    let word = |bytes: &[u8], i: usize| u16::from_le_bytes([bytes[i], bytes[i + 1]]);
    let count = usize::from(word(group.get(..6)?, 4));
    group[6..]
        .as_chunks::<14>()
        .0
        .iter()
        .take(count)
        .map(|entry| {
            // 256 does not fit in one byte: it is written 0
            let side = if entry[0] == 0 { 256 } else { u32::from(entry[0]) };
            (word(entry, 12), side, word(entry, 6))
        })
        .max_by_key(|(_, side, bits)| (*side, *bits))
        .map(|(id, side, _)| (id, side))
}

#[cfg(windows)]
mod native {
    use super::{largest_in, shown_side, Icon};
    use std::path::Path;
    use windows::core::{Result, BOOL, HSTRING, PCWSTR};
    use windows::Win32::Foundation::{FreeLibrary, HMODULE};
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
    use windows::Win32::System::LibraryLoader::*;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateIconFromResourceEx, DestroyIcon, HICON, LR_DEFAULTCOLOR, RT_GROUP_ICON, RT_ICON,
    };

    /// Version of the format of icons, the only one there is
    const ICON_VERSION: u32 = 0x0003_0000;

    /// The icon Windows shows for this program, at the size it has on the cover. Nothing of the program is run.
    pub fn icon_of(exe: &Path) -> Option<Icon> {
        unsafe {
            let as_data = LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE;
            let module = LoadLibraryExW(&HSTRING::from(exe.as_os_str()), None, as_data).ok()?;
            let mut icon: Option<(HICON, u32)> = None;
            // Stopping after the first one counts as an error
            let _ = EnumResourceNamesW(Some(module), RT_GROUP_ICON, Some(first_group), &raw mut icon as isize);
            let _ = FreeLibrary(module);
            let (handle, side) = icon?;
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let drawn = pixels_of(handle, shown_side(side));
            let _ = DestroyIcon(handle);
            drawn.ok().filter(|icon| icon.pixels.iter().skip(3).step_by(4).any(|a| *a > 0))
        }
    }

    unsafe extern "system" fn first_group(module: HMODULE, _: PCWSTR, name: PCWSTR, found: isize) -> BOOL {
        let found = &mut *(found as *mut Option<(HICON, u32)>);
        *found = read(module, name, RT_GROUP_ICON).and_then(largest_in).and_then(|(id, side)| {
            let picture = read(module, PCWSTR(id as usize as *const u16), RT_ICON)?;
            let side_px = side as i32;
            let handle = CreateIconFromResourceEx(picture, true, ICON_VERSION, side_px, side_px, LR_DEFAULTCOLOR).ok()?;
            Some((handle, side))
        });
        false.into()
    }

    /// Lives as long as the module.
    unsafe fn read<'a>(module: HMODULE, name: PCWSTR, kind: PCWSTR) -> Option<&'a [u8]> {
        let place = FindResourceW(Some(module), name, kind);
        if place.is_invalid() {
            return None;
        }
        let size = SizeofResource(Some(module), place) as usize;
        let start = LockResource(LoadResource(Some(module), place).ok()?) as *const u8;
        (!start.is_null() && size > 0).then(|| std::slice::from_raw_parts(start, size))
    }

    unsafe fn pixels_of(handle: HICON, side: u32) -> Result<Icon> {
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let original = factory.CreateBitmapFromHICON(handle)?;
        // Colours multiplied by the opacity: the invisible pixels do not bleed into the edges
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &original,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(&converter, side, side, WICBitmapInterpolationModeHighQualityCubic)?;
        let mut pixels = vec![0u8; (side * side * 4) as usize];
        scaler.CopyPixels(std::ptr::null(), side * 4, &mut pixels)?;
        Ok(Icon { side, pixels })
    }
}

#[cfg(not(windows))]
mod native {
    use super::Icon;
    use std::path::Path;

    pub fn icon_of(_exe: &Path) -> Option<Icon> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(side: u32, dot: [u8; 4]) -> Icon {
        Icon { side, pixels: dot.repeat((side * side) as usize) }
    }

    /// Red, green and blue at this place of the cover
    fn at(cover: &[u8], x: u32, y: u32) -> [u8; 3] {
        let i = ((y * WIDTH + x) * 3) as usize;
        [cover[i + 2], cover[i + 1], cover[i]]
    }

    #[test]
    fn the_icon_is_in_the_middle_of_its_own_colours() {
        let cover = draw(&plain(200, [30, 30, 220, 255]));
        assert_eq!(cover.len(), (WIDTH * HEIGHT * 3) as usize);
        let [r, g, b] = at(&cover, WIDTH / 2, MIDDLE);
        assert!(r > 215 && g < 35 && b < 35, "{r} {g} {b}");
        for (x, y) in [(10, 10), (WIDTH / 2, 150), (WIDTH - 10, HEIGHT - 10)] {
            let [r, g, b] = at(&cover, x, y);
            assert!(r > g && r > b && r < 160, "reddish and dark: {r} {g} {b}");
        }
    }

    #[test]
    fn a_black_icon_is_still_seen() {
        let brightness = |dot| {
            let cover = draw(&plain(100, dot));
            at(&cover, WIDTH / 2, MIDDLE - 60).iter().map(|v| u32::from(*v)).sum::<u32>()
        };
        assert!(brightness([0, 0, 0, 255]) > brightness([200, 200, 200, 255]) + 150);
    }

    #[test]
    fn a_grey_icon_does_not_get_a_bright_colour() {
        let cover = draw(&plain(100, [128, 128, 128, 255]));
        let corner = at(&cover, 5, 5);
        assert!(corner.iter().max().unwrap() - corner.iter().min().unwrap() < 20, "{corner:?}");
    }

    #[test]
    fn a_small_icon_is_not_enlarged_too_much() {
        assert_eq!([16, 32, 48, 128, 256].map(shown_side), [48, 96, 144, 256, 256]);
    }

    #[test]
    fn the_largest_picture_of_the_group_is_taken() {
        let entry = |side: u8, bits: u8, id: u8| [side, side, 0, 0, 1, 0, bits, 0, 0, 0, 0, 0, id, 0];
        let group = |entries: &[[u8; 14]]| [&[0, 0, 1, 0, entries.len() as u8, 0][..], &entries.concat()].concat();
        assert_eq!(largest_in(&group(&[entry(32, 32, 1), entry(0, 32, 2), entry(48, 32, 3)])), Some((2, 256)));
        assert_eq!(largest_in(&group(&[entry(32, 8, 1), entry(32, 32, 2)])), Some((2, 32)));
        // Cut short, empty or lying about its size
        assert_eq!(largest_in(&[0, 0, 1]), None);
        assert_eq!(largest_in(&group(&[])), None);
        assert_eq!(largest_in(&[0, 0, 1, 0, 9, 0, 32, 32]), None);
    }

    #[cfg(windows)]
    mod real {
        use super::*;

        fn game(id: &str, install_dir: &Path, exe: &Path) -> DetectedGame {
            let entry = crate::settings::ManualGameEntry {
                id: id.into(),
                title: "Inconnu".into(),
                exe_path: exe.to_string_lossy().into(),
                arguments: None,
                working_dir: None,
                cover_path: None,
                install_dir: Some(install_dir.to_string_lossy().into()),
            };
            let mut game = crate::stores::manual::manual_entry_to_detected_game(&entry);
            game.store_id = id.split(':').next().unwrap().into();
            game
        }

        #[test]
        fn the_icon_of_a_program_of_windows_becomes_a_cover() {
            let explorer = Path::new(&std::env::var("WINDIR").unwrap()).join("explorer.exe");
            let elsewhere = std::env::temp_dir().join("vesper_no_such_folder");
            let bytes = cover_of(&game("manual:a", &elsewhere, &explorer)).unwrap();
            assert_eq!(crate::art_copies::drawn::read(&bytes).size, (WIDTH, HEIGHT));
            // The launcher of a shop, or an emulator, is not the game
            assert!(cover_of(&game("riot:a", &elsewhere, &explorer)).is_none());
            assert!(cover_of(&game("emu-snes:a", &elsewhere, &explorer)).is_none());
        }

        #[test]
        fn a_program_without_icon_or_gone_has_no_cover() {
            let dir = std::env::temp_dir().join(format!("vesper_exe_icon_{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let fake = dir.join("jeu.exe");
            std::fs::write(&fake, b"MZ, but nothing more").unwrap();
            assert!(cover_of(&game("manual:a", &dir, &fake)).is_none());
            assert!(cover_of(&game("manual:a", &dir, &dir.join("parti.exe"))).is_none());
            // Started by its shop: the program is found in its folder
            let mut started = game("epic:a", &dir, &fake);
            started.launch_target = LaunchTarget::ProtocolUri { uri: "com.epicgames.launcher://apps/a".into() };
            assert!(cover_of(&started).is_none());
            std::fs::copy(Path::new(&std::env::var("WINDIR").unwrap()).join("explorer.exe"), dir.join("vrai.exe")).unwrap();
            assert!(cover_of(&started).is_some());
            std::fs::remove_dir_all(&dir).unwrap();
        }

        /// `cargo test -- --ignored draws_the_covers_of`, with programs separated by `;` in VESPER_EXES
        #[test]
        #[ignore = "to look at the result"]
        fn draws_the_covers_of_these_programs() {
            let to = PathBuf::from(std::env::var("VESPER_OUT").unwrap());
            for exe in std::env::var("VESPER_EXES").unwrap().split(';').map(Path::new) {
                let name = exe.file_stem().unwrap().to_string_lossy().into_owned();
                match cover_of(&game("manual:a", &to, exe)) {
                    Some(bytes) => std::fs::write(to.join(format!("{name}.jpg")), bytes).unwrap(),
                    None => println!("{name}: no icon"),
                }
            }
        }
    }
}
