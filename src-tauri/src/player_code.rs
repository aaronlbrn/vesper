//! The code that opens the profile of a player: four digits, against the curious of the living room.

use crate::settings::{PersistedState, Player, OWNER, SECRET_SET_MARKER};
use serde::{Deserialize, Serialize};

const DIGITS: usize = 4;
const TRIES: u32 = 5;
/// Seconds to wait after `TRIES` wrong codes
const WAIT: u64 = 30;
/// Seconds before a forgotten code goes away, on a PC where Windows cannot tell who is there
const DROPS_AFTER: u64 = 24 * 60 * 60;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Code {
    /// Empty: no code. Encrypted by Windows in settings.json, and only a marker for the interface
    pub digits: String,
    pub wrong: u32,
    /// Seconds since 1970, 0 when there is nothing to wait for
    pub wait_until: u64,
    /// Seconds since 1970, 0 unless the owner forgot it
    pub drops_at: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Attempt {
    Open,
    /// Tries left
    Wrong(u32),
    /// Seconds left
    Wait(u64),
}

/// What the interface gets back for a code.
#[derive(Debug, Clone, Default, Serialize)]
pub struct CodeAnswer {
    pub open: bool,
    /// Tries left before a wait
    pub left: u32,
    /// Seconds to wait
    pub wait: u64,
    /// Someone had said this code was forgotten: it stays after all
    pub kept: bool,
    pub settings: Option<PersistedState>,
}

fn is_valid(digits: &str) -> bool {
    digits.len() == DIGITS && digits.bytes().all(|b| b.is_ascii_digit())
}

/// Seconds left. A longer wait than Vesper ever gives means that the clock of the PC was set back.
fn left_until(at: u64, now: u64, longest: u64) -> u64 {
    Some(at.saturating_sub(now)).filter(|left| *left <= longest).unwrap_or(0)
}

impl Code {
    pub fn is_set(&self) -> bool {
        !self.digits.is_empty()
    }

    pub fn redact(&mut self) {
        if self.is_set() {
            self.digits = SECRET_SET_MARKER.to_string();
        }
    }

    /// A forgotten code goes away in its time.
    fn settle(&mut self, now: u64) {
        if self.drops_at > 0 && left_until(self.drops_at, now, DROPS_AFTER) == 0 {
            *self = Self::default();
        }
    }

    fn forget_later(&mut self, now: u64) {
        if self.is_set() && self.drops_at == 0 {
            self.drops_at = now + DROPS_AFTER;
        }
    }

    fn try_open(&mut self, typed: &str, now: u64) -> Attempt {
        self.settle(now);
        if !self.is_set() {
            return Attempt::Open;
        }
        let wait = left_until(self.wait_until, now, WAIT);
        if wait > 0 {
            return Attempt::Wait(wait);
        }
        self.wait_until = 0;
        if typed == self.digits {
            self.wrong = 0;
            self.drops_at = 0;
            return Attempt::Open;
        }
        self.wrong += 1;
        if self.wrong < TRIES {
            return Attempt::Wrong(TRIES - self.wrong);
        }
        self.wrong = 0;
        self.wait_until = now + WAIT;
        Attempt::Wait(WAIT)
    }
}

impl PersistedState {
    fn coded(&mut self, id: &str) -> Result<&mut Player, String> {
        self.players.iter_mut().find(|p| p.id == id).ok_or_else(|| tr!("Ce joueur n’existe plus."))
    }

    fn try_code(&mut self, id: &str, typed: &str, now: u64) -> Result<CodeAnswer, String> {
        let code = &mut self.coded(id)?.code;
        let was_leaving = code.drops_at > 0;
        let answer = match code.try_open(typed, now) {
            Attempt::Open => CodeAnswer { open: true, kept: was_leaving && code.is_set(), ..Default::default() },
            Attempt::Wrong(left) => CodeAnswer { left, ..Default::default() },
            Attempt::Wait(wait) => CodeAnswer { wait, ..Default::default() },
        };
        Ok(answer)
    }

    /// Plays as `id` once the code is right. Opens a profile without a code too.
    pub fn open_player(&mut self, id: &str, typed: &str, now: u64) -> Result<CodeAnswer, String> {
        let answer = self.try_code(id, typed, now)?;
        if answer.open {
            self.switch_player(id)?;
        }
        Ok(answer)
    }

    /// Sets, changes or removes (`code` empty) the code of the one who plays. The owner also removes those of
    /// the others, without knowing them.
    pub fn set_player_code(&mut self, id: &str, current: &str, code: &str, now: u64) -> Result<CodeAnswer, String> {
        if !code.is_empty() && !is_valid(code) {
            return Err(tr!("Le code doit avoir 4 chiffres."));
        }
        let mine = id == self.active_player();
        let as_owner = !mine && self.active_player() == OWNER && code.is_empty();
        if !mine && !as_owner {
            return Err(tr!("Ce profil est protégé par un code."));
        }
        let answer = if as_owner { CodeAnswer { open: true, ..Default::default() } } else { self.try_code(id, current, now)? };
        if answer.open {
            self.coded(id)?.code = Code { digits: code.to_string(), ..Default::default() };
        }
        Ok(answer)
    }

    pub fn is_player_locked(&mut self, id: &str, now: u64) -> bool {
        self.coded(id).is_ok_and(|p| {
            p.code.settle(now);
            p.code.is_set()
        })
    }

    /// The owner forgot theirs. `proven`: Windows knows it is them.
    pub fn forget_owner_code(&mut self, proven: bool, now: u64) -> Result<(), String> {
        let code = &mut self.coded(OWNER)?.code;
        if proven {
            *code = Code::default();
        } else {
            code.forget_later(now);
        }
        Ok(())
    }
}

/// Asks Windows who is there: its PIN, a face or a fingerprint. None: this PC has nothing to ask.
#[cfg(windows)]
pub fn ask_windows(window: isize, message: &str) -> Result<Option<bool>, String> {
    use windows::Security::Credentials::UI::{
        UserConsentVerificationResult, UserConsentVerifier, UserConsentVerifierAvailability,
    };
    use windows::Win32::{Foundation::HWND, System::WinRT::IUserConsentVerifierInterop};
    use windows_future::IAsyncOperation;

    let ask = || -> windows::core::Result<Option<bool>> {
        if UserConsentVerifier::CheckAvailabilityAsync()?.join()? != UserConsentVerifierAvailability::Available {
            return Ok(None);
        }
        let verifier = windows::core::factory::<UserConsentVerifier, IUserConsentVerifierInterop>()?;
        let asked: IAsyncOperation<UserConsentVerificationResult> =
            unsafe { verifier.RequestVerificationForWindowAsync(HWND(window as *mut _), &message.into())? };
        Ok(Some(asked.join()? == UserConsentVerificationResult::Verified))
    };
    ask().map_err(crate::lang::technical)
}

#[cfg(not(windows))]
pub fn ask_windows(_window: isize, _message: &str) -> Result<Option<bool>, String> {
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000;

    fn two_players() -> PersistedState {
        let player = |id: &str| Player { id: id.into(), name: id.into(), ..Default::default() };
        PersistedState { players: vec![player(OWNER), player("p2")], ..Default::default() }
    }

    fn with_code(digits: &str) -> Code {
        Code { digits: digits.into(), ..Default::default() }
    }

    #[test]
    fn five_wrong_codes_make_wait_even_for_the_right_one() {
        let mut code = with_code("1234");
        for left in [4, 3, 2, 1] {
            assert_eq!(code.try_open("0000", NOW), Attempt::Wrong(left));
        }
        assert_eq!(code.try_open("0000", NOW), Attempt::Wait(30));
        assert_eq!(code.try_open("1234", NOW + 10), Attempt::Wait(20));
        assert_eq!(code.try_open("1234", NOW + 30), Attempt::Open);
        assert_eq!(code.try_open("0000", NOW + 31), Attempt::Wrong(4), "the count starts again");
    }

    #[test]
    fn a_clock_set_back_does_not_lock_for_years() {
        let mut code = Code { wait_until: NOW + 30, ..with_code("1234") };
        assert_eq!(code.try_open("1234", NOW - 1_000_000), Attempt::Open);
    }

    #[test]
    fn a_forgotten_code_leaves_after_a_day_unless_the_right_one_comes() {
        let mut s = two_players();
        s.players[0].code = with_code("1234");
        s.forget_owner_code(false, NOW).unwrap();
        s.forget_owner_code(false, NOW + 5000).unwrap();
        assert_eq!(s.players[0].code.drops_at, NOW + DROPS_AFTER, "asking again does not start over");
        assert!(!s.open_player(OWNER, "", NOW + 100).unwrap().open);
        let mut later = s.clone();
        let opened = s.open_player(OWNER, "1234", NOW + 200).unwrap();
        assert!(opened.open && opened.kept);
        assert!(s.is_player_locked(OWNER, NOW + 200) && s.players[0].code.drops_at == 0);
        assert!(later.is_player_locked(OWNER, NOW + DROPS_AFTER - 1));
        let mut switching = later.clone();
        assert!(!switching.is_player_locked(OWNER, NOW + DROPS_AFTER));
        let opened = later.open_player(OWNER, "", NOW + DROPS_AFTER).unwrap();
        assert!(opened.open && !opened.kept);
        s.forget_owner_code(true, NOW).unwrap();
        assert!(!s.is_player_locked(OWNER, NOW));
    }

    #[test]
    fn a_profile_opens_with_its_code_only() {
        let mut s = two_players();
        s.players[1].code = with_code("1234");
        assert_eq!(s.open_player("p2", "4321", NOW).unwrap().left, 4);
        assert_eq!(s.active_player(), OWNER);
        assert!(s.open_player("p2", "1234", NOW).unwrap().open);
        assert_eq!(s.active_player(), "p2");
        assert!(s.open_player(OWNER, "", NOW).unwrap().open, "no code there");
        assert!(s.open_player("gone", "", NOW).is_err());
    }

    #[test]
    fn only_the_one_who_plays_sets_a_code_and_the_owner_removes_the_others() {
        let mut s = two_players();
        assert!(s.set_player_code(OWNER, "", "12a4", NOW).is_err());
        assert!(s.set_player_code(OWNER, "", "12345", NOW).is_err());
        assert!(s.set_player_code("p2", "", "1234", NOW).is_err(), "the owner does not choose for them");
        assert!(s.set_player_code(OWNER, "", "1234", NOW).unwrap().open);
        assert!(!s.set_player_code(OWNER, "0000", "5678", NOW).unwrap().open);
        assert!(s.set_player_code(OWNER, "1234", "5678", NOW).unwrap().open);
        assert_eq!(s.players[0].code, with_code("5678"));

        s.players[1].code = with_code("1111");
        assert!(s.set_player_code("p2", "", "", NOW).unwrap().open);
        assert!(!s.is_player_locked("p2", NOW));

        s.switch_player("p2").unwrap();
        assert!(s.set_player_code(OWNER, "", "", NOW).is_err());
        assert!(s.is_player_locked(OWNER, NOW));
    }

    #[test]
    fn changing_a_name_keeps_the_code_and_the_interface_never_sees_it() {
        let mut s = two_players();
        s.players[0].code = with_code("1234");
        let seen = s.redacted_for_frontend().players[0].clone();
        assert_eq!(seen.code.digits, SECRET_SET_MARKER);
        s.save_player(Player { name: "Autre".into(), ..seen }).unwrap();
        assert_eq!(s.players[0].code, with_code("1234"));
        s.save_player(Player { id: "p3".into(), name: "C".into(), code: with_code("9999"), ..Default::default() }).unwrap();
        assert!(!s.is_player_locked("p3", NOW));
    }

    /// Shows the window of Windows: `cargo test asks_windows -- --ignored`
    #[test]
    #[ignore]
    fn asks_windows() {
        println!("{:?}", ask_windows(0, "Vesper"));
    }
}
