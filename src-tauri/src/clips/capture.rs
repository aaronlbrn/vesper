//! Monitor capture via Windows.Graphics.Capture (`CreateForMonitor` + `CreateFreeThreaded`),
//! GPU scaling and NV12 conversion via D3D11 Video Processor, and WIC PNG/JPEG encoding.
//!
//! Choice of capture API (anti-cheat constraint):
//! We use Windows.Graphics.Capture on the monitor (`IGraphicsCaptureItemInterop::CreateForMonitor`)
//! rather than game-window capture or DXGI Desktop Duplication. It reads only the Windows
//! compositor output for the display through official WinRT/D3D11 APIs: no game process handle,
//! no DLL injection or graphics hooks, no overlay, immediate first frame even on static screens,
//! seamless Win11 VRR/MPO compatibility, and automatic DWM HDR-to-SDR tonemapping when requesting
//! `B8G8R8A8UIntNormalized`.

use std::mem::ManuallyDrop;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::Duration;
use windows::core::{Interface, HSTRING};
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{
    Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::{GENERIC_WRITE, RECT};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;

/// Cached QPC frequency (ticks per second).
pub fn qpc_frequency() -> i64 {
    static FREQ: OnceLock<i64> = OnceLock::new();
    *FREQ.get_or_init(|| {
        let mut f = 0i64;
        let _ = unsafe { QueryPerformanceFrequency(&mut f) };
        f.max(1)
    })
}

/// Converts raw QPC ticks into Media Foundation 100-nanosecond ticks.
pub fn qpc_to_100ns(ticks: i64) -> i64 {
    let freq = qpc_frequency() as i128;
    ((ticks as i128 * 10_000_000) / freq) as i64
}

/// Current QPC timestamp in 100-nanosecond units.
pub fn qpc_now_100ns() -> i64 {
    let mut counter = 0i64;
    let _ = unsafe { QueryPerformanceCounter(&mut counter) };
    qpc_to_100ns(counter)
}

/// Computes an even output `(width, height)` preserving aspect ratio without upscaling.
pub fn compute_output_dimensions(src_w: u32, src_h: u32, target_height: u32) -> (u32, u32) {
    let dst_h_raw = target_height.clamp(360, 2160).min(src_h.max(2));
    let dst_h = (dst_h_raw & !1).max(2);
    let scaled_w =
        ((src_w as u64 * dst_h as u64) + (src_h.max(1) as u64 / 2)) / src_h.max(1) as u64;
    let dst_w = ((scaled_w as u32) & !1).max(2);
    (dst_w, dst_h)
}

/// Holds the low-priority D3D11 device, context, and target monitor handle.
pub struct CaptureDevice {
    pub device: ID3D11Device,
    pub context: ID3D11DeviceContext,
    pub monitor: HMONITOR,
}

impl CaptureDevice {
    /// Creates a low-priority multithread-protected D3D11 device bound to the monitor's GPU adapter.
    pub fn open(monitor: Option<isize>) -> Result<Self, String> {
        let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }
            .map_err(|e| format!("Impossible d’initialiser DXGI : {e}"))?;

        let (adapter, _output, desc) = find_adapter_and_output(&factory, monitor)?;

        let feature_levels = [D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0];
        let mut device: Option<ID3D11Device> = None;
        let mut context: Option<ID3D11DeviceContext> = None;

        let adapter_base: IDXGIAdapter = adapter
            .cast()
            .map_err(|e| format!("Interface adaptateur DXGI invalide : {e}"))?;

        unsafe {
            D3D11CreateDevice(
                &adapter_base,
                D3D_DRIVER_TYPE_UNKNOWN,
                Default::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                Some(&feature_levels),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
        }
        .map_err(|e| format!("Impossible de créer le périphérique Direct3D 11 : {e}"))?;

        let device = device.ok_or_else(|| "Périphérique Direct3D 11 absent.".to_string())?;
        let context = context.ok_or_else(|| "Contexte Direct3D 11 absent.".to_string())?;

        // Mandatory when sharing D3D11 with Media Foundation IMFDXGIDeviceManager and WGC.
        if let Ok(mt) = context.cast::<ID3D11Multithread>() {
            unsafe {
                let _ = mt.SetMultithreadProtected(true);
            }
        }

        // Lowest GPU priority (-7) so video processing/encoding never starves the running game.
        if let Ok(dxgi_dev) = device.cast::<IDXGIDevice>() {
            let _ = unsafe { dxgi_dev.SetGPUThreadPriority(-7) };
        }

        Ok(Self {
            device,
            context,
            monitor: desc.Monitor,
        })
    }
}

fn find_adapter_and_output(
    factory: &IDXGIFactory1,
    monitor: Option<isize>,
) -> Result<(IDXGIAdapter1, IDXGIOutput, DXGI_OUTPUT_DESC), String> {
    let wanted = monitor.filter(|&h| h != 0);
    let mut fallback: Option<(IDXGIAdapter1, IDXGIOutput, DXGI_OUTPUT_DESC)> = None;

    let mut adapter_idx = 0u32;
    while let Ok(adapter) = unsafe { factory.EnumAdapters1(adapter_idx) } {
        adapter_idx += 1;
        let mut out_idx = 0u32;
        while let Ok(output) = unsafe { adapter.EnumOutputs(out_idx) } {
            out_idx += 1;
            let Ok(desc) = (unsafe { output.GetDesc() }) else {
                continue;
            };
            if !desc.AttachedToDesktop.as_bool() {
                continue;
            }
            if let Some(hmon) = wanted {
                if desc.Monitor.0 as isize == hmon {
                    return Ok((adapter, output, desc));
                }
            }
            let is_primary = desc.DesktopCoordinates.left == 0 && desc.DesktopCoordinates.top == 0;
            if is_primary || fallback.is_none() {
                fallback = Some((adapter.clone(), output, desc));
                if wanted.is_none() && is_primary {
                    return Ok(fallback.take().expect("just set"));
                }
            }
        }
    }

    fallback.ok_or_else(|| "Aucun écran actif trouvé pour la capture.".to_string())
}

/// Outcome of polling Windows.Graphics.Capture for a new monitor frame.
pub enum AcquireStatus {
    /// A new desktop frame was copied into `last_frame`.
    NewFrame,
    /// No screen update occurred within the timeout; `last_frame` may still be reused.
    Timeout,
    /// Monitor resolution changed, display disconnected, or capture item closed.
    AccessLost,
}

struct FrameSignal {
    ready: Mutex<bool>,
    cv: Condvar,
    closed: AtomicBool,
}

/// Free-threaded `Windows.Graphics.Capture` monitor capturer that copies frames into a
/// persistent GPU `B8G8R8A8_UNORM` texture so the WGC frame pool is released immediately.
pub struct MonitorCapturer {
    item: GraphicsCaptureItem,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    frame_token: i64,
    closed_token: i64,
    signal: Arc<FrameSignal>,
    last_frame: ID3D11Texture2D,
    has_frame: bool,
    pub src_width: u32,
    pub src_height: u32,
}

impl MonitorCapturer {
    pub fn new(cap: &CaptureDevice) -> Result<Self, String> {
        let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
            .map_err(|e| format!("Windows.Graphics.Capture indisponible : {e}"))?;
        let item: GraphicsCaptureItem = unsafe { interop.CreateForMonitor(cap.monitor) }
            .map_err(|e| format!("Impossible d’ouvrir la capture du moniteur : {e}"))?;

        let item_size = item
            .Size()
            .map_err(|e| format!("Impossible de lire la taille du moniteur : {e}"))?;
        let src_width = (item_size.Width.max(2) as u32).max(2);
        let src_height = (item_size.Height.max(2) as u32).max(2);

        let dxgi_dev: IDXGIDevice = cap
            .device
            .cast()
            .map_err(|e| format!("Interface IDXGIDevice indisponible : {e}"))?;
        let inspectable = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi_dev) }
            .map_err(|e| format!("Liaison D3D11/WinRT échouée : {e}"))?;
        let winrt_dev: IDirect3DDevice = inspectable
            .cast()
            .map_err(|e| format!("Interface IDirect3DDevice WinRT invalide : {e}"))?;

        // Request B8G8R8A8UIntNormalized so Windows 11 DWM automatically tonemaps HDR monitors
        // to SDR sRGB BGRA8 using the system SDR brightness curve (avoiding washed-out colors).
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &winrt_dev,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            2,
            SizeInt32 {
                Width: src_width as i32,
                Height: src_height as i32,
            },
        )
        .map_err(|e| format!("Impossible de créer le pool de trames WGC : {e}"))?;

        let session = pool
            .CreateCaptureSession(&item)
            .map_err(|e| format!("Impossible de créer la session WGC : {e}"))?;

        // Disable the yellow capture border on Windows 11 (best-effort; ignored if unsupported).
        let _ = session.SetIsBorderRequired(false);
        let _ = session.SetIsCursorCaptureEnabled(true);

        let signal = Arc::new(FrameSignal {
            ready: Mutex::new(false),
            cv: Condvar::new(),
            closed: AtomicBool::new(false),
        });

        let sig_frame = Arc::clone(&signal);
        let frame_token = pool
            .FrameArrived(&TypedEventHandler::new(move |_, _| {
                if let Ok(mut flag) = sig_frame.ready.lock() {
                    *flag = true;
                    sig_frame.cv.notify_one();
                }
                Ok(())
            }))
            .map_err(|e| format!("Abonnement FrameArrived WGC échoué : {e}"))?;

        let sig_closed = Arc::clone(&signal);
        let closed_token = item
            .Closed(&TypedEventHandler::new(move |_, _| {
                sig_closed.closed.store(true, Ordering::SeqCst);
                if let Ok(mut flag) = sig_closed.ready.lock() {
                    *flag = true;
                    sig_closed.cv.notify_one();
                }
                Ok(())
            }))
            .map_err(|e| format!("Abonnement Closed WGC échoué : {e}"))?;

        let tex_desc = D3D11_TEXTURE2D_DESC {
            Width: src_width,
            Height: src_height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let mut last_frame: Option<ID3D11Texture2D> = None;
        unsafe {
            cap.device
                .CreateTexture2D(&tex_desc, None, Some(&mut last_frame))
        }
        .map_err(|e| format!("Impossible d’allouer la texture de capture : {e}"))?;
        let last_frame = last_frame.ok_or_else(|| "Texture de capture absente.".to_string())?;

        session
            .StartCapture()
            .map_err(|e| format!("Impossible de démarrer la capture d’écran WGC : {e}"))?;

        Ok(Self {
            item,
            pool,
            session,
            frame_token,
            closed_token,
            signal,
            last_frame,
            has_frame: false,
            src_width,
            src_height,
        })
    }

    pub fn has_frame(&self) -> bool {
        self.has_frame
    }

    pub fn last_frame(&self) -> &ID3D11Texture2D {
        &self.last_frame
    }

    /// Waits up to `timeout_ms` for the latest monitor frame and copies it into `last_frame`.
    pub fn acquire_next(
        &mut self,
        context: &ID3D11DeviceContext,
        timeout_ms: u32,
    ) -> AcquireStatus {
        if self.signal.closed.load(Ordering::Acquire) {
            return AcquireStatus::AccessLost;
        }

        if timeout_ms > 0 {
            if let Ok(guard) = self.signal.ready.lock() {
                if !*guard {
                    let _ = self
                        .signal
                        .cv
                        .wait_timeout(guard, Duration::from_millis(timeout_ms as u64));
                }
            }
        }

        if self.signal.closed.load(Ordering::Acquire) {
            return AcquireStatus::AccessLost;
        }

        if let Ok(mut guard) = self.signal.ready.lock() {
            *guard = false;
        }

        // Drain to the most recent queued frame to keep capture latency minimal.
        let mut latest_frame = None;
        while let Ok(frame) = self.pool.TryGetNextFrame() {
            latest_frame = Some(frame);
        }

        let Some(frame) = latest_frame else {
            return AcquireStatus::Timeout;
        };

        let Ok(content_size) = frame.ContentSize() else {
            let _ = frame.Close();
            return AcquireStatus::AccessLost;
        };
        if content_size.Width as u32 != self.src_width
            || content_size.Height as u32 != self.src_height
        {
            let _ = frame.Close();
            return AcquireStatus::AccessLost;
        }

        let copied = frame
            .Surface()
            .and_then(|s| s.cast::<IDirect3DDxgiInterfaceAccess>())
            .and_then(|acc| unsafe { acc.GetInterface::<ID3D11Texture2D>() })
            .map(|tex| {
                unsafe { context.CopyResource(&self.last_frame, &tex) };
                true
            })
            .unwrap_or(false);

        let _ = frame.Close();

        if copied {
            self.has_frame = true;
            AcquireStatus::NewFrame
        } else {
            AcquireStatus::Timeout
        }
    }
}

impl Drop for MonitorCapturer {
    fn drop(&mut self) {
        let _ = self.pool.RemoveFrameArrived(self.frame_token);
        let _ = self.item.RemoveClosed(self.closed_token);
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

struct Nv12Slot {
    texture: ID3D11Texture2D,
    output_view: ID3D11VideoProcessorOutputView,
}

/// GPU-side scaler and BGRA8 -> BT.709 NV12 converter using D3D11 Video Processor.
pub struct GpuVideoProcessor {
    vctx: ID3D11VideoContext,
    processor: ID3D11VideoProcessor,
    input_view: ID3D11VideoProcessorInputView,
    nv12_pool: Vec<Nv12Slot>,
    next_slot: usize,
}

impl GpuVideoProcessor {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        input_tex: &ID3D11Texture2D,
        src_width: u32,
        src_height: u32,
        dst_width: u32,
        dst_height: u32,
        pool_size: usize,
    ) -> Result<Self, String> {
        let vdev: ID3D11VideoDevice = device
            .cast()
            .map_err(|e| format!("Video Processor D3D11 indisponible : {e}"))?;
        let vctx: ID3D11VideoContext = context
            .cast()
            .map_err(|e| format!("Contexte vidéo D3D11 indisponible : {e}"))?;

        let content_desc = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputWidth: src_width,
            InputHeight: src_height,
            OutputWidth: dst_width,
            OutputHeight: dst_height,
            Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
            ..Default::default()
        };

        let enumerator = unsafe { vdev.CreateVideoProcessorEnumerator(&content_desc) }
            .map_err(|e| format!("Échec d’initialisation de l’énumérateur vidéo D3D11 : {e}"))?;
        let processor = unsafe { vdev.CreateVideoProcessor(&enumerator, 0) }
            .map_err(|e| format!("Échec de création du Video Processor D3D11 : {e}"))?;

        unsafe {
            vctx.VideoProcessorSetStreamFrameFormat(
                &processor,
                0,
                D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            );
            vctx.VideoProcessorSetStreamAutoProcessingMode(&processor, 0, false);

            let src_rect = RECT {
                left: 0,
                top: 0,
                right: src_width as i32,
                bottom: src_height as i32,
            };
            let dst_rect = RECT {
                left: 0,
                top: 0,
                right: dst_width as i32,
                bottom: dst_height as i32,
            };
            vctx.VideoProcessorSetStreamSourceRect(&processor, 0, true, Some(&src_rect));
            vctx.VideoProcessorSetStreamDestRect(&processor, 0, true, Some(&dst_rect));
            vctx.VideoProcessorSetOutputTargetRect(&processor, true, Some(&dst_rect));
        }

        // Convert full-range sRGB BGRA8 -> BT.709 studio-range NV12 on the GPU.
        if let Ok(vctx1) = vctx.cast::<ID3D11VideoContext1>() {
            unsafe {
                vctx1.VideoProcessorSetStreamColorSpace1(
                    &processor,
                    0,
                    DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
                );
                vctx1.VideoProcessorSetOutputColorSpace1(
                    &processor,
                    DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709,
                );
            }
        } else {
            let in_cs = D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: 1 << 2 };
            let out_cs = D3D11_VIDEO_PROCESSOR_COLOR_SPACE {
                _bitfield: (1 << 2) | (1 << 4),
            };
            unsafe {
                vctx.VideoProcessorSetStreamColorSpace(&processor, 0, &in_cs);
                vctx.VideoProcessorSetOutputColorSpace(&processor, &out_cs);
            }
        }

        let mut nv12_pool = Vec::with_capacity(pool_size.max(2));
        for _ in 0..pool_size.max(2) {
            let tex_desc = D3D11_TEXTURE2D_DESC {
                Width: dst_width,
                Height: dst_height,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_NV12,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let mut texture: Option<ID3D11Texture2D> = None;
            unsafe { device.CreateTexture2D(&tex_desc, None, Some(&mut texture)) }
                .map_err(|e| format!("Impossible d’allouer la texture NV12 : {e}"))?;
            let texture = texture.ok_or_else(|| "Texture NV12 absente.".to_string())?;

            let view_desc = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                Anonymous: D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 {
                    Texture2D: D3D11_TEX2D_VPOV { MipSlice: 0 },
                },
            };
            let mut output_view: Option<ID3D11VideoProcessorOutputView> = None;
            unsafe {
                vdev.CreateVideoProcessorOutputView(
                    &texture,
                    &enumerator,
                    &view_desc,
                    Some(&mut output_view),
                )
            }
            .map_err(|e| format!("Impossible de créer la vue de sortie NV12 : {e}"))?;
            let output_view =
                output_view.ok_or_else(|| "Vue de sortie NV12 absente.".to_string())?;

            nv12_pool.push(Nv12Slot {
                texture,
                output_view,
            });
        }

        let in_view_desc = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
            FourCC: 0,
            ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
            Anonymous: D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 {
                Texture2D: D3D11_TEX2D_VPIV {
                    MipSlice: 0,
                    ArraySlice: 0,
                },
            },
        };
        let mut input_view: Option<ID3D11VideoProcessorInputView> = None;
        unsafe {
            vdev.CreateVideoProcessorInputView(
                input_tex,
                &enumerator,
                &in_view_desc,
                Some(&mut input_view),
            )
        }
        .map_err(|e| format!("Impossible de créer la vue d’entrée vidéo : {e}"))?;
        let input_view = input_view.ok_or_else(|| "Vue d’entrée vidéo absente.".to_string())?;

        Ok(Self {
            vctx,
            processor,
            input_view,
            nv12_pool,
            next_slot: 0,
        })
    }

    /// Converts and scales the bound capture texture into the next pooled NV12 GPU texture.
    pub fn convert_to_nv12(&mut self) -> Result<ID3D11Texture2D, String> {
        let slot = &self.nv12_pool[self.next_slot];
        self.next_slot = (self.next_slot + 1) % self.nv12_pool.len();

        let mut stream = D3D11_VIDEO_PROCESSOR_STREAM {
            Enable: true.into(),
            pInputSurface: ManuallyDrop::new(Some(self.input_view.clone())),
            ..Default::default()
        };

        let blt_res = unsafe {
            self.vctx.VideoProcessorBlt(
                &self.processor,
                &slot.output_view,
                0,
                std::slice::from_ref(&stream),
            )
        };
        unsafe {
            ManuallyDrop::drop(&mut stream.pInputSurface);
        }

        blt_res.map_err(|e| format!("Erreur de conversion GPU NV12 : {e}"))?;
        Ok(slot.texture.clone())
    }
}

/// Copies a full-resolution BGRA8 GPU frame into CPU memory and writes a PNG file via WIC.
pub fn save_gpu_texture_as_png(
    device: &ID3D11Device,
    context: &ID3D11DeviceContext,
    src_tex: &ID3D11Texture2D,
    dest_path: &Path,
) -> Result<(), String> {
    let picture = read_gpu_texture(device, context, src_tex)?;
    write_bgra_image_wic(&picture.bgra, picture.width, picture.height, None, ImageFormat::Png, dest_path)
}

/// Pixels of a screen, opaque.
pub struct Picture {
    pub bgra: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

fn read_gpu_texture(
    device: &ID3D11Device,
    context: &ID3D11DeviceContext,
    src_tex: &ID3D11Texture2D,
) -> Result<Picture, String> {
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    unsafe { src_tex.GetDesc(&mut desc) };
    let w = desc.Width;
    let h = desc.Height;

    let staging_desc = D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_STAGING,
        BindFlags: 0,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        MiscFlags: 0,
    };
    let mut staging: Option<ID3D11Texture2D> = None;
    unsafe { device.CreateTexture2D(&staging_desc, None, Some(&mut staging)) }
        .map_err(|e| format!("Impossible de créer la texture de lecture pour la capture : {e}"))?;
    let staging = staging.ok_or_else(|| "Texture de lecture absente.".to_string())?;

    unsafe {
        context.CopyResource(&staging, src_tex);
    }

    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    unsafe { context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)) }
        .map_err(|e| format!("Impossible de lire l’image capturée : {e}"))?;

    let row_bytes = (w as usize) * 4;
    let mut pixels = vec![0u8; row_bytes * (h as usize)];
    unsafe {
        let src_ptr = mapped.pData as *const u8;
        let pitch = mapped.RowPitch as usize;
        for y in 0..(h as usize) {
            let src_row = std::slice::from_raw_parts(src_ptr.add(y * pitch), row_bytes);
            let dst_row = &mut pixels[y * row_bytes..(y + 1) * row_bytes];
            dst_row.copy_from_slice(src_row);
            for px in dst_row.as_chunks_mut::<4>().0 {
                px[3] = 255;
            }
        }
        context.Unmap(&staging, 0);
    }

    Ok(Picture { bgra: pixels, width: w, height: h })
}

#[derive(Clone, Copy)]
pub enum ImageFormat {
    Png,
    Jpeg,
}

/// Encodes BGRA32 pixels to PNG or JPEG via Windows Imaging Component (WIC),
/// optionally scaling to fit `max_width` while keeping aspect ratio.
pub fn write_bgra_image_wic(
    bgra: &[u8],
    width: u32,
    height: u32,
    max_width: Option<u32>,
    format: ImageFormat,
    dest_path: &Path,
) -> Result<(), String> {
    let factory: IWICImagingFactory =
        unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
            .map_err(|e| format!("Impossible d’initialiser WIC : {e}"))?;

    let stride = width
        .checked_mul(4)
        .ok_or_else(|| "Dimensions d’image invalides.".to_string())?;

    let bitmap = unsafe {
        factory.CreateBitmapFromMemory(width, height, &GUID_WICPixelFormat32bppBGRA, stride, bgra)
    }
    .map_err(|e| format!("Impossible de créer le bitmap WIC : {e}"))?;

    let source: IWICBitmapSource = if let Some(max_w) = max_width.filter(|&mw| mw > 0 && width > mw)
    {
        let target_h = ((height as u64 * max_w as u64) / width.max(1) as u64).max(1) as u32;
        let scaler = unsafe { factory.CreateBitmapScaler() }
            .map_err(|e| format!("Impossible de créer le redimensionneur WIC : {e}"))?;
        unsafe { scaler.Initialize(&bitmap, max_w, target_h, WICBitmapInterpolationModeFant) }
            .map_err(|e| format!("Impossible de redimensionner la miniature : {e}"))?;
        scaler
            .cast()
            .map_err(|e| format!("Source WIC invalide : {e}"))?
    } else {
        bitmap
            .cast()
            .map_err(|e| format!("Source WIC invalide : {e}"))?
    };

    let stream = unsafe { factory.CreateStream() }
        .map_err(|e| format!("Impossible de créer le flux WIC : {e}"))?;
    let hpath = HSTRING::from(dest_path.as_os_str());
    unsafe { stream.InitializeFromFilename(&hpath, GENERIC_WRITE.0) }
        .map_err(|e| format!("Impossible d’ouvrir le fichier image en écriture : {e}"))?;

    let container = match format {
        ImageFormat::Png => GUID_ContainerFormatPng,
        ImageFormat::Jpeg => GUID_ContainerFormatJpeg,
    };
    let encoder = unsafe { factory.CreateEncoder(&container, std::ptr::null()) }
        .map_err(|e| format!("Encodeur d’image WIC indisponible : {e}"))?;
    unsafe { encoder.Initialize(&stream, WICBitmapEncoderNoCache) }
        .map_err(|e| format!("Échec d’initialisation de l’encodeur WIC : {e}"))?;

    let mut frame: Option<IWICBitmapFrameEncode> = None;
    unsafe { encoder.CreateNewFrame(&mut frame, std::ptr::null_mut()) }
        .map_err(|e| format!("Échec de création de trame WIC : {e}"))?;
    let frame = frame.ok_or_else(|| "Trame WIC absente.".to_string())?;

    unsafe { frame.Initialize(None) }
        .map_err(|e| format!("Échec d’initialisation de trame WIC : {e}"))?;
    unsafe { frame.WriteSource(&source, std::ptr::null()) }
        .map_err(|e| format!("Échec d’écriture des pixels WIC : {e}"))?;
    unsafe { frame.Commit() }.map_err(|e| format!("Échec de validation de trame WIC : {e}"))?;
    unsafe { encoder.Commit() }
        .map_err(|e| format!("Échec de finalisation de l’image WIC : {e}"))?;
    Ok(())
}

/// Captures a single full-resolution PNG screenshot directly from the monitor via WGC
/// (used when replay recording is not currently active).
pub fn capture_single_screenshot(monitor: Option<isize>, dest_path: &Path) -> Result<(), String> {
    let picture = grab(monitor)?;
    write_bgra_image_wic(&picture.bgra, picture.width, picture.height, None, ImageFormat::Png, dest_path)
}

/// What the monitor shows at this moment.
pub fn grab(monitor: Option<isize>) -> Result<Picture, String> {
    let cap = CaptureDevice::open(monitor)?;
    let mut capturer = MonitorCapturer::new(&cap)?;

    for _ in 0..20 {
        match capturer.acquire_next(&cap.context, 100) {
            AcquireStatus::NewFrame => break,
            AcquireStatus::Timeout => continue,
            AcquireStatus::AccessLost => {
                return Err(
                    "Capture d’écran interrompue par un changement d’affichage.".to_string()
                );
            }
        }
    }

    if !capturer.has_frame() {
        return Err("Impossible de capturer l’image de l’écran.".to_string());
    }

    read_gpu_texture(&cap.device, &cap.context, capturer.last_frame())
}

/// Windows 10 draws a yellow frame around what is captured, and nothing removes it.
pub fn can_hide_border() -> bool {
    windows::Foundation::Metadata::ApiInformation::IsPropertyPresent(
        windows::core::h!("Windows.Graphics.Capture.GraphicsCaptureSession"),
        windows::core::h!("IsBorderRequired"),
    )
    .unwrap_or(false)
}
