//! Pictures of the shops can be 7,000 pixels wide, for a logo shown on 1,000 at most: the page then spends its
//! time and its memory on what nobody sees. A smaller copy is made once, in the background, and served from
//! then on. The original is only ever read; it is served as long as its copy is not ready.

use crate::covers::ArtKind;
use crate::emulation::fnv1a_64;
use crate::stores::MAX_COVER_BYTES;
use std::collections::{HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

const LOGO_WIDTH: u32 = 1400;
const HERO_WIDTH: u32 = 3840;
const POSTER_HEIGHT: u32 = 1000;
const TILE_HEIGHT: u32 = 640;
const EXTENSIONS: [&str; 2] = ["png", "jpg"];

/// Size of the copy, `None` when the original is not larger than needed.
fn smaller(kind: ArtKind, (width, height): (u32, u32)) -> Option<(u32, u32)> {
    let (long, limit) = match kind {
        ArtKind::Logo => (width, LOGO_WIDTH),
        ArtKind::Hero => (width, HERO_WIDTH),
        ArtKind::Poster => (height, POSTER_HEIGHT),
        ArtKind::Square | ArtKind::Tile => (height, TILE_HEIGHT),
    };
    let scaled = |side: u32| {
        let exact = u64::from(side) * u64::from(limit) + u64::from(long) / 2;
        ((exact / u64::from(long)) as u32).max(1)
    };
    (long > limit).then(|| (scaled(width), scaled(height)))
}

/// Size written at the beginning of a picture, without decoding it.
fn dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let at = |i: usize, len: usize| bytes.get(i..i + len);
    let big = |i: usize, len: usize| Some(at(i, len)?.iter().fold(0u32, |n, b| n << 8 | u32::from(*b)));
    let little = |i: usize, len: usize| Some(at(i, len)?.iter().rev().fold(0u32, |n, b| n << 8 | u32::from(*b)));

    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some((big(16, 4)?, big(20, 4)?));
    }
    if bytes.starts_with(b"BM") {
        // The height is negative when the rows go down
        return Some((little(18, 4)?, (little(22, 4)? as i32).unsigned_abs()));
    }
    if bytes.starts_with(b"RIFF") && at(8, 4)? == b"WEBP" {
        return match at(12, 4)? {
            b"VP8X" => Some((little(24, 3)? + 1, little(27, 3)? + 1)),
            b"VP8L" => {
                let both = little(21, 4)?;
                Some(((both & 0x3FFF) + 1, (both >> 14 & 0x3FFF) + 1))
            }
            b"VP8 " => Some((little(26, 2)? & 0x3FFF, little(28, 2)? & 0x3FFF)),
            _ => None,
        };
    }
    if bytes.starts_with(b"\xFF\xD8") {
        let mut i = 2;
        loop {
            match (*bytes.get(i)?, *bytes.get(i + 1)?) {
                // Padding before a marker
                (0xFF, 0xFF) => i += 1,
                // Start of a frame. C4, C8 and CC share the range but are something else
                (0xFF, 0xC0..=0xCF) if !matches!(bytes[i + 1], 0xC4 | 0xC8 | 0xCC) => {
                    return Some((big(i + 7, 2)?, big(i + 5, 2)?));
                }
                (0xFF, _) => i += 2 + big(i + 2, 2)? as usize,
                _ => return None,
            }
        }
    }
    None
}

#[derive(Debug, Clone)]
struct Job {
    original: PathBuf,
    kind: ArtKind,
    /// Without extension
    stem: String,
}

#[derive(Default)]
struct Work {
    waiting: VecDeque<Job>,
    /// Stems waiting or being made
    pending: HashSet<String>,
    /// Stems of the pictures better left as they are
    refused: HashSet<String>,
    running: bool,
}

/// Smaller copies kept in one folder.
#[derive(Clone)]
pub struct Copies {
    dir: PathBuf,
    work: Arc<Mutex<Work>>,
}

impl Default for Copies {
    fn default() -> Self {
        Self::new(crate::covers::covers_cache_dir().join("reduced"))
    }
}

impl Copies {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir, work: Default::default() }
    }

    /// The name changes with the original, and with the sizes above.
    fn stem(original: &Path, version: &str, kind: ArtKind) -> String {
        let version = match kind {
            ArtKind::Square | ArtKind::Tile => format!("{version} {TILE_HEIGHT}"),
            _ => format!("{version} {kind:?} {LOGO_WIDTH} {HERO_WIDTH} {POSTER_HEIGHT}"),
        };
        format!("{}-{:016x}", Self::family(original, kind), fnv1a_64(version.as_bytes()))
    }

    /// Common to every copy of one original. A background has two at once: the whole of it, and its tile.
    fn family(original: &Path, kind: ArtKind) -> String {
        let mut name = original.as_os_str().as_encoded_bytes().to_vec();
        if kind == ArtKind::Tile {
            name.extend_from_slice(b"|tile");
        }
        format!("{:016x}", fnv1a_64(&name))
    }

    /// The copy of this very version of the original, once made.
    pub fn find(&self, original: &Path, version: &str, kind: ArtKind) -> Option<PathBuf> {
        let stem = Self::stem(original, version, kind);
        EXTENSIONS
            .iter()
            .map(|ext| self.dir.join(format!("{stem}.{ext}")))
            .find(|path| path.is_file())
    }

    /// Asks for a copy if this original is too large. Returns whether one is on its way.
    pub fn ask(&self, original: &Path, version: &str, kind: ArtKind, bytes: &[u8]) -> bool {
        if dimensions(bytes).and_then(|size| smaller(kind, size)).is_none() {
            return false;
        }
        let stem = Self::stem(original, version, kind);
        let mut work = self.work.lock().unwrap_or_else(|e| e.into_inner());
        if work.refused.contains(&stem) {
            return false;
        }
        if work.pending.insert(stem.clone()) {
            work.waiting.push_back(Job { original: original.to_path_buf(), kind, stem });
            if !std::mem::replace(&mut work.running, true) {
                let copies = self.clone();
                thread::spawn(move || copies.make_all());
            }
        }
        true
    }

    /// One at a time, after everything else the PC has to do.
    fn make_all(&self) {
        native::prepare_thread();
        loop {
            let job = {
                let mut work = self.work.lock().unwrap_or_else(|e| e.into_inner());
                let Some(job) = work.waiting.pop_front() else {
                    work.running = false;
                    return;
                };
                job
            };
            let made = self.make(&job);
            let mut work = self.work.lock().unwrap_or_else(|e| e.into_inner());
            work.pending.remove(&job.stem);
            if let Err(err) = made {
                let name = job.original.file_name().unwrap_or_default().to_string_lossy().into_owned();
                crate::logs::info(format!("Image servie telle quelle : {name} ({err})"));
                work.refused.insert(job.stem);
            }
        }
    }

    fn make(&self, job: &Job) -> Result<(), String> {
        let text = |e: std::io::Error| e.to_string();
        // Read at once, and closed: a new picture may take its place meanwhile
        let bytes = fs::read(&job.original).map_err(text)?;
        let size = dimensions(&bytes).and_then(|size| smaller(job.kind, size)).ok_or("size")?;
        fs::create_dir_all(&self.dir).map_err(text)?;
        let partial = self.dir.join(format!("{}.part", job.stem));
        let done = native::shrink(&bytes, size, job.kind, &partial).and_then(|ext| {
            if fs::metadata(&partial).map_err(text)?.len() > MAX_COVER_BYTES {
                return Err("heavier".into());
            }
            fs::rename(&partial, self.dir.join(format!("{}.{ext}", job.stem))).map_err(text)
        });
        if done.is_err() {
            let _ = fs::remove_file(&partial);
            return done;
        }
        self.forget_older(job);
        Ok(())
    }

    /// Copies of the pictures this original has replaced.
    fn forget_older(&self, job: &Job) {
        let family = Self::family(&job.original, job.kind);
        for entry in fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with(&family) && !name.starts_with(&job.stem) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

/// Writes a picture, rows of blue, green and red.
pub(crate) fn write_jpeg(pixels: &[u8], size: (u32, u32), to: &Path) -> Result<(), String> {
    native::write_jpeg(pixels, size, to)
}

#[cfg(windows)]
mod native {
    use super::ArtKind;
    use std::path::Path;
    use windows::core::{w, Interface, Result, HSTRING, PWSTR};
    use windows::Win32::Foundation::GENERIC_WRITE;
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::StructuredStorage::{IPropertyBag2, PropVariantToUInt16WithDefault, PROPBAG2};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
    };
    use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN};
    use windows::Win32::System::Variant::VARIANT;

    /// No visible difference with the original on a photograph
    const JPEG_QUALITY: f32 = 0.92;

    pub fn prepare_thread() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
        }
    }

    /// Writes a copy of this size, and returns its extension.
    pub fn shrink(bytes: &[u8], size: (u32, u32), kind: ArtKind, to: &Path) -> std::result::Result<&'static str, String> {
        unsafe { try_shrink(bytes, size, kind, to) }
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "kept".to_string())
    }

    /// `None` for the rare pictures a plain copy would not render the same way.
    unsafe fn try_shrink(bytes: &[u8], (width, height): (u32, u32), kind: ArtKind, to: &Path) -> Result<Option<&'static str>> {
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let input = factory.CreateStream()?;
        input.InitializeFromMemory(bytes)?;
        let decoder = factory.CreateDecoderFromStream(&input, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        let original = decoder.GetFrame(0)?;
        let format = original.GetPixelFormat()?;
        let animated = decoder.GetFrameCount()? != 1;
        if animated || is_turned(&original) || format == GUID_WICPixelFormat32bppCMYK {
            return Ok(None);
        }

        // Colours multiplied by the opacity: the invisible pixels do not bleed into the edges of a logo
        let scaler = factory.CreateBitmapScaler()?;
        let source = converted(&factory, &original.cast()?, &GUID_WICPixelFormat32bppPBGRA)?;
        scaler.Initialize(&source, width, height, WICBitmapInterpolationModeHighQualityCubic)?;
        let stride = width * 4;
        let mut pixels = vec![0u8; stride as usize * height as usize];
        scaler.CopyPixels(std::ptr::null(), stride, &mut pixels)?;
        let small = factory.CreateBitmapFromMemory(width, height, &GUID_WICPixelFormat32bppPBGRA, stride, &pixels)?;

        let opaque = kind != ArtKind::Logo && pixels.iter().skip(3).step_by(4).all(|a| *a == 255);
        let (container, target, ext) = if opaque {
            (GUID_ContainerFormatJpeg, GUID_WICPixelFormat24bppBGR, "jpg")
        } else {
            (GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA, "png")
        };
        let output = factory.CreateStream()?;
        output.InitializeFromFilename(&HSTRING::from(to.as_os_str()), GENERIC_WRITE.0)?;
        let encoder = factory.CreateEncoder(&container, std::ptr::null())?;
        encoder.Initialize(&output, WICBitmapEncoderNoCache)?;
        let (mut frame, mut options) = (None, None);
        encoder.CreateNewFrame(&mut frame, &mut options)?;
        let frame: IWICBitmapFrameEncode = frame.ok_or_else(windows::core::Error::empty)?;
        if let Some(options) = options.as_ref().filter(|_| opaque) {
            set_quality(options)?;
        }
        frame.Initialize(options.as_ref())?;
        frame.SetSize(width, height)?;
        let mut accepted = target;
        frame.SetPixelFormat(&mut accepted)?;
        // A grey picture becomes a coloured one: its own profile would no longer apply
        if format != GUID_WICPixelFormat8bppGray {
            let _ = copy_profiles(&factory, &original, &frame);
        }
        frame.WriteSource(&converted(&factory, &small.cast()?, &accepted)?, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()?;
        Ok(Some(ext))
    }

    pub fn write_jpeg(pixels: &[u8], size: (u32, u32), to: &Path) -> std::result::Result<(), String> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            try_write_jpeg(pixels, size, to).map_err(|e| e.to_string())
        }
    }

    unsafe fn try_write_jpeg(pixels: &[u8], (width, height): (u32, u32), to: &Path) -> Result<()> {
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let output = factory.CreateStream()?;
        output.InitializeFromFilename(&HSTRING::from(to.as_os_str()), GENERIC_WRITE.0)?;
        let encoder = factory.CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null())?;
        encoder.Initialize(&output, WICBitmapEncoderNoCache)?;
        let (mut frame, mut options) = (None, None);
        encoder.CreateNewFrame(&mut frame, &mut options)?;
        let frame: IWICBitmapFrameEncode = frame.ok_or_else(windows::core::Error::empty)?;
        if let Some(options) = options.as_ref() {
            set_quality(options)?;
            // Otherwise colours are kept at half the size, and these pixels are not a photograph
            set(options, "JpegYCrCbSubsampling", (WICJpegYCrCbSubsampling444.0 as u8).into())?;
        }
        frame.Initialize(options.as_ref())?;
        frame.SetSize(width, height)?;
        frame.SetPixelFormat(&mut GUID_WICPixelFormat24bppBGR.clone())?;
        frame.WritePixels(height, width * 3, pixels)?;
        frame.Commit()?;
        encoder.Commit()
    }

    unsafe fn converted(
        factory: &IWICImagingFactory,
        source: &IWICBitmapSource,
        format: &windows::core::GUID,
    ) -> Result<IWICBitmapSource> {
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(source, format, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        converter.cast()
    }

    /// Photographs may only say in a note which side is up.
    unsafe fn is_turned(picture: &IWICBitmapFrameDecode) -> bool {
        let Ok(notes) = picture.GetMetadataQueryReader() else {
            return false;
        };
        let mut value = Default::default();
        notes.GetMetadataByName(w!("System.Photo.Orientation"), &mut value).is_ok()
            && PropVariantToUInt16WithDefault(&value, 1) != 1
    }

    /// Without its profile, a picture made for another range of colours looks dull.
    unsafe fn copy_profiles(
        factory: &IWICImagingFactory,
        from: &IWICBitmapFrameDecode,
        to: &IWICBitmapFrameEncode,
    ) -> Result<()> {
        let mut count = 0;
        from.GetColorContexts(&mut [], &mut count)?;
        let mut profiles = (0..count).map(|_| factory.CreateColorContext().map(Some)).collect::<Result<Vec<_>>>()?;
        if profiles.is_empty() {
            return Ok(());
        }
        from.GetColorContexts(&mut profiles, &mut count)?;
        to.SetColorContexts(&profiles)
    }

    unsafe fn set_quality(options: &IPropertyBag2) -> Result<()> {
        set(options, "ImageQuality", JPEG_QUALITY.into())
    }

    unsafe fn set(options: &IPropertyBag2, name: &str, value: VARIANT) -> Result<()> {
        let mut name: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let option = PROPBAG2 { pstrName: PWSTR(name.as_mut_ptr()), ..Default::default() };
        options.Write(1, &option, &value)
    }
}

#[cfg(not(windows))]
mod native {
    use super::ArtKind;
    use std::path::Path;

    pub fn prepare_thread() {}

    pub fn shrink(_bytes: &[u8], _size: (u32, u32), _kind: ArtKind, _to: &Path) -> Result<&'static str, String> {
        Err("Windows".into())
    }

    pub fn write_jpeg(_pixels: &[u8], _size: (u32, u32), _to: &Path) -> Result<(), String> {
        Err("Windows".into())
    }
}

/// Pictures drawn for the tests.
#[cfg(all(test, windows))]
pub(crate) mod drawn {
    use windows::core::{Interface, HSTRING};
    use windows::Win32::Foundation::GENERIC_WRITE;
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
    };

    fn factory() -> IWICImagingFactory {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap()
        }
    }

    /// `pixel` gives blue, green, red and opacity.
    pub fn picture(ext: &str, (width, height): (u32, u32), pixel: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
        let container = match ext {
            "png" => GUID_ContainerFormatPng,
            "jpg" => GUID_ContainerFormatJpeg,
            _ => GUID_ContainerFormatBmp,
        };
        let bgra: Vec<u8> = (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).flat_map(|(x, y)| pixel(x, y)).collect();
        static COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let number = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let file = std::env::temp_dir().join(format!("vesper_drawn_{}_{number}", std::process::id()));
        let factory = factory();
        unsafe {
            let source = factory
                .CreateBitmapFromMemory(width, height, &GUID_WICPixelFormat32bppBGRA, width * 4, &bgra)
                .unwrap();
            let output = factory.CreateStream().unwrap();
            output.InitializeFromFilename(&HSTRING::from(file.as_os_str()), GENERIC_WRITE.0).unwrap();
            let encoder = factory.CreateEncoder(&container, std::ptr::null()).unwrap();
            encoder.Initialize(&output, WICBitmapEncoderNoCache).unwrap();
            let mut frame = None;
            encoder.CreateNewFrame(&mut frame, std::ptr::null_mut()).unwrap();
            let frame: IWICBitmapFrameEncode = frame.unwrap();
            frame.Initialize(None).unwrap();
            frame.WriteSource(&source, std::ptr::null()).unwrap();
            frame.Commit().unwrap();
            encoder.Commit().unwrap();
        }
        let bytes = std::fs::read(&file).unwrap();
        let _ = std::fs::remove_file(&file);
        bytes
    }

    pub struct Read {
        pub size: (u32, u32),
        bgra: Vec<u8>,
    }

    impl Read {
        pub fn at(&self, x: u32, y: u32) -> [u8; 4] {
            let i = (y * self.size.0 + x) as usize * 4;
            self.bgra[i..i + 4].try_into().unwrap()
        }

        pub fn pixels(&self) -> impl Iterator<Item = [u8; 4]> + '_ {
            self.bgra.as_chunks::<4>().0.iter().copied()
        }
    }

    pub fn read(bytes: &[u8]) -> Read {
        let factory = factory();
        unsafe {
            let input = factory.CreateStream().unwrap();
            input.InitializeFromMemory(bytes).unwrap();
            let decoder =
                factory.CreateDecoderFromStream(&input, std::ptr::null(), WICDecodeMetadataCacheOnDemand).unwrap();
            let converter = factory.CreateFormatConverter().unwrap();
            let frame: IWICBitmapSource = decoder.GetFrame(0).unwrap().cast().unwrap();
            converter
                .Initialize(&frame, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)
                .unwrap();
            let (mut width, mut height) = (0, 0);
            converter.GetSize(&mut width, &mut height).unwrap();
            let mut bgra = vec![0u8; (width * height * 4) as usize];
            converter.CopyPixels(std::ptr::null(), width * 4, &mut bgra).unwrap();
            Read { size: (width, height), bgra }
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::drawn::{picture, read};
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{Duration, Instant};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static COUNT: AtomicU64 = AtomicU64::new(0);
            let number = COUNT.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!("vesper_copies_{}_{number}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Asks for the copy, and waits until the work is over: the copy is there before the older ones have left.
    fn copy_of(copies: &Copies, original: &Path, version: &str, kind: ArtKind) -> Option<PathBuf> {
        let bytes = fs::read(original).unwrap();
        if !copies.ask(original, version, kind, &bytes) {
            return None;
        }
        let stem = Copies::stem(original, version, kind);
        let since = Instant::now();
        while copies.work.lock().unwrap().pending.contains(&stem) {
            assert!(since.elapsed() < Duration::from_secs(60), "no copy");
            thread::sleep(Duration::from_millis(20));
        }
        copies.find(original, version, kind)
    }

    fn photo(x: u32, y: u32) -> [u8; 4] {
        [(x / 16) as u8, (y / 3) as u8, ((x + y) / 20) as u8, 255]
    }

    #[test]
    fn only_what_is_larger_than_its_place_is_reduced() {
        use ArtKind::*;
        assert_eq!(smaller(Logo, (7322, 2441)), Some((1400, 467)));
        assert_eq!(smaller(Logo, (1400, 3000)), None);
        assert_eq!(smaller(Hero, (3840, 1240)), None);
        assert_eq!(smaller(Hero, (5120, 1440)), Some((3840, 1080)));
        assert_eq!(smaller(Poster, (600, 900)), None);
        assert_eq!(smaller(Poster, (1200, 1800)), Some((667, 1000)));
        assert_eq!(smaller(Logo, (100_000, 1)), Some((1400, 1)), "never empty");
        assert_eq!(smaller(Square, (1024, 1024)), Some((640, 640)));
        assert_eq!(smaller(Square, (512, 512)), None);
        assert_eq!(smaller(Tile, (3840, 1240)), Some((1982, 640)));
    }

    #[test]
    fn the_size_is_read_at_the_beginning_of_each_format() {
        for ext in ["png", "jpg", "bmp"] {
            assert_eq!(dimensions(&picture(ext, (321, 45), photo)), Some((321, 45)), "{ext}");
        }
        let webp = |kind: &[u8], rest: &[u8]| [b"RIFF\0\0\0\0WEBP", kind, b"\0\0\0\0", rest].concat();
        // 7322 x 2441, less one, on three bytes
        let extended = webp(b"VP8X", &[0, 0, 0, 0, 0x99, 0x1C, 0, 0x88, 0x09, 0]);
        assert_eq!(dimensions(&extended), Some((7322, 2441)));
        let lossless = webp(b"VP8L", &[&[0x2F][..], &(7321u32 | 2440 << 14).to_le_bytes()].concat());
        assert_eq!(dimensions(&lossless), Some((7322, 2441)));
        let lossy = webp(b"VP8 ", &[0, 0, 0, 0x9D, 0x01, 0x2A, 0x9A, 0x1C, 0x89, 0x09]);
        assert_eq!(dimensions(&lossy), Some((7322, 2441)));

        for cut in 0..60 {
            for whole in [&extended, &lossless, &lossy, &picture("jpg", (321, 45), photo), &picture("png", (321, 45), photo)] {
                let _ = dimensions(&whole[..cut.min(whole.len())]);
            }
        }
        assert_eq!(dimensions(b"\xFF\xD8\xFF"), None);
        assert_eq!(dimensions(b"<html></html>"), None);
        assert_eq!(dimensions(b""), None);
    }

    #[test]
    fn a_huge_logo_keeps_its_transparency_and_clean_edges() {
        let dir = TempDir::new();
        let original = dir.0.join("logo.png");
        // A black disc. Around it, white pixels that nobody should ever see
        let bytes = picture("png", (2800, 800), |x, y| {
            let (dx, dy) = (i64::from(x) - 1400, i64::from(y) - 400);
            if dx * dx + dy * dy < 300 * 300 { [0, 0, 0, 255] } else { [255, 255, 255, 0] }
        });
        fs::write(&original, &bytes).unwrap();
        let written = fs::metadata(&original).unwrap().modified().unwrap();

        let copies = Copies::new(dir.0.join("reduced"));
        assert!(copies.find(&original, "1", ArtKind::Logo).is_none());
        let copy = copy_of(&copies, &original, "1", ArtKind::Logo).unwrap();
        assert_eq!(copy.extension().unwrap(), "png");
        let small = read(&fs::read(&copy).unwrap());
        assert_eq!(small.size, (1400, 400));
        assert_eq!(small.at(0, 0)[3], 0);
        assert_eq!(small.at(700, 200), [0, 0, 0, 255]);
        let edge: Vec<_> = small.pixels().filter(|p| (32..224).contains(&p[3])).collect();
        assert!(edge.len() > 100, "the edge is soft");
        assert!(edge.iter().all(|p| p[..3].iter().all(|c| *c < 40)), "without a white line around it");

        assert_eq!(fs::read(&original).unwrap(), bytes, "the original is never touched");
        assert_eq!(fs::metadata(&original).unwrap().modified().unwrap(), written);
    }

    #[test]
    fn an_opaque_picture_becomes_a_light_photograph() {
        let dir = TempDir::new();
        let copies = Copies::new(dir.0.join("reduced"));
        let original = dir.0.join("hero.png");
        fs::write(&original, picture("png", (4000, 500), photo)).unwrap();
        let copy = copy_of(&copies, &original, "1", ArtKind::Hero).unwrap();
        assert_eq!(copy.extension().unwrap(), "jpg");
        let small = read(&fs::read(&copy).unwrap());
        assert_eq!(small.size, (3840, 480));
        let (got, wanted) = (small.at(1920, 240), photo(2000, 250));
        assert!(got.iter().zip(wanted).all(|(a, b)| a.abs_diff(b) <= 4), "{got:?} {wanted:?}");

        let see_through = dir.0.join("poster.png");
        fs::write(&see_through, picture("png", (1000, 1500), |x, y| [9, 9, 9, if x + y < 500 { 0 } else { 255 }])).unwrap();
        let copy = copy_of(&copies, &see_through, "1", ArtKind::Poster).unwrap();
        assert_eq!(copy.extension().unwrap(), "png");
        assert_eq!(read(&fs::read(&copy).unwrap()).size, (667, 1000));
    }

    #[test]
    fn a_new_original_gets_a_new_copy_and_the_old_one_leaves() {
        let dir = TempDir::new();
        let copies = Copies::new(dir.0.join("reduced"));
        let original = dir.0.join("poster.jpg");
        let other = dir.0.join("other.jpg");
        fs::write(&original, picture("jpg", (1200, 1800), photo)).unwrap();
        fs::write(&other, picture("jpg", (1200, 1800), photo)).unwrap();
        let first = copy_of(&copies, &original, "1", ArtKind::Poster).unwrap();
        let untouched = copy_of(&copies, &other, "1", ArtKind::Poster).unwrap();

        fs::write(&original, picture("jpg", (1000, 2000), photo)).unwrap();
        assert!(copies.find(&original, "2", ArtKind::Poster).is_none());
        let second = copy_of(&copies, &original, "2", ArtKind::Poster).unwrap();
        assert_ne!(first, second);
        assert_eq!(read(&fs::read(&second).unwrap()).size, (500, 1000));
        assert!(!first.exists() && untouched.exists());
        assert_eq!(fs::read_dir(dir.0.join("reduced")).unwrap().count(), 2, "nothing unfinished stays");
    }

    #[test]
    fn a_background_and_its_tile_live_side_by_side() {
        let dir = TempDir::new();
        let copies = Copies::new(dir.0.join("reduced"));
        let original = dir.0.join("hero.jpg");
        fs::write(&original, picture("jpg", (4000, 1280), photo)).unwrap();
        let hero = copy_of(&copies, &original, "1", ArtKind::Hero).unwrap();
        let tile = copy_of(&copies, &original, "1", ArtKind::Tile).unwrap();
        assert_eq!(read(&fs::read(&tile).unwrap()).size, (2000, 640));
        assert!(hero.exists(), "one never chases the other");

        let newer = copy_of(&copies, &original, "2", ArtKind::Tile).unwrap();
        assert!(newer.exists() && hero.exists() && !tile.exists());
    }

    #[test]
    fn a_picture_windows_cannot_read_is_served_as_it_is() {
        let dir = TempDir::new();
        let copies = Copies::new(dir.0.join("reduced"));
        let original = dir.0.join("logo.png");
        let mut broken = picture("png", (3000, 300), photo);
        broken.truncate(60);
        fs::write(&original, &broken).unwrap();
        assert!(copy_of(&copies, &original, "1", ArtKind::Logo).is_none());
        assert!(!copies.ask(&original, "1", ArtKind::Logo, &broken), "not tried again");
        assert_eq!(fs::read_dir(dir.0.join("reduced")).unwrap().count(), 0);
    }

    /// Give in VESPER_COVERS a copy of `%APPDATA%\com.vesper.tv\covers`: the copies are made next to it.
    #[test]
    #[ignore]
    fn measures_the_gain_on_a_real_library() {
        let covers = PathBuf::from(std::env::var_os("VESPER_COVERS").expect("VESPER_COVERS"));
        let copies = Copies::new(covers.with_file_name("reduced"));
        let mib = |bytes: u64| bytes as f64 / 1048576.0;
        let in_memory = |(w, h): (u32, u32)| u64::from(w) * u64::from(h) * 4;
        native::prepare_thread();
        for kind in ArtKind::ALL {
            let suffix = format!("_{kind:?}.").to_ascii_lowercase();
            let (mut all, mut files, mut before, mut after) = (0, 0, (0, 0), (0, 0));
            let (mut spent, mut slowest) = (Duration::ZERO, Duration::ZERO);
            for entry in fs::read_dir(&covers).unwrap().flatten() {
                let path = entry.path();
                if !entry.file_name().to_string_lossy().contains(&suffix) {
                    continue;
                }
                all += 1;
                let bytes = fs::read(&path).unwrap();
                let size = dimensions(&bytes).unwrap_or_else(|| panic!("{}", path.display()));
                assert_eq!(size, read(&bytes).size, "{}", path.display());
                if smaller(kind, size).is_none() {
                    continue;
                }
                let job = Job { stem: Copies::stem(&path, "1", kind), original: path.clone(), kind };
                let since = Instant::now();
                copies.make(&job).unwrap_or_else(|e| panic!("{} : {e}", path.display()));
                spent += since.elapsed();
                slowest = slowest.max(since.elapsed());
                let copy = fs::read(copies.find(&path, "1", kind).unwrap()).unwrap();
                let small = dimensions(&copy).unwrap();
                println!("{:>5}x{:<5} {:>6} Ko -> {:>4}x{:<4} {:>5} Ko  {}", size.0, size.1, bytes.len() / 1024, small.0, small.1, copy.len() / 1024, path.file_name().unwrap().to_string_lossy());
                files += 1;
                before = (before.0 + bytes.len() as u64, before.1 + in_memory(size));
                after = (after.0 + copy.len() as u64, after.1 + in_memory(small));
            }
            println!(
                "{kind:?} : {files} sur {all}, {:.1} -> {:.1} Mo de fichiers, {:.0} -> {:.0} Mo une fois affichées, {spent:?} en tout, {slowest:?} au plus",
                mib(before.0), mib(after.0), mib(before.1), mib(after.1)
            );
        }
    }
}
