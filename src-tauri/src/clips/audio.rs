//! System audio capture via WASAPI Loopback (`eRender` only — microphone is NEVER captured)
//! encoded to AAC-LC via Media Foundation, synchronized on the QPC clock.

use crate::clips::capture::qpc_now_100ns;
use crate::clips::encoder::{copy_sample_bytes, ComGuard, MfGuard};
use crate::clips::ring_buffer::{
    AudioCodecConfig, EncodedAudioPacket, ReplayRingBuffer, TICKS_PER_SEC,
};
use std::ffi::c_void;
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use windows::core::GUID;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::KernelStreaming::{KSDATAFORMAT_SUBTYPE_PCM, WAVE_FORMAT_EXTENSIBLE};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::Media::Multimedia::{KSDATAFORMAT_SUBTYPE_IEEE_FLOAT, WAVE_FORMAT_IEEE_FLOAT};
use windows::Win32::System::Com::{
    CoCreateInstance, CoTaskMemFree, CLSCTX_ALL, CLSCTX_INPROC_SERVER,
};

const AAC_TARGET_BITRATE_BYTES_PER_SEC: u32 = 24_000; // 192 kbps
const SILENCE_GAP_100NS: i64 = 250_000; // 25 ms
const SILENCE_CHUNK_MS: u32 = 20;

#[derive(Clone, Copy)]
enum PcmSourceFormat {
    Float32,
    Int16,
    Int32,
}

/// The sound of a clip follows Windows: a headset plugged in during the game becomes the output, and the
/// former one stays silent without any error.
struct OutputWatch {
    opened: Option<String>,
    checked: Instant,
}

impl OutputWatch {
    const EVERY: Duration = Duration::from_secs(1);

    fn new(opened: Option<String>, now: Instant) -> Self {
        Self { opened, checked: now }
    }

    fn has_moved(&mut self, now: Instant, current: impl FnOnce() -> Option<String>) -> bool {
        if now.duration_since(self.checked) < Self::EVERY {
            return false;
        }
        self.checked = now;
        // No output at all for a moment: the opened one says so by itself if it is gone
        current().is_some_and(|id| self.opened.as_ref() != Some(&id))
    }
}

struct LoopbackCapture {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    src_rate: u32,
    src_channels: usize,
    src_fmt: PcmSourceFormat,
}

impl LoopbackCapture {
    /// Opens the default Windows playback output (`eRender`) in loopback mode.
    /// Microphone (`eCapture`) is never enumerated or opened.
    fn open() -> Result<Self, String> {
        let enumerator: IMMDeviceEnumerator =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
                .map_err(|e| format!("Énumérateur audio WASAPI indisponible : {e}"))?;
        let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }
            .map_err(|e| format!("Sortie audio système introuvable : {e}"))?;
        let client: IAudioClient = unsafe { device.Activate(CLSCTX_ALL, None) }
            .map_err(|e| format!("Impossible d’activer le client audio WASAPI : {e}"))?;

        let mix_ptr = unsafe { client.GetMixFormat() }
            .map_err(|e| format!("Impossible de lire le format audio système : {e}"))?;
        if mix_ptr.is_null() {
            return Err("Format audio système vide.".to_string());
        }

        let (src_rate, src_channels, src_fmt) = unsafe { parse_wave_format(mix_ptr) }?;

        let init_res = unsafe {
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK,
                1_000_000, // 100 ms buffer
                0,
                mix_ptr,
                None,
            )
        };
        unsafe { CoTaskMemFree(Some(mix_ptr as *const c_void)) };
        init_res.map_err(|e| format!("Échec d’initialisation WASAPI loopback : {e}"))?;

        let capture: IAudioCaptureClient = unsafe { client.GetService() }
            .map_err(|e| format!("Service de capture WASAPI indisponible : {e}"))?;
        unsafe { client.Start() }
            .map_err(|e| format!("Impossible de démarrer la capture audio système : {e}"))?;

        Ok(Self {
            client,
            capture,
            src_rate,
            src_channels,
            src_fmt,
        })
    }

    fn target_aac_rate(&self) -> u32 {
        if self.src_rate == 44_100 {
            44_100
        } else {
            48_000
        }
    }
}

impl Drop for LoopbackCapture {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
    }
}

unsafe fn parse_wave_format(
    ptr: *const WAVEFORMATEX,
) -> Result<(u32, usize, PcmSourceFormat), String> {
    let wf = &*ptr;
    let rate = wf.nSamplesPerSec;
    let channels = (wf.nChannels as usize).max(1);
    let bits = wf.wBitsPerSample;
    let tag = wf.wFormatTag as u32;

    let fmt = if tag == WAVE_FORMAT_IEEE_FLOAT {
        PcmSourceFormat::Float32
    } else if tag == WAVE_FORMAT_PCM {
        match bits {
            16 => PcmSourceFormat::Int16,
            32 => PcmSourceFormat::Int32,
            _ => return Err(format!("Profondeur PCM non prise en charge ({bits} bits).")),
        }
    } else if tag == WAVE_FORMAT_EXTENSIBLE {
        let ext = &*(ptr as *const WAVEFORMATEXTENSIBLE);
        let sub: GUID = ext.SubFormat;
        if sub == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT {
            PcmSourceFormat::Float32
        } else if sub == KSDATAFORMAT_SUBTYPE_PCM {
            match bits {
                16 => PcmSourceFormat::Int16,
                32 => PcmSourceFormat::Int32,
                _ => {
                    return Err(format!(
                        "Profondeur PCM extensible non prise en charge ({bits} bits)."
                    ))
                }
            }
        } else {
            return Err("Format audio WASAPI non PCM.".to_string());
        }
    } else {
        return Err(format!("Format audio WASAPI inconnu (tag {tag})."));
    };

    Ok((rate, channels, fmt))
}

struct AacEncoder {
    mft: IMFTransform,
    sample_rate: u32,
    output_buf_size: u32,
    provides_samples: bool,
    config: AudioCodecConfig,
}

impl AacEncoder {
    fn new(sample_rate: u32) -> Result<Self, String> {
        let mft: IMFTransform =
            unsafe { CoCreateInstance(&AACMFTEncoder, None, CLSCTX_INPROC_SERVER) }
                .map_err(|e| format!("Encodeur AAC Media Foundation indisponible : {e}"))?;

        let in_type = unsafe { MFCreateMediaType() }
            .map_err(|e| format!("Création type PCM échouée : {e}"))?;
        unsafe {
            in_type
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)
                .map_err(|e| e.to_string())?;
            in_type
                .SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)
                .map_err(|e| e.to_string())?;
            in_type
                .SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)
                .map_err(|e| e.to_string())?;
            in_type
                .SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, sample_rate)
                .map_err(|e| e.to_string())?;
            in_type
                .SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)
                .map_err(|e| e.to_string())?;
            in_type
                .SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)
                .map_err(|e| e.to_string())?;
            in_type
                .SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, sample_rate * 4)
                .map_err(|e| e.to_string())?;
            mft.SetInputType(0, &in_type, 0)
                .map_err(|e| format!("Configuration entrée PCM AAC échouée : {e}"))?;
        }

        let out_type = unsafe { MFCreateMediaType() }
            .map_err(|e| format!("Création type AAC échouée : {e}"))?;
        unsafe {
            out_type
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)
                .map_err(|e| e.to_string())?;
            out_type
                .SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC)
                .map_err(|e| e.to_string())?;
            out_type
                .SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)
                .map_err(|e| e.to_string())?;
            out_type
                .SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, sample_rate)
                .map_err(|e| e.to_string())?;
            out_type
                .SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)
                .map_err(|e| e.to_string())?;
            out_type
                .SetUINT32(
                    &MF_MT_AUDIO_AVG_BYTES_PER_SECOND,
                    AAC_TARGET_BITRATE_BYTES_PER_SEC,
                )
                .map_err(|e| e.to_string())?;
            out_type
                .SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, 0)
                .map_err(|e| e.to_string())?;
            out_type
                .SetUINT32(&MF_MT_AAC_AUDIO_PROFILE_LEVEL_INDICATION, 0x29)
                .map_err(|e| e.to_string())?;
            mft.SetOutputType(0, &out_type, 0)
                .map_err(|e| format!("Configuration sortie AAC échouée : {e}"))?;
        }

        let cur_out = unsafe { mft.GetOutputCurrentType(0) }
            .map_err(|e| format!("Lecture type AAC courant échouée : {e}"))?;
        let user_data = read_blob(&cur_out, &MF_MT_USER_DATA);

        let out_info = unsafe { mft.GetOutputStreamInfo(0) }
            .map_err(|e| format!("Infos flux sortie AAC échouées : {e}"))?;
        let provides_samples = (out_info.dwFlags
            & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0)
                as u32)
            != 0;
        let output_buf_size = out_info.cbSize.max(16 * 1024);

        unsafe {
            let _ = mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0);
            let _ = mft.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0);
        }

        Ok(Self {
            mft,
            sample_rate,
            output_buf_size,
            provides_samples,
            config: AudioCodecConfig {
                sample_rate,
                channels: 2,
                avg_bytes_per_sec: AAC_TARGET_BITRATE_BYTES_PER_SEC,
                user_data,
            },
        })
    }

    fn encode_pcm(
        &self,
        stereo_i16: &[i16],
        pts_100ns: i64,
        out_packets: &mut Vec<EncodedAudioPacket>,
    ) -> Result<(), String> {
        if stereo_i16.is_empty() {
            return Ok(());
        }
        let frames = (stereo_i16.len() / 2) as i64;
        let dur_100ns = (frames * TICKS_PER_SEC) / (self.sample_rate as i64);
        let byte_len = (stereo_i16.len() * 2) as u32;

        let buffer = unsafe { MFCreateMemoryBuffer(byte_len) }
            .map_err(|e| format!("Allocation tampon PCM échouée : {e}"))?;
        let mut ptr: *mut u8 = std::ptr::null_mut();
        unsafe { buffer.Lock(&mut ptr, None, None) }
            .map_err(|e| format!("Verrouillage tampon PCM échoué : {e}"))?;
        unsafe {
            std::ptr::copy_nonoverlapping(stereo_i16.as_ptr() as *const u8, ptr, byte_len as usize);
            let _ = buffer.Unlock();
            buffer
                .SetCurrentLength(byte_len)
                .map_err(|e| format!("Longueur tampon PCM échouée : {e}"))?;
        }

        let sample = unsafe { MFCreateSample() }
            .map_err(|e| format!("Création échantillon PCM échouée : {e}"))?;
        unsafe {
            sample.AddBuffer(&buffer).map_err(|e| e.to_string())?;
            sample.SetSampleTime(pts_100ns).map_err(|e| e.to_string())?;
            sample
                .SetSampleDuration(dur_100ns)
                .map_err(|e| e.to_string())?;
            self.mft
                .ProcessInput(0, &sample, 0)
                .map_err(|e| format!("Encodage AAC ProcessInput échoué : {e}"))?;
        }

        self.drain_outputs(out_packets)
    }

    fn drain_outputs(&self, out_packets: &mut Vec<EncodedAudioPacket>) -> Result<(), String> {
        loop {
            let pre_sample = if self.provides_samples {
                None
            } else {
                let s = unsafe { MFCreateSample() }
                    .map_err(|e| format!("Allocation échantillon AAC échouée : {e}"))?;
                let b = unsafe { MFCreateMemoryBuffer(self.output_buf_size) }
                    .map_err(|e| format!("Allocation tampon AAC échouée : {e}"))?;
                unsafe { s.AddBuffer(&b) }.map_err(|e| e.to_string())?;
                Some(s)
            };

            let mut out_buf = MFT_OUTPUT_DATA_BUFFER {
                dwStreamID: 0,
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

            match hr {
                Ok(()) => {
                    if let Some(sample) = sample_opt {
                        let data = copy_sample_bytes(&sample)?;
                        if !data.is_empty() {
                            let pts_100ns = unsafe { sample.GetSampleTime() }.unwrap_or(0);
                            let default_dur = (1024 * TICKS_PER_SEC) / (self.sample_rate as i64);
                            let duration_100ns = unsafe { sample.GetSampleDuration() }
                                .ok()
                                .filter(|&d| d > 0)
                                .unwrap_or(default_dur);
                            out_packets.push(EncodedAudioPacket {
                                pts_100ns,
                                duration_100ns,
                                data,
                            });
                        }
                    }
                }
                Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => break,
                Err(e) => return Err(format!("Encodage AAC ProcessOutput échoué : {e}")),
            }
        }
        Ok(())
    }
}

impl Drop for AacEncoder {
    fn drop(&mut self) {
        unsafe {
            let _ = self.mft.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0);
            let _ = self.mft.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0);
            let _ = self.mft.ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
        }
    }
}

fn read_blob(mt: &IMFMediaType, key: &GUID) -> Vec<u8> {
    let Ok(len) = (unsafe { mt.GetBlobSize(key) }) else {
        return Vec::new();
    };
    if len == 0 {
        return Vec::new();
    }
    let mut buf = vec![0u8; len as usize];
    if unsafe { mt.GetBlob(key, &mut buf, None) }.is_ok() {
        buf
    } else {
        Vec::new()
    }
}

/// Runs the WASAPI loopback + AAC encoding thread until `stop` becomes `true`.
pub fn run_audio_loop(stop: Arc<AtomicBool>, ring: Arc<Mutex<ReplayRingBuffer>>) {
    let _com = ComGuard::init();
    let Ok(_mf) = MfGuard::startup() else {
        return;
    };

    let mut backoff_ms = 100u64;
    // The whole clip keeps the rate of its first output: a player reads a sound track at one speed only
    let mut clip_rate = None;

    while !stop.load(Ordering::Relaxed) {
        // Read before opening: a change in between is seen one second later
        let output = crate::audio::current_defaults().main;
        let loopback = match LoopbackCapture::open() {
            Ok(lb) => {
                backoff_ms = 100;
                lb
            }
            Err(_) => {
                sleep_interruptible(&stop, backoff_ms);
                backoff_ms = (backoff_ms * 2).min(2000);
                continue;
            }
        };

        let target_rate = *clip_rate.get_or_insert(loopback.target_aac_rate());
        let encoder = match AacEncoder::new(target_rate) {
            Ok(enc) => enc,
            Err(_) => {
                sleep_interruptible(&stop, backoff_ms);
                backoff_ms = (backoff_ms * 2).min(2000);
                continue;
            }
        };

        if let Ok(mut guard) = ring.lock() {
            guard.set_audio_config(encoder.config.clone());
        }

        let mut next_pts_100ns = qpc_now_100ns();
        let mut last_activity_qpc = next_pts_100ns;
        let mut stereo_buf: Vec<i16> = Vec::with_capacity(4096);
        let mut encoded_packets: Vec<EncodedAudioPacket> = Vec::with_capacity(8);
        let mut watch = OutputWatch::new(output, Instant::now());

        while !stop.load(Ordering::Relaxed) {
            let mut got_packet = false;
            let mut invalidated =
                watch.has_moved(Instant::now(), || crate::audio::current_defaults().main);

            loop {
                let packet_frames = match unsafe { loopback.capture.GetNextPacketSize() } {
                    Ok(n) => n,
                    Err(_) => {
                        invalidated = true;
                        break;
                    }
                };
                if packet_frames == 0 {
                    break;
                }

                let mut data_ptr: *mut u8 = std::ptr::null_mut();
                let mut num_frames = 0u32;
                let mut flags = 0u32;
                let mut qpc_pos = 0u64;

                let hr = unsafe {
                    loopback.capture.GetBuffer(
                        &mut data_ptr,
                        &mut num_frames,
                        &mut flags,
                        None,
                        Some(&mut qpc_pos),
                    )
                };
                if hr.is_err() {
                    invalidated = true;
                    break;
                }

                let silent =
                    (flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)) != 0 || data_ptr.is_null();
                stereo_buf.clear();
                convert_to_stereo_i16(
                    data_ptr,
                    num_frames as usize,
                    loopback.src_channels,
                    loopback.src_fmt,
                    loopback.src_rate,
                    target_rate,
                    silent,
                    &mut stereo_buf,
                );
                let _ = unsafe { loopback.capture.ReleaseBuffer(num_frames) };

                if stereo_buf.is_empty() {
                    continue;
                }

                got_packet = true;
                let now_qpc = qpc_now_100ns();
                last_activity_qpc = now_qpc;

                let chunk_frames = (stereo_buf.len() / 2) as i64;
                let chunk_dur = (chunk_frames * TICKS_PER_SEC) / (target_rate as i64);

                // `qpc_pos` from WASAPI is already in 100ns units on the QPC clock.
                let raw_qpc = qpc_pos as i64;
                let measured_pts = if raw_qpc > 0 && (now_qpc - raw_qpc).abs() < 2 * TICKS_PER_SEC {
                    raw_qpc
                } else {
                    now_qpc - chunk_dur
                };

                // Re-sync gently if drifted by more than 40 ms while staying monotonic.
                if (measured_pts - next_pts_100ns).abs() > 400_000 {
                    next_pts_100ns = measured_pts.max(next_pts_100ns);
                }

                encoded_packets.clear();
                if encoder
                    .encode_pcm(&stereo_buf, next_pts_100ns, &mut encoded_packets)
                    .is_ok()
                {
                    next_pts_100ns += chunk_dur;
                    if !encoded_packets.is_empty() {
                        if let Ok(mut guard) = ring.lock() {
                            for pkt in encoded_packets.drain(..) {
                                guard.push_audio(pkt);
                            }
                        }
                    }
                }
            }

            if invalidated {
                break;
            }

            // When no application is playing audio, WASAPI loopback produces 0 packets.
            // Inject aligned silence chunks so the MP4 always carries a continuous AAC track.
            if !got_packet {
                let now_qpc = qpc_now_100ns();
                if now_qpc - last_activity_qpc >= SILENCE_GAP_100NS {
                    let silence_frames = ((target_rate * SILENCE_CHUNK_MS) / 1000) as usize;
                    stereo_buf.clear();
                    stereo_buf.resize(silence_frames * 2, 0i16);
                    let chunk_dur = (silence_frames as i64 * TICKS_PER_SEC) / (target_rate as i64);

                    if next_pts_100ns + chunk_dur < now_qpc - 400_000 {
                        next_pts_100ns = now_qpc - chunk_dur;
                    }

                    encoded_packets.clear();
                    if encoder
                        .encode_pcm(&stereo_buf, next_pts_100ns, &mut encoded_packets)
                        .is_ok()
                    {
                        next_pts_100ns += chunk_dur;
                        last_activity_qpc = now_qpc;
                        if !encoded_packets.is_empty() {
                            if let Ok(mut guard) = ring.lock() {
                                for pkt in encoded_packets.drain(..) {
                                    guard.push_audio(pkt);
                                }
                            }
                        }
                    }
                }
                thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

fn sleep_interruptible(stop: &AtomicBool, total_ms: u64) {
    let mut left = total_ms;
    while left > 0 && !stop.load(Ordering::Relaxed) {
        let step = left.min(50);
        thread::sleep(Duration::from_millis(step));
        left -= step;
    }
}

#[allow(clippy::too_many_arguments)]
fn convert_to_stereo_i16(
    data_ptr: *const u8,
    num_frames: usize,
    src_channels: usize,
    src_fmt: PcmSourceFormat,
    src_rate: u32,
    dst_rate: u32,
    silent: bool,
    out: &mut Vec<i16>,
) {
    if num_frames == 0 {
        return;
    }

    let dst_frames = if src_rate == dst_rate {
        num_frames
    } else {
        ((num_frames as u64 * dst_rate as u64) / src_rate.max(1) as u64).max(1) as usize
    };

    if silent {
        out.resize(dst_frames * 2, 0);
        return;
    }

    // First decode/downmix to stereo f32 at src_rate.
    let mut stereo_f32 = Vec::with_capacity(num_frames * 2);
    for f in 0..num_frames {
        let sample = |ch: usize| -> f32 {
            let idx = f * src_channels + ch;
            match src_fmt {
                PcmSourceFormat::Float32 => unsafe { *(data_ptr as *const f32).add(idx) },
                PcmSourceFormat::Int16 => {
                    let v = unsafe { *(data_ptr as *const i16).add(idx) };
                    (v as f32) / 32768.0
                }
                PcmSourceFormat::Int32 => {
                    let v = unsafe { *(data_ptr as *const i32).add(idx) };
                    (v as f32) / 2_147_483_648.0
                }
            }
        };

        let (l, r) = match src_channels {
            1 => {
                let m = sample(0);
                (m, m)
            }
            2 => (sample(0), sample(1)),
            n if n >= 6 => {
                // Standard 5.1 / 7.1 fold-down (FL, FR, FC, LFE, BL, BR, ...).
                let fl = sample(0);
                let fr = sample(1);
                let fc = sample(2) * 0.707;
                let bl = sample(4) * 0.5;
                let br = sample(5) * 0.5;
                (fl + fc + bl, fr + fc + br)
            }
            _ => (sample(0), sample(1)),
        };
        stereo_f32.push(l);
        stereo_f32.push(r);
    }

    let to_i16 = |v: f32| -> i16 { (v.clamp(-1.0, 1.0) * 32767.0) as i16 };

    out.reserve(dst_frames * 2);
    if src_rate == dst_rate {
        for v in stereo_f32 {
            out.push(to_i16(v));
        }
    } else {
        let ratio = (src_rate as f64) / (dst_rate as f64);
        for df in 0..dst_frames {
            let pos = (df as f64) * ratio;
            let i0 = (pos as usize).min(num_frames - 1);
            let i1 = (i0 + 1).min(num_frames - 1);
            let frac = (pos - i0 as f64) as f32;
            let l = stereo_f32[i0 * 2] * (1.0 - frac) + stereo_f32[i1 * 2] * frac;
            let r = stereo_f32[i0 * 2 + 1] * (1.0 - frac) + stereo_f32[i1 * 2 + 1] * frac;
            out.push(to_i16(l));
            out.push(to_i16(r));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sound_follows_the_output_chosen_during_the_game() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let output = |name: &str| Some(name.to_string());
        let mut watch = OutputWatch::new(output("tv"), start);
        assert!(!watch.has_moved(at(10), || panic!("Windows n’est pas interrogé à chaque tour")));
        assert!(!watch.has_moved(at(1000), || output("tv")));
        assert!(!watch.has_moved(at(2000), || None));
        assert!(watch.has_moved(at(3000), || output("casque")));
    }
}
