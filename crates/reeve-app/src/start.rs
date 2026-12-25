//! Opening a folder for the program (T-PL-961). The command `reeve` and the Mac app start the same
//! way and say the same words when they cannot.

use crate::chat::Channel;
use crate::core::{Clock, Core, Options};
use crate::owner_code::ROUNDS;
use crate::plan::Both;
use crate::rooms::House;
use crate::screens::Screens;
use crate::tell::Rules;
use crate::workspace::OpenError;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// Opens or makes the folder. `practice` asks for a clock that can skip ahead. The `Err` is for the
/// owner to read.
pub fn open_house(folder: &Path, practice: bool, screens: Screens) -> Result<House, Both> {
    open_house_at(folder, practice, screens, Box::new(computer_clock))
}

pub fn computer_clock() -> Option<u64> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
    Some(now.as_secs())
}

/// The same with another clock, for the walks in a browser.
pub fn open_house_at(
    folder: &Path,
    practice: bool,
    screens: Screens,
    clock: Clock,
) -> Result<House, Both> {
    open_house_in(folder, practice, screens, clock, Channel::practice())
}

/// The same, with messages to customers travelling by this channel (`Channel::by_hand()`: the owner
/// sends them herself).
pub fn open_house_in(
    folder: &Path,
    practice: bool,
    screens: Screens,
    clock: Clock,
    channel: Channel,
) -> Result<House, Both> {
    let options = Options {
        practice,
        clock,
        proposer: Box::new(Rules),
        rounds: ROUNDS,
        channel,
    };
    let core = Core::open(folder, options).map_err(|why| match why {
        OpenError::AlreadyOpen => Both::new(
            "Reeve is already open with this folder.",
            "Reeve sudah terbuka dengan folder ini.",
        ),
        OpenError::Folder(why) => Both::new(
            &format!("Reeve cannot use this folder: {why}"),
            &format!("Reeve tidak bisa memakai folder ini: {why}"),
        ),
    })?;
    if practice && !core.has_practice_clock() {
        return Err(Both::new(
            "This folder was made without a practice clock. Use another folder to practise.",
            "Folder ini dibuat tanpa jam latihan. Pakai folder lain untuk berlatih.",
        ));
    }
    // Whoever opens Reeve shows that they are the owner, also for practice (KEP-34).
    Ok(House::new(core, screens).with_lock())
}

/// Puts a copy back into an empty folder (T-PL-965). The folder is started once to look at it and to
/// mark it as restored; the program is started by the owner after that, as always.
pub fn restore_copy(
    file: &Path,
    code: &str,
    into: &Path,
    clock: Clock,
) -> Result<crate::backup_file::Manifest, crate::backup_restore::RestoreError> {
    let options = Options {
        practice: false,
        clock,
        proposer: Box::new(Rules),
        rounds: ROUNDS,
        channel: Channel::practice(),
    };
    crate::backup_restore::restore(
        file,
        code,
        crate::backup_file::PRODUCTION_COST,
        into,
        options,
    )
}
