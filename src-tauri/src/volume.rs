//! Master volume and mute control for the default audio output endpoint.

use serde::Serialize;
use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct VolumeState {
    pub percent: u32,
    pub muted: bool,
}

struct Com(bool);

impl Com {
    /// Initializes COM on the current thread; reuses an existing STA apartment if already set.
    fn init() -> Result<Self, String> {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr.is_ok() {
            Ok(Self(true))
        } else if hr == RPC_E_CHANGED_MODE {
            Ok(Self(false))
        } else {
            Err("Initialisation du service audio Windows impossible".to_string())
        }
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

/// Runs `f` on the default render endpoint while releasing COM objects before `CoUninitialize`.
fn with_endpoint<T>(
    f: impl FnOnce(&IAudioEndpointVolume) -> Result<T, String>,
) -> Result<T, String> {
    let _com = Com::init()?;
    let enumerator: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
            .map_err(|_| "Service audio Windows inaccessible".to_string())?;
    let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }
        .map_err(|_| "Aucune sortie audio par défaut disponible".to_string())?;
    let endpoint: IAudioEndpointVolume = unsafe { device.Activate(CLSCTX_ALL, None) }
        .map_err(|_| "Contrôle du volume Windows indisponible".to_string())?;
    f(&endpoint)
}

fn read_state(endpoint: &IAudioEndpointVolume) -> Result<VolumeState, String> {
    let scalar = unsafe { endpoint.GetMasterVolumeLevelScalar() }
        .map_err(|_| "Impossible de lire le volume Windows".to_string())?;
    let muted = unsafe { endpoint.GetMute() }
        .map_err(|_| "Impossible de lire l’état muet Windows".to_string())?
        .as_bool();
    Ok(VolumeState {
        percent: scalar_to_percent(scalar),
        muted,
    })
}

fn scalar_to_percent(scalar: f32) -> u32 {
    if !scalar.is_finite() {
        return 0;
    }
    (scalar.clamp(0.0, 1.0) * 100.0).round() as u32
}

fn percent_to_scalar(percent: u32) -> f32 {
    percent.min(100) as f32 / 100.0
}

/// Applies a percentage delta clamped to `0..=100`; raising the volume clears mute.
fn apply_delta(current: &VolumeState, delta: i32) -> VolumeState {
    let base = current.percent.min(100) as i64;
    let percent = (base + i64::from(delta)).clamp(0, 100) as u32;
    let muted = if delta > 0 { false } else { current.muted };
    VolumeState { percent, muted }
}

pub fn current() -> Result<VolumeState, String> {
    with_endpoint(read_state)
}

/// Adjusts the default output volume by `delta` percentage points, clamped to `0..=100`.
/// Increasing volume unmutes the output.
pub fn change(delta: i32) -> Result<VolumeState, String> {
    with_endpoint(|endpoint| {
        let state = read_state(endpoint)?;
        let target = apply_delta(&state, delta);
        if target.percent != state.percent {
            unsafe {
                endpoint.SetMasterVolumeLevelScalar(
                    percent_to_scalar(target.percent),
                    std::ptr::null(),
                )
            }
            .map_err(|_| "Impossible de modifier le volume Windows".to_string())?;
        }
        if target.muted != state.muted {
            unsafe { endpoint.SetMute(target.muted, std::ptr::null()) }
                .map_err(|_| "Impossible de modifier l’état muet Windows".to_string())?;
        }
        read_state(endpoint)
    })
}

pub fn toggle_mute() -> Result<VolumeState, String> {
    with_endpoint(|endpoint| {
        let state = read_state(endpoint)?;
        unsafe { endpoint.SetMute(!state.muted, std::ptr::null()) }
            .map_err(|_| "Impossible de modifier l’état muet Windows".to_string())?;
        read_state(endpoint)
    })
}

/// Windows sound of a thing done, or refused. Played without waiting for its end.
pub fn notify(done: bool) {
    #[cfg(windows)]
    unsafe {
        use windows::core::w;
        use windows::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC};
        let sound = if done { w!("SystemAsterisk") } else { w!("SystemHand") };
        let _ = PlaySoundW(sound, None, SND_ALIAS | SND_ASYNC);
    }
    #[cfg(not(windows))]
    let _ = done;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_between_scalar_and_percent() {
        assert_eq!(scalar_to_percent(0.0), 0);
        assert_eq!(scalar_to_percent(0.5), 50);
        assert_eq!(scalar_to_percent(0.504), 50);
        assert_eq!(scalar_to_percent(0.506), 51);
        assert_eq!(scalar_to_percent(1.0), 100);
        assert_eq!(scalar_to_percent(-0.2), 0);
        assert_eq!(scalar_to_percent(1.5), 100);
        assert_eq!(scalar_to_percent(f32::NAN), 0);
        assert_eq!(scalar_to_percent(f32::INFINITY), 0);

        assert_eq!(percent_to_scalar(0), 0.0);
        assert_eq!(percent_to_scalar(50), 0.5);
        assert_eq!(percent_to_scalar(100), 1.0);
        assert_eq!(percent_to_scalar(150), 1.0);
    }

    #[test]
    fn delta_clamps_to_bounds_and_unmutes_when_raising() {
        let mid = VolumeState {
            percent: 40,
            muted: false,
        };
        assert_eq!(
            apply_delta(&mid, 5),
            VolumeState {
                percent: 45,
                muted: false
            }
        );
        assert_eq!(
            apply_delta(&mid, -5),
            VolumeState {
                percent: 35,
                muted: false
            }
        );
        assert_eq!(
            apply_delta(&mid, 100),
            VolumeState {
                percent: 100,
                muted: false
            }
        );
        assert_eq!(
            apply_delta(&mid, -100),
            VolumeState {
                percent: 0,
                muted: false
            }
        );
        assert_eq!(
            apply_delta(&mid, i32::MAX),
            VolumeState {
                percent: 100,
                muted: false
            }
        );
        assert_eq!(
            apply_delta(&mid, i32::MIN),
            VolumeState {
                percent: 0,
                muted: false
            }
        );

        let muted = VolumeState {
            percent: 30,
            muted: true,
        };
        assert_eq!(
            apply_delta(&muted, 5),
            VolumeState {
                percent: 35,
                muted: false
            }
        );
        assert_eq!(
            apply_delta(&muted, 0),
            VolumeState {
                percent: 30,
                muted: true
            }
        );
        assert_eq!(
            apply_delta(&muted, -5),
            VolumeState {
                percent: 25,
                muted: true
            }
        );

        let muted_max = VolumeState {
            percent: 100,
            muted: true,
        };
        assert_eq!(
            apply_delta(&muted_max, 5),
            VolumeState {
                percent: 100,
                muted: false
            }
        );
    }

    #[test]
    #[ignore = "needs a real audio output; read-only"]
    fn reads_current_volume_from_mta_and_sta_threads() {
        use windows::Win32::System::Com::COINIT_APARTMENTTHREADED;

        let from_mta = std::thread::spawn(current).join().unwrap().unwrap();
        let from_sta = std::thread::spawn(|| {
            let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            let state = current();
            if hr.is_ok() {
                unsafe { CoUninitialize() };
            }
            state
        })
        .join()
        .unwrap()
        .unwrap();

        assert!(from_mta.percent <= 100);
        assert_eq!(from_mta, from_sta);
        println!("current volume: {from_mta:?}");
    }
}
