//! Hardware-only asynchronous H.264 Media Foundation encoder bound to D3D11 (`IMFDXGIDeviceManager`).
//!
//! Software/CPU video encoders are explicitly excluded: if no hardware H.264 MFT is available,
//! initialization fails with a clear message instead of encoding on the CPU.

use crate::clips::ring_buffer::{extract_h264_sps_pps, h264_contains_idr, EncodedVideoPacket};
use std::ffi::c_void;
use std::mem::ManuallyDrop;
use windows::core::{Interface, GUID};
use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11Texture2D};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};

/// RAII WinRT + COM multithreaded guard.
pub struct ComGuard(bool);

impl ComGuard {
    pub fn init() -> Self {
        Self(unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe { RoUninitialize() };
        }
    }
}

/// RAII Media Foundation startup/shutdown guard.
pub struct MfGuard(bool);

impl MfGuard {
    pub fn startup() -> Result<Self, String> {
        unsafe { MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET) }
            .map_err(|e| format!("Impossible d’initialiser Media Foundation : {e}"))?;
        Ok(Self(true))
    }
}

impl Drop for MfGuard {
    fn drop(&mut self) {
        if self.0 {
            let _ = unsafe { MFShutdown() };
        }
    }
}

#[inline]
pub fn pack_u64(hi: u32, lo: u32) -> u64 {
    ((hi as u64) << 32) | (lo as u64)
}

#[inline]
pub fn unpack_u64(v: u64) -> (u32, u32) {
    ((v >> 32) as u32, (v & 0xFFFF_FFFF) as u32)
}

/// Picks a sensible H.264 target bitrate (bits/sec) for the output height and frame rate.
pub fn recommended_bitrate(height: u32, fps: u32) -> u32 {
    let base = match height {
        h if h >= 2160 => 38_000_000u32,
        h if h >= 1440 => 22_000_000u32,
        _ => 14_000_000u32,
    };
    if fps <= 30 {
        (base * 2) / 3
    } else {
        base
    }
}

fn enum_hardware_h264_activates() -> Result<Vec<IMFActivate>, String> {
    let output_info = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: MFVideoFormat_H264,
    };

    let mut raw_ptr: *mut Option<IMFActivate> = std::ptr::null_mut();
    let mut count = 0u32;

    // Strictly hardware + async MFTs only; never include synchronous/software CPU encoders.
    let flags = MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_ASYNCMFT | MFT_ENUM_FLAG_SORTANDFILTER;

    unsafe {
        MFTEnumEx(
            MFT_CATEGORY_VIDEO_ENCODER,
            flags,
            None,
            Some(&output_info),
            &mut raw_ptr,
            &mut count,
        )
    }
    .map_err(|e| format!("Impossible d’énumérer les encodeurs vidéo matériels : {e}"))?;

    let mut list = Vec::with_capacity(count as usize);
    if !raw_ptr.is_null() {
        unsafe {
            let slice = std::slice::from_raw_parts_mut(raw_ptr, count as usize);
            for slot in slice {
                if let Some(act) = slot.take() {
                    list.push(act);
                }
            }
            CoTaskMemFree(Some(raw_ptr as *const c_void));
        }
    }

    if list.is_empty() {
        return Err(
            "Aucun encodeur matériel H.264 disponible (l’encodage logiciel est désactivé)."
                .to_string(),
        );
    }

    Ok(list)
}

fn activate_friendly_name(act: &IMFActivate) -> String {
    let mut buf = [0u16; 256];
    let mut len = 0u32;
    if unsafe { act.GetString(&MFT_FRIENDLY_NAME_Attribute, &mut buf, Some(&mut len)) }.is_ok() {
        let end = (len as usize).min(buf.len());
        String::from_utf16_lossy(&buf[..end])
            .trim_end_matches('\0')
            .to_string()
    } else {
        "Encodeur matériel H.264".to_string()
    }
}

/// Checks whether at least one hardware H.264 Media Foundation encoder is present.
pub fn probe_hardware_h264_encoder() -> Result<String, String> {
    let _com = ComGuard::init();
    let _mf = MfGuard::startup()?;
    let activates = enum_hardware_h264_activates()?;
    Ok(activate_friendly_name(&activates[0]))
}

/// Event yielded by polling the asynchronous H.264 MFT.
pub enum EncoderPoll {
    NeedInput,
    Output(EncodedVideoPacket, Option<Vec<u8>>),
    NoEvents,
}

/// Asynchronous hardware H.264 MFT configured with a D3D11 device manager.
pub struct HardwareH264Encoder {
    mft: IMFTransform,
    event_gen: IMFMediaEventGenerator,
    _d3d_manager: IMFDXGIDeviceManager,
    in_stream_id: u32,
    out_stream_id: u32,
    provides_samples: bool,
    output_buf_size: u32,
    pub sequence_header: Vec<u8>,
    pub fps: u32,
    pub bitrate: u32,
}

impl HardwareH264Encoder {
    pub fn new(
        d3d_device: &ID3D11Device,
        width: u32,
        height: u32,
        fps: u32,
    ) -> Result<Self, String> {
        let activates = enum_hardware_h264_activates()?;
        let bitrate = recommended_bitrate(height, fps);

        let mut reset_token = 0u32;
        let mut d3d_manager: Option<IMFDXGIDeviceManager> = None;
        unsafe { MFCreateDXGIDeviceManager(&mut reset_token, &mut d3d_manager) }.map_err(|e| {
            format!("Impossible de créer le gestionnaire DXGI Media Foundation : {e}")
        })?;
        let d3d_manager =
            d3d_manager.ok_or_else(|| "Gestionnaire DXGI Media Foundation absent.".to_string())?;
        unsafe { d3d_manager.ResetDevice(d3d_device, reset_token) }
            .map_err(|e| format!("Impossible de lier Direct3D 11 à Media Foundation : {e}"))?;

        let mut last_err = String::from("Aucun encodeur matériel H.264 compatible.");
        for act in &activates {
            let name = activate_friendly_name(act);
            match Self::try_init_activate(act, &d3d_manager, width, height, fps, bitrate) {
                Ok(enc) => return Ok(enc),
                Err(err) => {
                    last_err = format!("{name} : {err}");
                }
            }
        }

        Err(format!(
            "Aucun encodeur matériel H.264 utilisable ({last_err})."
        ))
    }

    fn try_init_activate(
        act: &IMFActivate,
        d3d_manager: &IMFDXGIDeviceManager,
        width: u32,
        height: u32,
        fps: u32,
        bitrate: u32,
    ) -> Result<Self, String> {
        let mft: IMFTransform =
            unsafe { act.ActivateObject() }.map_err(|e| format!("échec d’activation ({e})"))?;

        let attrs = unsafe { mft.GetAttributes() }
            .map_err(|e| format!("attributs MFT inaccessibles ({e})"))?;

        // Mandatory unlock for asynchronous hardware MFTs.
        let is_async = unsafe { attrs.GetUINT32(&MF_TRANSFORM_ASYNC) }.unwrap_or(0);
        if is_async != 0 {
            unsafe { attrs.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1) }
                .map_err(|e| format!("déverrouillage asynchrone refusé ({e})"))?;
        }

        // Bind the shared D3D11 device so NV12 textures stay on the GPU.
        unsafe { mft.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, d3d_manager.as_raw() as usize) }
            .map_err(|e| format!("liaison D3D11 refusée ({e})"))?;

        let (in_stream_id, out_stream_id) = query_stream_ids(&mft);

        // Configure low-overhead replay parameters (1s GOP, 0 B-frames, hardware VBR/CBR).
        configure_codec_api(&mft, fps, bitrate);

        // Video encoder MFTs require setting output type before input type.
        set_h264_output_type(&mft, out_stream_id, width, height, fps, bitrate)?;
        set_nv12_input_type(&mft, in_stream_id, width, height, fps)?;

        // Re-apply GOP & B-frame settings after media types in case driver resets defaults.
        configure_codec_api(&mft, fps, bitrate);

        let out_info = unsafe { mft.GetOutputStreamInfo(out_stream_id) }
            .map_err(|e| format!("infos flux sortie MFT invalides ({e})"))?;
        let provides_samples = (out_info.dwFlags
            & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0)
                as u32)
            != 0;
        let output_buf_size = out_info.cbSize.max(512 * 1024);

        let sequence_header = read_sequence_header(&mft, out_stream_id);

        unsafe {
            mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)
                .map_err(|e| format!("BEGIN_STREAMING refusé ({e})"))?;
            mft.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)
                .map_err(|e| format!("START_OF_STREAM refusé ({e})"))?;
        }

        let event_gen: IMFMediaEventGenerator = mft
            .cast()
            .map_err(|e| format!("générateur d’événements MFT absent ({e})"))?;

        Ok(Self {
            mft,
            event_gen,
            _d3d_manager: d3d_manager.clone(),
            in_stream_id,
            out_stream_id,
            provides_samples,
            output_buf_size,
            sequence_header,
            fps,
            bitrate,
        })
    }

    /// Submits a GPU NV12 texture wrapped in a Media Foundation sample to the hardware encoder.
    pub fn process_input_texture(
        &self,
        nv12_tex: &ID3D11Texture2D,
        pts_100ns: i64,
        duration_100ns: i64,
    ) -> Result<(), String> {
        let buffer =
            unsafe { MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, nv12_tex, 0, false) }
                .map_err(|e| format!("Impossible de créer le tampon DXGI : {e}"))?;

        if let Ok(buf2d) = buffer.cast::<IMF2DBuffer>() {
            if let Ok(len) = unsafe { buf2d.GetContiguousLength() } {
                let _ = unsafe { buffer.SetCurrentLength(len) };
            }
        }

        let sample = unsafe { MFCreateSample() }
            .map_err(|e| format!("Impossible de créer l’échantillon vidéo : {e}"))?;
        unsafe {
            sample
                .AddBuffer(&buffer)
                .map_err(|e| format!("Ajout tampon vidéo échoué : {e}"))?;
            sample
                .SetSampleTime(pts_100ns)
                .map_err(|e| format!("Horodatage vidéo échoué : {e}"))?;
            sample
                .SetSampleDuration(duration_100ns)
                .map_err(|e| format!("Durée vidéo échouée : {e}"))?;
            self.mft
                .ProcessInput(self.in_stream_id, &sample, 0)
                .map_err(|e| format!("Encodage matériel ProcessInput échoué : {e}"))?;
        }
        Ok(())
    }

    /// Polls one ready event from the async MFT without blocking.
    pub fn poll_event(&mut self) -> Result<EncoderPoll, String> {
        let event = match unsafe { self.event_gen.GetEvent(MF_EVENT_FLAG_NO_WAIT) } {
            Ok(ev) => ev,
            Err(e) if e.code() == MF_E_NO_EVENTS_AVAILABLE => return Ok(EncoderPoll::NoEvents),
            Err(e) => return Err(format!("Erreur événement encodeur matériel : {e}")),
        };

        let ev_type = unsafe { event.GetType() }
            .map_err(|e| format!("Impossible de lire le type d’événement MFT : {e}"))?;

        if ev_type == METransformNeedInput.0 as u32 {
            return Ok(EncoderPoll::NeedInput);
        }

        if ev_type == METransformHaveOutput.0 as u32 {
            return self.drain_one_output();
        }

        Ok(EncoderPoll::NoEvents)
    }

    fn drain_one_output(&mut self) -> Result<EncoderPoll, String> {
        let pre_sample = if self.provides_samples {
            None
        } else {
            let s = unsafe { MFCreateSample() }
                .map_err(|e| format!("Allocation échantillon sortie échouée : {e}"))?;
            let b = unsafe { MFCreateMemoryBuffer(self.output_buf_size) }
                .map_err(|e| format!("Allocation tampon sortie échouée : {e}"))?;
            unsafe { s.AddBuffer(&b) }.map_err(|e| format!("Ajout tampon sortie échoué : {e}"))?;
            Some(s)
        };

        let mut out_buf = MFT_OUTPUT_DATA_BUFFER {
            dwStreamID: self.out_stream_id,
            pSample: ManuallyDrop::new(pre_sample),
            dwStatus: 0,
            pEvents: ManuallyDrop::new(None),
        };
        let mut status = 0u32;

        let hr = unsafe {
            self.mft
                .ProcessOutput(0, std::slice::from_mut(&mut out_buf), &mut status)
        };

        let sample_opt = unsafe { ManuallyDrop::take(&mut out_buf.pSample) };
        let events_opt = unsafe { ManuallyDrop::take(&mut out_buf.pEvents) };
        drop(events_opt);

        if let Err(e) = hr {
            if e.code() == MF_E_TRANSFORM_STREAM_CHANGE {
                if let Ok(new_type) =
                    unsafe { self.mft.GetOutputAvailableType(self.out_stream_id, 0) }
                {
                    let _ = unsafe { self.mft.SetOutputType(self.out_stream_id, &new_type, 0) };
                    let hdr = read_sequence_header(&self.mft, self.out_stream_id);
                    if !hdr.is_empty() {
                        self.sequence_header = hdr;
                    }
                }
                return Ok(EncoderPoll::NoEvents);
            }
            if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT {
                return Ok(EncoderPoll::NoEvents);
            }
            return Err(format!("Erreur ProcessOutput encodeur H.264 : {e}"));
        }

        let Some(sample) = sample_opt else {
            return Ok(EncoderPoll::NoEvents);
        };

        let data = copy_sample_bytes(&sample)?;
        if data.is_empty() {
            return Ok(EncoderPoll::NoEvents);
        }

        let pts_100ns = unsafe { sample.GetSampleTime() }.unwrap_or(0);
        let default_dur = 10_000_000i64 / (self.fps.max(1) as i64);
        let duration_100ns = unsafe { sample.GetSampleDuration() }
            .ok()
            .filter(|&d| d > 0)
            .unwrap_or(default_dur);

        let clean_point =
            unsafe { sample.GetUINT32(&MFSampleExtension_CleanPoint) }.unwrap_or(0) != 0;
        let is_keyframe = clean_point || h264_contains_idr(&data);

        let mut new_header = None;
        if self.sequence_header.is_empty() {
            let hdr = read_sequence_header(&self.mft, self.out_stream_id);
            if !hdr.is_empty() {
                self.sequence_header = hdr.clone();
                new_header = Some(hdr);
            } else if let Some(inline) = extract_h264_sps_pps(&data) {
                self.sequence_header = inline.clone();
                new_header = Some(inline);
            }
        }

        Ok(EncoderPoll::Output(
            EncodedVideoPacket {
                pts_100ns,
                duration_100ns,
                is_keyframe,
                data,
            },
            new_header,
        ))
    }
}

impl Drop for HardwareH264Encoder {
    fn drop(&mut self) {
        unsafe {
            let _ = self.mft.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0);
            let _ = self.mft.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0);
            let _ = self.mft.ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
            // Release D3D manager association before dropping MFT to avoid driver ref cycles.
            let _ = self.mft.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, 0);
        }
    }
}

fn query_stream_ids(mft: &IMFTransform) -> (u32, u32) {
    let mut in_ids = [0u32; 1];
    let mut out_ids = [0u32; 1];
    if unsafe { mft.GetStreamIDs(&mut in_ids, &mut out_ids) }.is_ok() {
        (in_ids[0], out_ids[0])
    } else {
        (0, 0)
    }
}

fn configure_codec_api(mft: &IMFTransform, fps: u32, bitrate: u32) {
    let Ok(codec) = mft.cast::<ICodecAPI>() else {
        return;
    };

    let set_u32 = |guid: &GUID, val: u32| {
        let v = VARIANT::from(val);
        let _ = unsafe { codec.SetValue(guid, &v) };
    };

    // Unconstrained VBR (1) or CBR (0) with target bitrate.
    set_u32(
        &CODECAPI_AVEncCommonRateControlMode,
        eAVEncCommonRateControlMode_UnconstrainedVBR.0 as u32,
    );
    set_u32(&CODECAPI_AVEncCommonMeanBitRate, bitrate);
    // 1-second GOP ensures circular buffer always trims cleanly on a keyframe within ~1s.
    set_u32(&CODECAPI_AVEncMPVGOPSize, fps.max(1));
    // Disable B-frames so PTS == DTS and minimal GPU surfaces stay in flight.
    set_u32(&CODECAPI_AVEncMPVDefaultBPictureCount, 0);
    set_u32(&CODECAPI_AVEncCommonQualityVsSpeed, 33);
}

fn set_h264_output_type(
    mft: &IMFTransform,
    out_stream_id: u32,
    width: u32,
    height: u32,
    fps: u32,
    bitrate: u32,
) -> Result<(), String> {
    let profiles = [
        Some(eAVEncH264VProfile_High.0 as u32),
        Some(eAVEncH264VProfile_Main.0 as u32),
        None,
    ];

    let mut last_err = String::new();
    for profile in profiles {
        let out_type = unsafe { MFCreateMediaType() }
            .map_err(|e| format!("création MediaType sortie échouée ({e})"))?;
        unsafe {
            out_type
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .map_err(|e| e.to_string())?;
            out_type
                .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)
                .map_err(|e| e.to_string())?;
            out_type
                .SetUINT32(&MF_MT_AVG_BITRATE, bitrate)
                .map_err(|e| e.to_string())?;
            out_type
                .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
                .map_err(|e| e.to_string())?;
            out_type
                .SetUINT64(&MF_MT_FRAME_SIZE, pack_u64(width, height))
                .map_err(|e| e.to_string())?;
            out_type
                .SetUINT64(&MF_MT_FRAME_RATE, pack_u64(fps, 1))
                .map_err(|e| e.to_string())?;
            out_type
                .SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u64(1, 1))
                .map_err(|e| e.to_string())?;
            let _ = out_type.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32);
            let _ = out_type.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32);
            let _ = out_type.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32);
            let _ = out_type.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32);
            if let Some(p) = profile {
                let _ = out_type.SetUINT32(&MF_MT_MPEG2_PROFILE, p);
            }
        }
        match unsafe { mft.SetOutputType(out_stream_id, &out_type, 0) } {
            Ok(()) => return Ok(()),
            Err(e) => last_err = e.to_string(),
        }
    }

    Err(format!("type de sortie H.264 refusé ({last_err})"))
}

fn set_nv12_input_type(
    mft: &IMFTransform,
    in_stream_id: u32,
    width: u32,
    height: u32,
    fps: u32,
) -> Result<(), String> {
    // Prefer matching an advertised NV12 input type first, then configure dimensions/rate.
    let mut idx = 0u32;
    while let Ok(avail) = unsafe { mft.GetInputAvailableType(in_stream_id, idx) } {
        idx += 1;
        if unsafe { avail.GetGUID(&MF_MT_SUBTYPE) }.ok() == Some(MFVideoFormat_NV12) {
            unsafe {
                let _ =
                    avail.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32);
                let _ = avail.SetUINT64(&MF_MT_FRAME_SIZE, pack_u64(width, height));
                let _ = avail.SetUINT64(&MF_MT_FRAME_RATE, pack_u64(fps, 1));
                let _ = avail.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u64(1, 1));
            }
            if unsafe { mft.SetInputType(in_stream_id, &avail, 0) }.is_ok() {
                return Ok(());
            }
        }
    }

    let in_type = unsafe { MFCreateMediaType() }
        .map_err(|e| format!("création MediaType entrée échouée ({e})"))?;
    unsafe {
        in_type
            .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
            .map_err(|e| e.to_string())?;
        in_type
            .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)
            .map_err(|e| e.to_string())?;
        in_type
            .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
            .map_err(|e| e.to_string())?;
        in_type
            .SetUINT64(&MF_MT_FRAME_SIZE, pack_u64(width, height))
            .map_err(|e| e.to_string())?;
        in_type
            .SetUINT64(&MF_MT_FRAME_RATE, pack_u64(fps, 1))
            .map_err(|e| e.to_string())?;
        in_type
            .SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u64(1, 1))
            .map_err(|e| e.to_string())?;
        mft.SetInputType(in_stream_id, &in_type, 0)
            .map_err(|e| format!("type d’entrée NV12 refusé ({e})"))?;
    }
    Ok(())
}

fn read_sequence_header(mft: &IMFTransform, out_stream_id: u32) -> Vec<u8> {
    let Ok(cur) = (unsafe { mft.GetOutputCurrentType(out_stream_id) }) else {
        return Vec::new();
    };
    let Ok(len) = (unsafe { cur.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER) }) else {
        return Vec::new();
    };
    if len == 0 {
        return Vec::new();
    }
    let mut buf = vec![0u8; len as usize];
    if unsafe { cur.GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut buf, None) }.is_ok() {
        buf
    } else {
        Vec::new()
    }
}

pub fn copy_sample_bytes(sample: &IMFSample) -> Result<Vec<u8>, String> {
    let buffer = unsafe { sample.ConvertToContiguousBuffer() }
        .map_err(|e| format!("Lecture tampon Media Foundation échouée : {e}"))?;
    let mut ptr: *mut u8 = std::ptr::null_mut();
    let mut cur_len = 0u32;
    unsafe { buffer.Lock(&mut ptr, None, Some(&mut cur_len)) }
        .map_err(|e| format!("Verrouillage tampon Media Foundation échoué : {e}"))?;

    let bytes = if ptr.is_null() || cur_len == 0 {
        Vec::new()
    } else {
        unsafe { std::slice::from_raw_parts(ptr, cur_len as usize) }.to_vec()
    };

    let _ = unsafe { buffer.Unlock() };
    Ok(bytes)
}
