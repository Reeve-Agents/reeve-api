//! Owner-facing deadline and silence default for an approval hold (T-DC-901).
//! Display data only: settlement still makes the actual decision.
use crate::approval_hold::{Hold, HoldState, DEADLINE_SECS};
use reeve_api::requests::wib_timestamp;
use reeve_verify::Lang;

#[derive(Debug, PartialEq, Eq)]
pub struct DeadlineView {
    /// The default when the owner does not answer.
    pub default: &'static str,
    /// The exact deadline in WIB, suitable for an owner to read.
    pub deadline: String,
    /// A sentence describing what happens or has happened.
    pub message: String,
    /// Presentation hint only. Settlement must still check the time and hold state.
    pub can_answer: bool,
}

/// Build a view for an open or parked hold. An invalid deadline is refused.
/// An unavailable or backwards clock never enables an answer.
pub fn deadline_view(hold: &Hold, now: Option<u64>, lang: Lang) -> Option<DeadlineView> {
    if !matches!(hold.state, HoldState::Open | HoldState::Parked)
        || hold.held_at.checked_add(DEADLINE_SECS) != Some(hold.deadline)
        || hold.deadline > 253_402_275_599
    // End of year 9999 in WIB.
    {
        return None;
    }
    let stamp = wib_timestamp(i64::try_from(hold.deadline).ok()?);
    let year = stamp.get(0..4)?;
    let month: usize = stamp.get(5..7)?.parse().ok()?;
    let day = stamp.get(8..10)?.parse::<u8>().ok()?;
    let time = if stamp.get(17..19)? == "00" {
        stamp.get(11..16)?
    } else {
        stamp.get(11..19)?
    };
    let months = match lang {
        Lang::English => [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ],
        Lang::Indonesian => [
            "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des",
        ],
    };
    let deadline = format!(
        "{day} {} {year}, {time} WIB",
        months.get(month.checked_sub(1)?)?
    );
    let can_answer = hold.state == HoldState::Open
        && now.is_some_and(|t| t >= hold.held_at && t < hold.deadline);
    let default = match lang {
        Lang::English => "Decline",
        Lang::Indonesian => "Tolak",
    };
    let message = match (lang, hold.state, now) {
        (Lang::English, HoldState::Parked, _) => {
            format!("This was declined because no answer arrived by {deadline}.")
        }
        (Lang::Indonesian, HoldState::Parked, _) => {
            format!("Ini ditolak karena tidak ada jawaban sampai {deadline}.")
        }
        (Lang::English, _, Some(t)) if t >= hold.deadline => {
            format!("The time to answer ended at {deadline}. This will be declined.")
        }
        (Lang::Indonesian, _, Some(t)) if t >= hold.deadline => {
            format!("Waktu untuk menjawab berakhir pada {deadline}. Ini akan ditolak.")
        }
        (Lang::English, _, _) if !can_answer => {
            "The time cannot be checked right now. Please try again later.".to_string()
        }
        (Lang::Indonesian, _, _) if !can_answer => {
            "Waktu belum dapat diperiksa. Silakan coba lagi nanti.".to_string()
        }
        (Lang::English, _, _) => {
            format!("If you do not answer by {deadline}, this will be declined.")
        }
        (Lang::Indonesian, _, _) => {
            format!("Jika Anda tidak menjawab sampai {deadline}, ini akan ditolak.")
        }
    };
    Some(DeadlineView {
        default,
        deadline,
        message,
        can_answer,
    })
}
