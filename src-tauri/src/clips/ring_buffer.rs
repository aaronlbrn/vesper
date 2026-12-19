//! Circular buffer of compressed H.264 video and AAC audio packets.
//!
//! Always begins on a video keyframe (IDR) boundary so any snapshot can be
//! remuxed directly into an MP4 without re-encoding or missing reference frames.

use std::collections::VecDeque;

pub const TICKS_PER_SEC: i64 = 10_000_000;
const MAX_BUFFER_BYTES: usize = 512 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncodedVideoPacket {
    pub pts_100ns: i64,
    pub duration_100ns: i64,
    pub is_keyframe: bool,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncodedAudioPacket {
    pub pts_100ns: i64,
    pub duration_100ns: i64,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VideoCodecConfig {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate: u32,
    /// Annex-B SPS/PPS bytes used to configure the MP4 sink writer.
    pub sequence_header: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AudioCodecConfig {
    pub sample_rate: u32,
    pub channels: u32,
    pub avg_bytes_per_sec: u32,
    /// MF_MT_USER_DATA blob produced by the Media Foundation AAC encoder.
    pub user_data: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct ClipSnapshot {
    pub video_config: VideoCodecConfig,
    pub audio_config: Option<AudioCodecConfig>,
    pub video_packets: Vec<EncodedVideoPacket>,
    pub audio_packets: Vec<EncodedAudioPacket>,
    pub duration_ms: u64,
}

impl ClipSnapshot {
    pub fn estimated_bytes(&self) -> u64 {
        let v: u64 = self.video_packets.iter().map(|p| p.data.len() as u64).sum();
        let a: u64 = self.audio_packets.iter().map(|p| p.data.len() as u64).sum();
        v + a + 256 * 1024
    }
}

pub struct ReplayRingBuffer {
    max_duration_100ns: i64,
    video_config: VideoCodecConfig,
    audio_config: Option<AudioCodecConfig>,
    video: VecDeque<EncodedVideoPacket>,
    audio: VecDeque<EncodedAudioPacket>,
    total_bytes: usize,
}

impl ReplayRingBuffer {
    pub fn new(seconds: u32) -> Self {
        Self {
            max_duration_100ns: (seconds.max(1) as i64) * TICKS_PER_SEC,
            video_config: VideoCodecConfig::default(),
            audio_config: None,
            video: VecDeque::new(),
            audio: VecDeque::new(),
            total_bytes: 0,
        }
    }

    pub fn set_max_seconds(&mut self, seconds: u32) {
        self.max_duration_100ns = (seconds.max(1) as i64) * TICKS_PER_SEC;
        self.trim();
    }

    pub fn set_video_config(&mut self, config: VideoCodecConfig) {
        self.video_config = config;
    }

    pub fn update_sequence_header(&mut self, header: Vec<u8>) {
        if !header.is_empty() {
            self.video_config.sequence_header = header;
        }
    }

    pub fn set_audio_config(&mut self, config: AudioCodecConfig) {
        self.audio_config = Some(config);
    }

    pub fn clear(&mut self) {
        self.video.clear();
        self.audio.clear();
        self.total_bytes = 0;
    }

    pub fn push_video(&mut self, packet: EncodedVideoPacket) {
        // Never start the ring buffer with a non-keyframe packet.
        if self.video.is_empty() && !packet.is_keyframe {
            return;
        }

        // Extract inline SPS/PPS if the codec config does not have it yet.
        if self.video_config.sequence_header.is_empty() {
            if let Some(sps_pps) = extract_h264_sps_pps(&packet.data) {
                self.video_config.sequence_header = sps_pps;
            }
        }

        self.total_bytes += packet.data.len();
        self.video.push_back(packet);
        self.trim();
    }

    pub fn push_audio(&mut self, packet: EncodedAudioPacket) {
        self.total_bytes += packet.data.len();
        self.audio.push_back(packet);
        self.trim_audio();
    }

    pub fn buffered_duration_100ns(&self) -> i64 {
        let (Some(first), Some(last)) = (self.video.front(), self.video.back()) else {
            return 0;
        };
        let span = (last.pts_100ns - first.pts_100ns).max(0);
        span + last.duration_100ns.max(0)
    }

    pub fn buffered_seconds(&self) -> u32 {
        (self.buffered_duration_100ns() / TICKS_PER_SEC).max(0) as u32
    }

    #[cfg(test)]
    pub fn video_len(&self) -> usize {
        self.video.len()
    }

    #[cfg(test)]
    pub fn first_video(&self) -> Option<&EncodedVideoPacket> {
        self.video.front()
    }

    /// Creates a self-contained snapshot starting on a keyframe without modifying the buffer.
    pub fn snapshot(&self) -> Option<ClipSnapshot> {
        let first_kf_idx = self.video.iter().position(|p| p.is_keyframe)?;
        let video_packets: Vec<EncodedVideoPacket> =
            self.video.iter().skip(first_kf_idx).cloned().collect();
        if video_packets.is_empty() {
            return None;
        }

        let start_pts = video_packets[0].pts_100ns;
        let last_video = video_packets.last()?;
        let end_pts = last_video.pts_100ns + last_video.duration_100ns.max(0);
        let duration_100ns = (end_pts - start_pts).max(0);

        let audio_packets: Vec<EncodedAudioPacket> = self
            .audio
            .iter()
            .filter(|a| a.pts_100ns + a.duration_100ns.max(0) > start_pts && a.pts_100ns <= end_pts)
            .cloned()
            .collect();

        let audio_config = if audio_packets.is_empty() {
            None
        } else {
            self.audio_config.clone()
        };

        Some(ClipSnapshot {
            video_config: self.video_config.clone(),
            audio_config,
            video_packets,
            audio_packets,
            duration_ms: (duration_100ns / 10_000) as u64,
        })
    }

    fn trim(&mut self) {
        // Ensure buffer always starts on a keyframe.
        while let Some(front) = self.video.front() {
            if front.is_keyframe {
                break;
            }
            if let Some(dropped) = self.video.pop_front() {
                self.total_bytes = self.total_bytes.saturating_sub(dropped.data.len());
            }
        }

        // Advance to a later keyframe when the buffer exceeds the target window or memory cap.
        if let Some(last) = self.video.back() {
            let newest_pts = last.pts_100ns;
            let cutoff = newest_pts - self.max_duration_100ns;

            // Find the earliest keyframe within the target duration window (or if none after index 0,
            // only drop when memory cap is exceeded).
            let mut drop_until: Option<usize> = None;
            if let Some(first) = self.video.front() {
                if first.pts_100ns < cutoff {
                    for (idx, pkt) in self.video.iter().enumerate().skip(1) {
                        if pkt.is_keyframe {
                            drop_until = Some(idx);
                            if pkt.pts_100ns >= cutoff {
                                break;
                            }
                        }
                    }
                }
            }

            if let Some(count) = drop_until {
                for _ in 0..count {
                    if let Some(dropped) = self.video.pop_front() {
                        self.total_bytes = self.total_bytes.saturating_sub(dropped.data.len());
                    }
                }
            }
        }

        // Hard memory cap guard: advance to the next keyframe if total bytes exceed limit.
        while self.total_bytes > MAX_BUFFER_BYTES {
            let next_kf = self
                .video
                .iter()
                .enumerate()
                .skip(1)
                .find(|(_, p)| p.is_keyframe);
            match next_kf {
                Some((idx, _)) => {
                    for _ in 0..idx {
                        if let Some(dropped) = self.video.pop_front() {
                            self.total_bytes = self.total_bytes.saturating_sub(dropped.data.len());
                        }
                    }
                }
                None => break,
            }
        }

        self.trim_audio();
    }

    fn trim_audio(&mut self) {
        let cutoff = if let Some(first_video) = self.video.front() {
            first_video.pts_100ns
        } else if let Some(last_audio) = self.audio.back() {
            last_audio.pts_100ns - self.max_duration_100ns
        } else {
            return;
        };

        while let Some(front) = self.audio.front() {
            if front.pts_100ns + front.duration_100ns.max(0) <= cutoff {
                if let Some(dropped) = self.audio.pop_front() {
                    self.total_bytes = self.total_bytes.saturating_sub(dropped.data.len());
                }
            } else {
                break;
            }
        }
    }
}

/// Checks whether an Annex-B H.264 access unit contains an IDR slice (NAL type 5).
pub fn h264_contains_idr(annex_b: &[u8]) -> bool {
    let mut found = false;
    for_each_annex_b_nal(annex_b, |nal| {
        if let Some(&first) = nal.first() {
            if (first & 0x1F) == 5 {
                found = true;
            }
        }
    });
    found
}

/// Extracts Annex-B SPS (type 7) and PPS (type 8) NAL units when both are present.
pub fn extract_h264_sps_pps(annex_b: &[u8]) -> Option<Vec<u8>> {
    let mut sps: Option<&[u8]> = None;
    let mut pps: Option<&[u8]> = None;
    for_each_annex_b_nal(annex_b, |nal| {
        if let Some(&first) = nal.first() {
            match first & 0x1F {
                7 if sps.is_none() => sps = Some(nal),
                8 if pps.is_none() => pps = Some(nal),
                _ => {}
            }
        }
    });
    let (sps, pps) = (sps?, pps?);
    let mut out = Vec::with_capacity(4 + sps.len() + 4 + pps.len());
    out.extend_from_slice(&[0, 0, 0, 1]);
    out.extend_from_slice(sps);
    out.extend_from_slice(&[0, 0, 0, 1]);
    out.extend_from_slice(pps);
    Some(out)
}

fn for_each_annex_b_nal<'a>(data: &'a [u8], mut f: impl FnMut(&'a [u8])) {
    let mut i = 0;
    let mut nal_start: Option<usize> = None;

    while i + 2 < data.len() {
        let sc_len = if i + 3 < data.len()
            && data[i] == 0
            && data[i + 1] == 0
            && data[i + 2] == 0
            && data[i + 3] == 1
        {
            4
        } else if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            3
        } else {
            0
        };

        if sc_len > 0 {
            if let Some(start) = nal_start {
                if start < i {
                    f(&data[start..i]);
                }
            }
            i += sc_len;
            nal_start = Some(i);
        } else {
            i += 1;
        }
    }

    if let Some(start) = nal_start {
        if start < data.len() {
            f(&data[start..]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vpkt(sec: f64, is_keyframe: bool, payload_len: usize) -> EncodedVideoPacket {
        EncodedVideoPacket {
            pts_100ns: (sec * TICKS_PER_SEC as f64) as i64,
            duration_100ns: TICKS_PER_SEC / 60,
            is_keyframe,
            data: vec![if is_keyframe { 0x65 } else { 0x41 }; payload_len],
        }
    }

    fn apkt(sec: f64) -> EncodedAudioPacket {
        EncodedAudioPacket {
            pts_100ns: (sec * TICKS_PER_SEC as f64) as i64,
            duration_100ns: 213_333, // ~21.3ms (1024 samples @ 48kHz)
            data: vec![0xAA; 128],
        }
    }

    #[test]
    fn discards_leading_non_keyframes_until_first_idr() {
        let mut rb = ReplayRingBuffer::new(30);
        rb.push_video(vpkt(0.0, false, 100));
        rb.push_video(vpkt(0.5, false, 100));
        assert_eq!(rb.video_len(), 0);
        assert!(rb.snapshot().is_none());

        rb.push_video(vpkt(1.0, true, 500));
        rb.push_video(vpkt(1.5, false, 100));
        assert_eq!(rb.video_len(), 2);
        assert!(rb.first_video().unwrap().is_keyframe);
        assert_eq!(rb.first_video().unwrap().pts_100ns, TICKS_PER_SEC);
    }

    #[test]
    fn trims_on_keyframe_boundaries_and_keeps_audio_aligned() {
        let mut rb = ReplayRingBuffer::new(3);
        rb.set_audio_config(AudioCodecConfig {
            sample_rate: 48_000,
            channels: 2,
            avg_bytes_per_sec: 24_000,
            user_data: vec![1, 2],
        });

        // Push 6 seconds with a keyframe every 1.0s and audio every 0.5s.
        for i in 0..=60 {
            let t = i as f64 * 0.1;
            let is_kf = i % 10 == 0;
            rb.push_video(vpkt(t, is_kf, 100));
            if i % 5 == 0 {
                rb.push_audio(apkt(t));
            }
        }

        // At t = 6.0s with 3s window, buffer should start on keyframe at 3.0s.
        let first = rb.first_video().expect("must have packets");
        assert!(first.is_keyframe, "ring buffer must start on a keyframe");
        assert_eq!(first.pts_100ns, 3 * TICKS_PER_SEC);
        assert_eq!(rb.buffered_seconds(), 3);

        let snap = rb.snapshot().expect("snapshot available");
        assert!(snap.video_packets[0].is_keyframe);
        assert_eq!(snap.video_packets[0].pts_100ns, 3 * TICKS_PER_SEC);
        assert!(
            snap.audio_packets
                .iter()
                .all(|a| a.pts_100ns + a.duration_100ns > 3 * TICKS_PER_SEC),
            "audio before first video keyframe must be trimmed"
        );
        assert!(!snap.audio_packets.is_empty());
        assert!(snap.duration_ms >= 3000 && snap.duration_ms <= 3100);
    }

    #[test]
    fn snapshot_does_not_interrupt_or_clear_ring_buffer() {
        let mut rb = ReplayRingBuffer::new(10);
        rb.push_video(vpkt(0.0, true, 100));
        rb.push_video(vpkt(1.0, false, 100));
        let snap1 = rb.snapshot().unwrap();
        rb.push_video(vpkt(2.0, true, 100));
        let snap2 = rb.snapshot().unwrap();
        assert_eq!(snap1.video_packets.len(), 2);
        assert_eq!(snap2.video_packets.len(), 3);
    }

    #[test]
    fn shrinking_window_re_trims_on_keyframe() {
        let mut rb = ReplayRingBuffer::new(10);
        for sec in 0..=10 {
            rb.push_video(vpkt(sec as f64, sec % 2 == 0, 100));
        }
        assert_eq!(rb.first_video().unwrap().pts_100ns, 0);

        rb.set_max_seconds(4);
        let first = rb.first_video().unwrap();
        assert!(first.is_keyframe);
        assert_eq!(first.pts_100ns, 6 * TICKS_PER_SEC);
    }

    #[test]
    fn detects_h264_idr_and_extracts_sps_pps() {
        let stream = [
            0, 0, 0, 1, 0x67, 0x64, 0x00, 0x2A, // SPS (type 7)
            0, 0, 1, 0x68, 0xEE, 0x3C, // PPS (type 8)
            0, 0, 0, 1, 0x65, 0x88, 0x84, // IDR (type 5)
        ];
        assert!(h264_contains_idr(&stream));
        let header = extract_h264_sps_pps(&stream).expect("sps+pps");
        assert_eq!(
            header,
            vec![0, 0, 0, 1, 0x67, 0x64, 0x00, 0x2A, 0, 0, 0, 1, 0x68, 0xEE, 0x3C]
        );

        let non_idr = [0, 0, 0, 1, 0x41, 0x9A, 0x22];
        assert!(!h264_contains_idr(&non_idr));
        assert!(extract_h264_sps_pps(&non_idr).is_none());
    }
}
