//! Zero-reencode MP4 muxing via `IMFSinkWriter`, plus `IMFSourceReader` helpers
//! for JPEG thumbnail extraction and automated MP4 verification.

use crate::clips::capture::{write_bgra_image_wic, ImageFormat};
use crate::clips::encoder::{copy_sample_bytes, pack_u64, unpack_u64, ComGuard, MfGuard};
use crate::clips::ring_buffer::ClipSnapshot;
use crate::clips::storage::strip_verbatim_prefix;
use std::path::Path;
use windows::core::HSTRING;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;

/// Nothing is encoded again, and no track waits for the other one: with a few seconds of picture or sound missing,
/// the writer would hold back the track that is ahead for ever, and the clip would never end.
fn passthrough_attributes() -> windows::core::Result<IMFAttributes> {
    let mut attrs: Option<IMFAttributes> = None;
    unsafe {
        MFCreateAttributes(&mut attrs, 3)?;
        let attrs = attrs.ok_or_else(windows::core::Error::empty)?;
        attrs.SetUINT32(&MF_READWRITE_DISABLE_CONVERTERS, 1)?;
        attrs.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
        attrs.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
        Ok(attrs)
    }
}

/// Writes an MP4 file directly from compressed H.264 and AAC packets using `IMFSinkWriter`
/// without any re-encoding (`MF_READWRITE_DISABLE_CONVERTERS = 1`).
pub fn write_mp4_passthrough(snapshot: &ClipSnapshot, temp_mp4_path: &Path) -> Result<(), String> {
    if snapshot.video_packets.is_empty() {
        return Err("Aucune image vidéo en mémoire tampon.".to_string());
    }

    let _com = ComGuard::init();
    let _mf = MfGuard::startup()?;

    let attrs = passthrough_attributes().map_err(|e| format!("Création attributs SinkWriter échouée : {e}"))?;

    let clean_path = strip_verbatim_prefix(temp_mp4_path);
    let url = HSTRING::from(clean_path.as_os_str());
    let writer = unsafe { MFCreateSinkWriterFromURL(&url, None, Some(&attrs)) }
        .map_err(|e| format!("Impossible d’ouvrir le fichier MP4 en écriture : {e}"))?;

    // Configure H.264 video stream (identical input & output media types -> no re-encoding).
    let video_type = build_h264_media_type(snapshot)?;
    let video_stream = unsafe { writer.AddStream(&video_type) }
        .map_err(|e| format!("Ajout piste vidéo H.264 au MP4 échoué : {e}"))?;
    unsafe { writer.SetInputMediaType(video_stream, &video_type, None) }
        .map_err(|e| format!("Configuration piste vidéo sans réencodage échouée : {e}"))?;

    // Configure AAC audio stream when available (identical input & output types -> no re-encoding).
    let audio_stream =
        if let (Some(acfg), false) = (&snapshot.audio_config, snapshot.audio_packets.is_empty()) {
            let audio_type = build_aac_media_type(acfg)?;
            let idx = unsafe { writer.AddStream(&audio_type) }
                .map_err(|e| format!("Ajout piste audio AAC au MP4 échoué : {e}"))?;
            unsafe { writer.SetInputMediaType(idx, &audio_type, None) }
                .map_err(|e| format!("Configuration piste audio sans réencodage échouée : {e}"))?;
            Some(idx)
        } else {
            None
        };

    unsafe { writer.BeginWriting() }
        .map_err(|e| format!("Démarrage de l’écriture MP4 échoué : {e}"))?;

    let base_pts = snapshot.video_packets[0].pts_100ns;
    let mut vi = 0usize;
    let mut ai = 0usize;
    let mut last_video_pts = -1i64;
    let mut last_audio_pts = -1i64;

    // Interleave video and audio samples in ascending presentation timestamp order.
    while vi < snapshot.video_packets.len()
        || (audio_stream.is_some() && ai < snapshot.audio_packets.len())
    {
        let take_video = match (
            snapshot.video_packets.get(vi),
            audio_stream.and_then(|_| snapshot.audio_packets.get(ai)),
        ) {
            (Some(v), Some(a)) => v.pts_100ns <= a.pts_100ns,
            (Some(_), None) => true,
            (None, Some(_)) => false,
            (None, None) => break,
        };

        if take_video {
            let pkt = &snapshot.video_packets[vi];
            vi += 1;
            let mut rel_pts = (pkt.pts_100ns - base_pts).max(0);
            if rel_pts <= last_video_pts {
                rel_pts = last_video_pts + 1;
            }
            last_video_pts = rel_pts;
            write_raw_sample(
                &writer,
                video_stream,
                &pkt.data,
                rel_pts,
                pkt.duration_100ns.max(1),
                pkt.is_keyframe,
            )?;
        } else if let Some(a_stream) = audio_stream {
            let pkt = &snapshot.audio_packets[ai];
            ai += 1;
            let mut rel_pts = (pkt.pts_100ns - base_pts).max(0);
            if rel_pts <= last_audio_pts {
                rel_pts = last_audio_pts + 1;
            }
            last_audio_pts = rel_pts;
            write_raw_sample(
                &writer,
                a_stream,
                &pkt.data,
                rel_pts,
                pkt.duration_100ns.max(1),
                false,
            )?;
        }
    }

    unsafe { writer.Finalize() }
        .map_err(|e| format!("Finalisation du fichier MP4 échouée : {e}"))?;
    Ok(())
}

fn build_h264_media_type(snapshot: &ClipSnapshot) -> Result<IMFMediaType, String> {
    let cfg = &snapshot.video_config;
    let mt = unsafe { MFCreateMediaType() }
        .map_err(|e| format!("Création type vidéo MP4 échouée : {e}"))?;
    unsafe {
        mt.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
            .map_err(|e| e.to_string())?;
        mt.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)
            .map_err(|e| e.to_string())?;
        mt.SetUINT32(&MF_MT_AVG_BITRATE, cfg.bitrate.max(1_000_000))
            .map_err(|e| e.to_string())?;
        mt.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
            .map_err(|e| e.to_string())?;
        mt.SetUINT64(
            &MF_MT_FRAME_SIZE,
            pack_u64(cfg.width.max(2), cfg.height.max(2)),
        )
        .map_err(|e| e.to_string())?;
        mt.SetUINT64(&MF_MT_FRAME_RATE, pack_u64(cfg.fps.max(1), 1))
            .map_err(|e| e.to_string())?;
        mt.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u64(1, 1))
            .map_err(|e| e.to_string())?;
        let _ = mt.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32);
        let _ = mt.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32);
        let _ = mt.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32);
        let _ = mt.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32);
        if !cfg.sequence_header.is_empty() {
            let _ = mt.SetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &cfg.sequence_header);
        }
    }
    Ok(mt)
}

fn build_aac_media_type(
    cfg: &crate::clips::ring_buffer::AudioCodecConfig,
) -> Result<IMFMediaType, String> {
    let mt = unsafe { MFCreateMediaType() }
        .map_err(|e| format!("Création type audio MP4 échouée : {e}"))?;
    unsafe {
        mt.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)
            .map_err(|e| e.to_string())?;
        mt.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC)
            .map_err(|e| e.to_string())?;
        mt.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)
            .map_err(|e| e.to_string())?;
        mt.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, cfg.sample_rate)
            .map_err(|e| e.to_string())?;
        mt.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, cfg.channels)
            .map_err(|e| e.to_string())?;
        mt.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, cfg.avg_bytes_per_sec)
            .map_err(|e| e.to_string())?;
        mt.SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, 0)
            .map_err(|e| e.to_string())?;
        mt.SetUINT32(&MF_MT_AAC_AUDIO_PROFILE_LEVEL_INDICATION, 0x29)
            .map_err(|e| e.to_string())?;
        if !cfg.user_data.is_empty() {
            let _ = mt.SetBlob(&MF_MT_USER_DATA, &cfg.user_data);
        }
    }
    Ok(mt)
}

fn write_raw_sample(
    writer: &IMFSinkWriter,
    stream_index: u32,
    data: &[u8],
    pts_100ns: i64,
    duration_100ns: i64,
    is_keyframe: bool,
) -> Result<(), String> {
    let len = data.len() as u32;
    let buffer = unsafe { MFCreateMemoryBuffer(len) }
        .map_err(|e| format!("Allocation tampon MP4 échouée : {e}"))?;
    let mut ptr: *mut u8 = std::ptr::null_mut();
    unsafe { buffer.Lock(&mut ptr, None, None) }
        .map_err(|e| format!("Verrouillage tampon MP4 échoué : {e}"))?;
    unsafe {
        std::ptr::copy_nonoverlapping(data.as_ptr(), ptr, data.len());
        let _ = buffer.Unlock();
        buffer.SetCurrentLength(len).map_err(|e| e.to_string())?;
    }

    let sample = unsafe { MFCreateSample() }
        .map_err(|e| format!("Création échantillon MP4 échouée : {e}"))?;
    unsafe {
        sample.AddBuffer(&buffer).map_err(|e| e.to_string())?;
        sample.SetSampleTime(pts_100ns).map_err(|e| e.to_string())?;
        sample
            .SetSampleDuration(duration_100ns)
            .map_err(|e| e.to_string())?;
        if is_keyframe {
            let _ = sample.SetUINT32(&MFSampleExtension_CleanPoint, 1);
        }
        writer
            .WriteSample(stream_index, &sample)
            .map_err(|e| format!("Écriture échantillon MP4 échouée : {e}"))?;
    }
    Ok(())
}

/// Copies the pictures and the sound of `source` between two moments, as they are, starting on the full picture just before.
pub fn copy_part(source: &Path, temp_mp4_path: &Path, start_ms: u64, end_ms: u64) -> Result<(), String> {
    const TICKS_PER_MS: i64 = 10_000;
    let ticks = |ms: u64| i64::try_from(ms).unwrap_or(i64::MAX / TICKS_PER_MS).saturating_mul(TICKS_PER_MS);
    let (start, end) = (ticks(start_ms), ticks(end_ms));
    let failed = |e: windows::core::Error| e.to_string();
    let _com = ComGuard::init();
    let _mf = MfGuard::startup()?;

    let reader_url = HSTRING::from(strip_verbatim_prefix(source).as_os_str());
    let attrs = passthrough_attributes().map_err(failed)?;
    let reader = unsafe { MFCreateSourceReaderFromURL(&reader_url, Some(&attrs)) }.map_err(failed)?;
    let writer_url = HSTRING::from(strip_verbatim_prefix(temp_mp4_path).as_os_str());
    let writer = unsafe { MFCreateSinkWriterFromURL(&writer_url, None, Some(&attrs)) }.map_err(failed)?;

    // Each track keeps its own format: nothing is decoded
    let mut tracks: Vec<(u32, u32)> = Vec::new();
    for from in [MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32] {
        let format = match unsafe { reader.GetNativeMediaType(from, 0) } {
            Ok(format) => format,
            Err(e) if tracks.is_empty() => return Err(e.to_string()),
            Err(_) => continue, // No sound
        };
        unsafe {
            reader.SetStreamSelection(from, true).map_err(failed)?;
            reader.SetCurrentMediaType(from, None, &format).map_err(failed)?;
            let to = writer.AddStream(&format).map_err(failed)?;
            writer.SetInputMediaType(to, &format, None).map_err(failed)?;
            tracks.push((from, to));
        }
    }
    unsafe { writer.BeginWriting() }.map_err(failed)?;

    // Goes to the full picture just before the moment asked for
    unsafe { reader.SetCurrentPosition(&windows::core::GUID::zeroed(), &PROPVARIANT::from(start)) }.map_err(failed)?;
    let read = |stream: u32| -> Result<Option<(IMFSample, i64)>, String> {
        loop {
            let (mut flags, mut at, mut sample) = (0u32, 0i64, None);
            unsafe { reader.ReadSample(stream, 0, None, Some(&mut flags), Some(&mut at), Some(&mut sample)) }.map_err(failed)?;
            if let Some(sample) = sample {
                return Ok((at < end).then_some((sample, at)));
            }
            if flags & (MF_SOURCE_READERF_ENDOFSTREAM.0 | MF_SOURCE_READERF_ERROR.0) as u32 != 0 {
                return Ok(None);
            }
        }
    };
    let mut next = Vec::new();
    for (from, _) in &tracks {
        next.push(read(*from)?);
    }
    let Some(origin) = next[0].as_ref().map(|(_, at)| *at) else {
        return Err("Aucune image dans cette partie".to_string());
    };
    // In the order of time, as a player reads them
    while let Some(track) = (0..next.len()).filter(|i| next[*i].is_some()).min_by_key(|i| next[*i].as_ref().map(|(_, at)| *at)) {
        let (from, to) = tracks[track];
        let following = read(from)?;
        if let Some((sample, at)) = std::mem::replace(&mut next[track], following) {
            // The sound may start a little before the picture
            if at >= origin {
                unsafe {
                    sample.SetSampleTime(at - origin).map_err(failed)?;
                    // The file is written by this other time when a picture carries one
                    if let Ok(decoded) = sample.GetUINT64(&MFSampleExtension_DecodeTimestamp) {
                        let moved = (decoded as i64).saturating_sub(origin).max(0);
                        sample.SetUINT64(&MFSampleExtension_DecodeTimestamp, moved as u64).map_err(failed)?;
                    }
                    writer.WriteSample(to, &sample).map_err(failed)?;
                }
            }
        }
    }
    unsafe { writer.Finalize() }.map_err(failed)
}

/// Decodes the first video frame of `mp4_path` with `IMFSourceReader` and saves a JPEG thumbnail.
pub fn generate_jpeg_thumbnail(
    mp4_path: &Path,
    thumb_temp_path: &Path,
    max_width: u32,
) -> Result<(), String> {
    let _com = ComGuard::init();
    let _mf = MfGuard::startup()?;

    let mut attrs: Option<IMFAttributes> = None;
    unsafe { MFCreateAttributes(&mut attrs, 1) }
        .map_err(|e| format!("Attributs SourceReader miniature échoués : {e}"))?;
    let attrs = attrs.ok_or_else(|| "Attributs SourceReader absents.".to_string())?;
    unsafe {
        let _ = attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1);
    }

    let clean_path = strip_verbatim_prefix(mp4_path);
    let url = HSTRING::from(clean_path.as_os_str());
    let reader = unsafe { MFCreateSourceReaderFromURL(&url, Some(&attrs)) }
        .map_err(|e| format!("Impossible d’ouvrir le MP4 pour créer la miniature : {e}"))?;

    let rgb_type =
        unsafe { MFCreateMediaType() }.map_err(|e| format!("Création type RGB32 échouée : {e}"))?;
    unsafe {
        rgb_type
            .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
            .map_err(|e| e.to_string())?;
        rgb_type
            .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
            .map_err(|e| e.to_string())?;
        reader
            .SetCurrentMediaType(
                MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                None,
                &rgb_type,
            )
            .map_err(|e| format!("Décodage RGB32 miniature échoué : {e}"))?;
    }

    let actual_type =
        unsafe { reader.GetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32) }
            .map_err(|e| format!("Lecture dimensions miniature échouée : {e}"))?;
    let frame_size = unsafe { actual_type.GetUINT64(&MF_MT_FRAME_SIZE) }
        .map_err(|e| format!("Dimensions vidéo absentes : {e}"))?;
    let (width, height) = unpack_u64(frame_size);

    for _ in 0..30 {
        let mut flags = 0u32;
        let mut sample: Option<IMFSample> = None;
        unsafe {
            reader.ReadSample(
                MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                0,
                None,
                Some(&mut flags),
                None,
                Some(&mut sample),
            )
        }
        .map_err(|e| format!("Lecture image miniature échouée : {e}"))?;

        if (flags & (MF_SOURCE_READERF_ENDOFSTREAM.0 as u32)) != 0 {
            break;
        }
        if let Some(s) = sample {
            let mut pixels = copy_sample_bytes(&s)?;
            let expected = (width as usize) * (height as usize) * 4;
            if pixels.len() >= expected {
                pixels.truncate(expected);
                for px in pixels.as_chunks_mut::<4>().0 {
                    px[3] = 255;
                }
                return write_bgra_image_wic(
                    &pixels,
                    width,
                    height,
                    Some(max_width),
                    ImageFormat::Jpeg,
                    thumb_temp_path,
                );
            }
        }
    }

    Err("Impossible d’extraire une image pour la miniature.".to_string())
}

/// Metadata returned by `IMFSourceReader` verification (used in end-to-end tests).
#[cfg(test)]
#[derive(Debug)]
pub struct Mp4Verification {
    pub duration_ms: u64,
    pub width: u32,
    pub height: u32,
    pub decoded_video_frames: usize,
    pub has_audio: bool,
    pub decoded_audio_samples: usize,
}

#[cfg(test)]
pub fn verify_mp4_with_source_reader(mp4_path: &Path) -> Result<Mp4Verification, String> {
    let _com = ComGuard::init();
    let _mf = MfGuard::startup()?;

    let mut attrs: Option<IMFAttributes> = None;
    unsafe { MFCreateAttributes(&mut attrs, 1) }.map_err(|e| e.to_string())?;
    let attrs = attrs.ok_or_else(|| "Attributs absents".to_string())?;
    unsafe {
        let _ = attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1);
    }

    let clean_path = strip_verbatim_prefix(mp4_path);
    let url = HSTRING::from(clean_path.as_os_str());
    let reader = unsafe { MFCreateSourceReaderFromURL(&url, Some(&attrs)) }
        .map_err(|e| format!("MFCreateSourceReaderFromURL échoué : {e}"))?;

    // Read container duration via MF_PD_DURATION (100ns units).
    let dur_var = unsafe {
        reader.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)
    }
    .map_err(|e| format!("Lecture MF_PD_DURATION échouée : {e}"))?;
    let duration_100ns = i64::try_from(&dur_var)
        .or_else(|_| u64::try_from(&dur_var).map(|v| v as i64))
        .unwrap_or(0);
    let duration_ms = (duration_100ns.max(0) / 10_000) as u64;

    // Configure video stream to decode to RGB32 so we prove frames are truly decodable.
    let rgb_type = unsafe { MFCreateMediaType() }.map_err(|e| e.to_string())?;
    unsafe {
        rgb_type
            .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
            .map_err(|e| e.to_string())?;
        rgb_type
            .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
            .map_err(|e| e.to_string())?;
        reader
            .SetCurrentMediaType(
                MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                None,
                &rgb_type,
            )
            .map_err(|e| format!("Configuration décodage vidéo échouée : {e}"))?;
    }
    let cur_video =
        unsafe { reader.GetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32) }
            .map_err(|e| e.to_string())?;
    let (width, height) =
        unpack_u64(unsafe { cur_video.GetUINT64(&MF_MT_FRAME_SIZE) }.map_err(|e| e.to_string())?);

    // Check audio stream presence and configure PCM decoding.
    let has_audio = unsafe {
        reader
            .GetNativeMediaType(MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32, 0)
            .is_ok()
    };
    if has_audio {
        let pcm_type = unsafe { MFCreateMediaType() }.map_err(|e| e.to_string())?;
        unsafe {
            pcm_type
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)
                .map_err(|e| e.to_string())?;
            pcm_type
                .SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)
                .map_err(|e| e.to_string())?;
            let _ = reader.SetCurrentMediaType(
                MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32,
                None,
                &pcm_type,
            );
        }
    }

    let mut decoded_video_frames = 0usize;
    let mut decoded_audio_samples = 0usize;

    loop {
        let mut flags = 0u32;
        let mut sample: Option<IMFSample> = None;
        unsafe {
            reader.ReadSample(
                MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                0,
                None,
                Some(&mut flags),
                None,
                Some(&mut sample),
            )
        }
        .map_err(|e| format!("Décodage vidéo ReadSample échoué : {e}"))?;
        if (flags & (MF_SOURCE_READERF_ENDOFSTREAM.0 as u32)) != 0 {
            break;
        }
        if let Some(s) = sample {
            let bytes = copy_sample_bytes(&s)?;
            if bytes.len() >= (width as usize) * (height as usize) * 4 {
                decoded_video_frames += 1;
            }
        }
    }

    if has_audio {
        loop {
            let mut flags = 0u32;
            let mut sample: Option<IMFSample> = None;
            unsafe {
                reader.ReadSample(
                    MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32,
                    0,
                    None,
                    Some(&mut flags),
                    None,
                    Some(&mut sample),
                )
            }
            .map_err(|e| format!("Décodage audio ReadSample échoué : {e}"))?;
            if (flags & (MF_SOURCE_READERF_ENDOFSTREAM.0 as u32)) != 0 {
                break;
            }
            if let Some(s) = sample {
                let bytes = copy_sample_bytes(&s)?;
                if !bytes.is_empty() {
                    decoded_audio_samples += 1;
                }
            }
        }
    }

    Ok(Mp4Verification {
        duration_ms,
        width,
        height,
        decoded_video_frames,
        has_audio,
        decoded_audio_samples,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clips::ring_buffer::{AudioCodecConfig, EncodedAudioPacket, EncodedVideoPacket, VideoCodecConfig, TICKS_PER_SEC};
    use std::ops::Range;
    use std::sync::mpsc;
    use std::time::Duration;

    /// SPS and PPS of a 1920×1080 video.
    const HEADER: &[u8] = &[0x00, 0x00, 0x00, 0x01, 0x67, 0x64, 0x00, 0x2a, 0xac, 0xb2, 0x00, 0xf0, 0x04, 0x4f, 0xcb, 0x80, 0x88, 0x00, 0x00, 0x03, 0x00, 0x08, 0x00, 0x00, 0x03, 0x03, 0xc0, 0x78, 0xc1, 0x92, 0x40, 0x00, 0x00, 0x00, 0x01, 0x68, 0xeb, 0xc3, 0xcb, 0x22, 0xc0];

    /// A clip of `seconds`, without picture or without sound during these seconds. The pictures are not real: nothing reads them.
    fn clip(seconds: i64, no_picture: Range<i64>, no_sound: Range<i64>) -> ClipSnapshot {
        let picture = |i: i64| {
            let is_keyframe = i % 60 == 0;
            let mut data = vec![0, 0, 0, 1, if is_keyframe { 0x65 } else { 0x41 }];
            data.resize(25_000, 0xAB);
            EncodedVideoPacket { pts_100ns: i * TICKS_PER_SEC / 60, duration_100ns: TICKS_PER_SEC / 60, is_keyframe, data }
        };
        let sound = |i: i64| EncodedAudioPacket {
            pts_100ns: i * 1024 * TICKS_PER_SEC / 48_000,
            duration_100ns: 1024 * TICKS_PER_SEC / 48_000,
            data: vec![0x21; 512],
        };
        let kept = |gap: &Range<i64>, at: i64| !gap.contains(&(at / TICKS_PER_SEC));
        ClipSnapshot {
            video_config: VideoCodecConfig { width: 1920, height: 1080, fps: 60, bitrate: 14_000_000, sequence_header: HEADER.to_vec() },
            audio_config: Some(AudioCodecConfig {
                sample_rate: 48_000,
                channels: 2,
                avg_bytes_per_sec: 24_000,
                user_data: vec![0, 0, 0x29, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x11, 0x90],
            }),
            video_packets: (0..seconds * 60).map(picture).filter(|p| kept(&no_picture, p.pts_100ns)).collect(),
            audio_packets: (0..seconds * 48_000 / 1024).map(sound).filter(|p| kept(&no_sound, p.pts_100ns)).collect(),
            duration_ms: seconds as u64 * 1000,
        }
    }

    /// What `work` gives, or `None` when it never ends. It takes a second here, but the machines of GitHub can be very slow.
    fn in_time<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || tx.send(work()));
        rx.recv_timeout(Duration::from_secs(60)).ok()
    }

    /// Writes this clip, then its part from the 5th to the 18th second. Length of both.
    fn written_then_cut(name: &str, snapshot: ClipSnapshot) -> [Option<Result<u64, String>>; 2] {
        let dir = std::env::temp_dir().join(format!("vesper-mux-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (whole, part) = (dir.join("clip.mp4"), dir.join("part.mp4"));
        let length = |path: &Path| crate::clips::storage::read_mp4_duration_ms(path).unwrap_or(0);
        let to = whole.clone();
        let first = in_time(move || write_mp4_passthrough(&snapshot, &to)).map(|r| r.map(|()| length(&whole)));
        let to = part.clone();
        let second = in_time(move || copy_part(&whole, &to, 5000, 18_000)).map(|r| r.map(|()| length(&part)));
        let _ = std::fs::remove_dir_all(&dir);
        [first, second]
    }

    /// Longest time without a new picture, and when the next one comes, in seconds.
    fn longest_hole(path: &Path) -> (i64, i64) {
        const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        let _com = ComGuard::init();
        let _mf = MfGuard::startup().unwrap();
        let reader = unsafe { MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), None) }.unwrap();
        let (mut last, mut longest) = (0, (0, 0));
        loop {
            let (mut flags, mut at, mut sample) = (0, 0, None);
            unsafe { reader.ReadSample(VIDEO, 0, None, Some(&mut flags), Some(&mut at), Some(&mut sample)) }.unwrap();
            if sample.is_none() {
                return longest;
            }
            longest = longest.max(((at - last) / TICKS_PER_SEC, at / TICKS_PER_SEC));
            last = at;
        }
    }

    /// The sound went on during the hole: a picture that came back too soon would be ahead of it.
    #[test]
    fn the_picture_comes_back_at_its_own_time() {
        let path = std::env::temp_dir().join(format!("vesper-hole-{}.mp4", std::process::id()));
        let (snapshot, to) = (clip(20, 8..14, 0..0), path.clone());
        let written = in_time(move || write_mp4_passthrough(&snapshot, &to));
        let hole = written.map(|r| r.map(|()| longest_hole(&path)));
        let _ = std::fs::remove_file(&path);
        assert_eq!(hole, Some(Ok((6, 14))));
    }

    /// The capture starts again when the game changes its screen: the picture, or the sound, is missing meanwhile.
    #[test]
    fn a_clip_with_a_hole_is_written_and_cut_like_any_other() {
        let clips = [
            ("whole", 0..0, 0..0),
            ("no-picture", 8..14, 0..0),
            ("no-sound", 0..0, 8..14),
            ("sound-ends-early", 0..0, 8..20),
        ];
        let runs = clips.map(|(name, picture, sound)| {
            (name, std::thread::spawn(move || written_then_cut(name, clip(20, picture, sound))))
        });
        for (name, run) in runs {
            let lengths = run.join().unwrap();
            for (length, wanted) in lengths.into_iter().zip([20_000u64, 13_000]) {
                let length = length.unwrap_or_else(|| panic!("{name} : l’écriture ne finit jamais")).unwrap();
                assert!(length.abs_diff(wanted) < 200, "{name} : {length} ms au lieu de {wanted}");
            }
        }
    }
}
