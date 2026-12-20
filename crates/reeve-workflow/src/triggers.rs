//! Schedule admission and per-bill window checks. Time is minutes since midnight WIB.
#[derive(Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Trigger {
    Schedule {
        interval_minutes: u32,
        minute_wib: u16,
    },
    Message,
    Form,
    Webhook,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    ScheduleOnly,
    TooFrequent,
    InvalidTime,
    BeforeEight,
    AlreadySent,
}

pub fn validate(trigger: &Trigger) -> Result<(), Refusal> {
    match trigger {
        Trigger::Schedule {
            interval_minutes,
            minute_wib,
        } => {
            if *interval_minutes < 1440 {
                return Err(Refusal::TooFrequent);
            }
            if *minute_wib >= 1440 {
                return Err(Refusal::InvalidTime);
            }
            if *minute_wib < 480 {
                return Err(Refusal::BeforeEight);
            }
            Ok(())
        }
        _ => Err(Refusal::ScheduleOnly),
    }
}

/// History must be durable, scoped to the bill and due window, and checked atomically
/// with the caller's reservation. This function does not itself reserve or send.
pub fn admit(
    trigger: &Trigger,
    current_minute_wib: u16,
    already_reserved: bool,
) -> Result<(), Refusal> {
    validate(trigger)?;
    if current_minute_wib >= 1440 {
        return Err(Refusal::InvalidTime);
    }
    if current_minute_wib < 480 {
        return Err(Refusal::BeforeEight);
    }
    if already_reserved {
        return Err(Refusal::AlreadySent);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn schedule_only_and_limits() {
        for t in [Trigger::Message, Trigger::Form, Trigger::Webhook] {
            assert_eq!(validate(&t), Err(Refusal::ScheduleOnly));
        }
        assert_eq!(
            validate(&Trigger::Schedule {
                interval_minutes: 59,
                minute_wib: 480
            }),
            Err(Refusal::TooFrequent)
        );
        assert_eq!(
            validate(&Trigger::Schedule {
                interval_minutes: 1440,
                minute_wib: 479
            }),
            Err(Refusal::BeforeEight)
        );
        assert_eq!(
            validate(&Trigger::Schedule {
                interval_minutes: 1440,
                minute_wib: 1440
            }),
            Err(Refusal::InvalidTime)
        );
        let t = Trigger::Schedule {
            interval_minutes: 1440,
            minute_wib: 480,
        };
        assert_eq!(admit(&t, 479, false), Err(Refusal::BeforeEight));
        assert_eq!(admit(&t, 480, true), Err(Refusal::AlreadySent));
        assert_eq!(admit(&t, 480, false), Ok(()));
    }
}

/// Owner-facing schedule choice. The other trigger types remain unavailable.
#[derive(Debug, PartialEq, Eq)]
pub struct StartCard {
    pub question: &'static str,
    pub options: [&'static str; 3],
    pub recommended: &'static str,
    pub impact: &'static str,
    pub risk: &'static str,
    pub cost: &'static str,
    pub default: &'static str,
    pub undo: &'static str,
}
pub fn start_card() -> StartCard {
    StartCard {
        question: "When should Reeve check?",
        options: ["Daily at 08:00 WIB", "Choose a later time", "Explain first"],
        recommended: "Daily at 08:00 WIB",
        impact: "Reeve checks each day.",
        risk: "A reminder may need your review.",
        cost: "Channel charges may apply.",
        default: "Do not start until you choose.",
        undo: "Pause or change the schedule.",
    }
}
