//! The window locks (T-PL-967, KEP-34). An employee, or a child, at the owner's computer reads no
//! name and writes to no customer.
//!
//! - **The program is locked, not the picture.** While it is locked every route answers only
//!   "locked", before the call is looked at any further ([`shut`]). A route that is added later is
//!   locked by itself.
//! - It is locked whenever Reeve is started, and after some minutes without a press or a key. The
//!   screens tell of a key with `still_here`; what they read by themselves does not count.
//! - The owner code opens it, with the five tries that the code has everywhere.
//! - **Pausing is always possible.** It can only make things safer. Going on is not.
//! - Automations go on: what was approved is approved. Nothing new can be.
//! - Time is the real clock, also with a practice clock. A computer that slept comes back locked,
//!   and so does one whose clock was set back.
//!
//! Before there is a code there is nothing to lock. Open: the files can still be read on the disk by
//! whoever runs programs as the owner.

use crate::api::{ErrorCode, LockAction, LockAfter, LockCall, LockView, Pause, Recover, Tongue};
use crate::core::Core;
use crate::plan::Both;
use crate::state::No;
use crate::web::{Call, Method};
use crate::words::pick;

/// The minutes the owner can choose. "Never" is not one of them.
pub const CHOICES: [u16; 3] = [5, 15, 60];
/// While a copy that was put back waits for the owner's answer, nothing "goes on" (T-PL-965).
const HELD: (&str, &str) = (
    "This Reeve was put back from a copy: nothing goes out until you have answered the card.",
    "Reeve ini dikembalikan dari salinan: tidak ada yang keluar sampai Anda menjawab kartunya.",
);
const USUAL: u16 = 15;
/// A computer corrects its clock by a moment. More than this is a clock that was set back.
const CORRECTED_SECS: u64 = 60;

/// Kept in memory only, so every start is locked.
#[derive(Debug, Default)]
pub(crate) struct Lock {
    /// Off only in tests of other things.
    used: bool,
    /// The last press or key, by the real clock. `None`: locked.
    pressed: Option<u64>,
    /// The latest the clock has shown since. A clock that goes back behind it was set back.
    seen: u64,
}

/// The one refusal while it is locked. It says nothing about the business.
pub(crate) fn locked() -> No {
    No::new(
        ErrorCode::Locked,
        ["Reeve is locked.", "Reeve terkunci."],
        [
            "Open it with your owner code.",
            "Buka dengan kode pemilik Anda.",
        ],
    )
}

/// What may be asked for while it is locked: how the lock is, opening it, and a pause.
fn always(call: &Call) -> bool {
    match (call.method, call.path.trim_matches('/')) {
        (Method::Get, "lock") => true,
        (Method::Post, "lock") => serde_json::from_slice::<LockCall>(&call.body)
            .is_ok_and(|said| said.action == LockAction::Open),
        // The owner code is forgotten: the recovery code makes a new one, and it stays locked.
        (Method::Post, "recover") => serde_json::from_slice::<Recover>(&call.body).is_ok(),
        (Method::Post, "pause") => {
            serde_json::from_slice::<Pause>(&call.body).is_ok_and(|pause| pause.on)
        }
        _ => false,
    }
}

/// Looked at before every call. `Some`: this is the answer.
pub(crate) fn shut(core: &mut Core, call: &Call) -> Option<No> {
    if core.is_locked() {
        return (!always(call)).then(locked);
    }
    if call.method == Method::Post {
        core.pressed();
    }
    None
}

impl Core {
    pub(crate) fn use_lock(&mut self) {
        self.lock.used = true;
    }

    fn lock_minutes(&self) -> u16 {
        let chosen = self.state.lock_minutes;
        chosen.filter(|m| CHOICES.contains(m)).unwrap_or(USUAL)
    }

    /// Looks at the clock. Once it is locked only the code opens it, whatever the clock says later.
    pub(crate) fn is_locked(&mut self) -> bool {
        if !self.lock.used || self.state.setup.is_none() {
            return false;
        }
        let limit = u64::from(self.lock_minutes()) * 60;
        self.lock.pressed = match (self.real_now(), self.lock.pressed) {
            (Some(now), Some(at)) if self.lock.seen <= now + CORRECTED_SECS && now < at + limit => {
                self.lock.seen = self.lock.seen.max(now);
                Some(at.min(now))
            }
            _ => None,
        };
        self.lock.pressed.is_none()
    }

    fn pressed(&mut self) {
        self.lock.pressed = self.real_now();
        self.lock.seen = self.lock.pressed.unwrap_or(0);
    }

    pub(crate) fn lock_now(&mut self) {
        self.lock.pressed = None;
    }

    /// Seconds until it locks. `None`: it is locked, or there is nothing to lock.
    pub(crate) fn locks_in(&self) -> Option<u64> {
        self.state.setup.as_ref().filter(|_| self.lock.used)?;
        let end = self.lock.pressed? + u64::from(self.lock_minutes()) * 60;
        Some(end.saturating_sub(self.real_now()?))
    }

    pub(crate) fn lock_view(&mut self, t: Tongue) -> LockView {
        let locked = self.is_locked();
        let minutes = self.lock_minutes();
        let now = self.real_now().unwrap_or_default();
        let settings = self.state.setup.as_ref();
        let wait = settings.and_then(|s| s.owner_code.closed_for(now));
        LockView {
            locked,
            business_name: settings.map(|s| s.business_name.clone()),
            waiting: crate::decide::waiting_words(self.open_decisions(), t),
            mode: self.mode(),
            language: self.language(),
            chosen_language: self.state.screen_language,
            locks_in: self.locks_in().filter(|_| !locked),
            minutes,
            choices: CHOICES
                .map(|minutes| LockAfter {
                    minutes,
                    text: format!("{minutes} {}", pick(t, "minutes", "menit")),
                })
                .to_vec(),
            wait: wait.map(|secs| {
                let minutes = secs.div_ceil(60);
                let unit = if minutes == 1 { "minute" } else { "minutes" };
                match t {
                    Tongue::En => format!("Too many wrong codes. Try again after {minutes} {unit}."),
                    Tongue::Id => format!("Terlalu banyak kode salah. Coba lagi setelah {minutes} menit."),
                }
            }),
            holds: self.restore_holds().then(|| pick(t, HELD.0, HELD.1).to_string()),
            wait_secs: wait,
            forgotten: if self.state.backup.keys.is_empty() {
                pick(
                    t,
                    "Nobody can look your code up, also not the makers of Reeve. A way back exists only if you made a recovery code for the copies: it makes a new owner code. What you approved goes on running, and you can still pause everything. Write the code down and keep it in a safe place, not next to this computer.",
                    "Tidak ada yang bisa melihat kode Anda, juga bukan pembuat Reeve. Jalan kembali hanya ada jika Anda sudah membuat kode pemulihan untuk salinan: kode itu membuat kode pemilik baru. Yang sudah Anda setujui tetap berjalan, dan Anda masih bisa menjeda semuanya. Tulis kodenya dan simpan di tempat aman, bukan di dekat komputer ini.",
                )
            } else {
                pick(
                    t,
                    "Forgot your code? Type the recovery code that you wrote down for the copies: it makes a new owner code. Everything that ran by itself then asks you again. What you approved goes on running meanwhile, and you can still pause everything.",
                    "Lupa kode Anda? Ketik kode pemulihan yang Anda tulis untuk salinan: kode itu membuat kode pemilik baru. Semua yang tadinya jalan sendiri lalu bertanya lagi. Yang sudah Anda setujui tetap berjalan, dan Anda masih bisa menjeda semuanya.",
                )
            }
            .into(),
        }
    }

    pub(crate) fn lock_call(&mut self, said: &LockCall) -> Result<Both, No> {
        self.must_be_set_up()?;
        if !self.lock.used {
            return Err(No::not_here());
        }
        match said.action {
            LockAction::Open => {
                if !self.is_locked() {
                    return Err(No::changed([
                        "Reeve is open already.",
                        "Reeve sudah terbuka.",
                    ]));
                }
                self.open_lock(said.owner_code.as_deref())?;
                self.pressed();
                Ok(Both::new("Reeve is open.", "Reeve terbuka."))
            }
            // The call itself was the press.
            LockAction::StillHere => Ok(Both::new("", "")),
            LockAction::Lock => {
                self.lock_now();
                Ok(if self.restore_holds() {
                    Both::new(
                        &format!("Reeve is locked. {}", HELD.0),
                        &format!("Reeve terkunci. {}", HELD.1),
                    )
                } else {
                    Both::new(
                        "Reeve is locked. Your automations go on.",
                        "Reeve terkunci. Otomatisasi Anda tetap berjalan.",
                    )
                })
            }
            LockAction::Minutes => {
                let minutes = said.minutes.filter(|m| CHOICES.contains(m));
                let minutes = minutes.ok_or_else(|| {
                    No::not_accepted([
                        "Reeve can lock after 5, 15 or 60 minutes.",
                        "Reeve bisa mengunci setelah 5, 15, atau 60 menit.",
                    ])
                })?;
                self.change(|c, _| {
                    c.state.lock_minutes = Some(minutes);
                    Ok(Both {
                        en: format!("Reeve locks after {minutes} minutes without a press."),
                        id: format!("Reeve mengunci setelah {minutes} menit tanpa ditekan."),
                    })
                })
            }
        }
    }

    /// One try with the code. It is on the disk before the answer, so a new start gives no new tries.
    fn open_lock(&mut self, code: Option<&str>) -> Result<(), No> {
        if self.broken.is_none() {
            return self.change(|c, _| c.check_code(code).map(|_| ()));
        }
        // Nothing may be written any more, and the owner still has to read what is there.
        self.check_code_unsaved(code).map(|_| ())
    }
}
