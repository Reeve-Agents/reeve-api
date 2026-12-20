//! Owner automation requests (T-AG-800, BP-11.1.1).
//!
//! An owner types what they want in plain words, for example "remind tenants 3 days before rent is
//! due" or "tell subscribers the day before their plan renews". This module saves that request with
//! who asked (an owner ID and a pseudonym, never a real name) and when (WIB, UTC+7). A request with
//! no text or no owner is refused, so every saved request can be traced to someone.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Longest request text kept, in characters. Longer text is refused, not cut.
pub const MAX_TEXT_CHARS: usize = 2000;

/// WIB is UTC+7 all year (Indonesia has no daylight saving).
const WIB_OFFSET_SECS: i64 = 7 * 3600;

/// One saved request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnerRequest {
    /// Stable ID in save order, for example `REQ-0001`.
    pub id: String,
    pub owner_id: String,
    /// Alias shown on receipts and screens instead of the owner's name, for example `O01`.
    pub pseudonym: String,
    /// The request as the owner typed it, trimmed.
    pub text: String,
    /// Save time in WIB, for example `2026-12-21T08:00:00+07:00`.
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RequestError {
    EmptyText,
    TextTooLong {
        chars: usize,
    },
    MissingOwner,
    MissingPseudonym,
    /// The pseudonym is the owner ID itself, so nothing was hidden.
    PseudonymIsOwnerId,
    /// The request could not be written to disk, so it was not saved.
    Storage(String),
}

impl fmt::Display for RequestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RequestError::EmptyText => write!(f, "the request is empty"),
            RequestError::TextTooLong { chars } => {
                write!(
                    f,
                    "the request has {chars} characters, the limit is {MAX_TEXT_CHARS}"
                )
            }
            RequestError::MissingOwner => write!(f, "the request has no owner"),
            RequestError::MissingPseudonym => write!(f, "the request has no pseudonym"),
            RequestError::PseudonymIsOwnerId => {
                write!(f, "the pseudonym must differ from the owner ID")
            }
            RequestError::Storage(m) => write!(f, "could not store the request: {m}"),
        }
    }
}

impl std::error::Error for RequestError {}

/// Format Unix seconds as a WIB timestamp, `YYYY-MM-DDTHH:MM:SS+07:00`.
pub fn wib_timestamp(unix_secs: i64) -> String {
    let local = unix_secs + WIB_OFFSET_SECS;
    let days = local.div_euclid(86_400);
    let secs = local.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}+07:00",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    )
}

/// Days since 1970-01-01 to (year, month, day). Proleptic Gregorian calendar.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// Requests kept in memory, and appended to a file (one JSON object per line) when one is given.
#[derive(Debug, Default)]
pub struct RequestStore {
    items: Vec<OwnerRequest>,
    file: Option<PathBuf>,
}

impl RequestStore {
    /// A store that lives only in memory.
    pub fn in_memory() -> RequestStore {
        RequestStore::default()
    }

    /// A store backed by a file. Existing lines are loaded; new requests are appended.
    pub fn open(path: &Path) -> Result<RequestStore, RequestError> {
        let mut items = Vec::new();
        if path.exists() {
            let raw = fs::read_to_string(path).map_err(|e| RequestError::Storage(e.to_string()))?;
            for line in raw.lines().filter(|l| !l.trim().is_empty()) {
                let item: OwnerRequest =
                    serde_json::from_str(line).map_err(|e| RequestError::Storage(e.to_string()))?;
                items.push(item);
            }
        }
        Ok(RequestStore {
            items,
            file: Some(path.to_path_buf()),
        })
    }

    /// Save one request. `now_unix` is the current time in Unix seconds, passed in by the caller.
    pub fn save(
        &mut self,
        owner_id: &str,
        pseudonym: &str,
        text: &str,
        now_unix: i64,
    ) -> Result<&OwnerRequest, RequestError> {
        let owner_id = owner_id.trim();
        let pseudonym = pseudonym.trim();
        let text = text.trim();
        if owner_id.is_empty() {
            return Err(RequestError::MissingOwner);
        }
        if pseudonym.is_empty() {
            return Err(RequestError::MissingPseudonym);
        }
        if pseudonym == owner_id {
            return Err(RequestError::PseudonymIsOwnerId);
        }
        if text.is_empty() {
            return Err(RequestError::EmptyText);
        }
        let chars = text.chars().count();
        if chars > MAX_TEXT_CHARS {
            return Err(RequestError::TextTooLong { chars });
        }
        let item = OwnerRequest {
            id: format!("REQ-{:04}", self.items.len() + 1),
            owner_id: owner_id.to_string(),
            pseudonym: pseudonym.to_string(),
            text: text.to_string(),
            created_at: wib_timestamp(now_unix),
        };
        if let Some(path) = &self.file {
            let line =
                serde_json::to_string(&item).map_err(|e| RequestError::Storage(e.to_string()))?;
            let mut f = OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .map_err(|e| RequestError::Storage(e.to_string()))?;
            writeln!(f, "{line}").map_err(|e| RequestError::Storage(e.to_string()))?;
        }
        self.items.push(item);
        Ok(self.items.last().expect("just pushed"))
    }

    pub fn all(&self) -> &[OwnerRequest] {
        &self.items
    }

    pub fn get(&self, id: &str) -> Option<&OwnerRequest> {
        self.items.iter().find(|r| r.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 2026-12-21 01:00:00 UTC is 08:00:00 WIB the same day.
    const T: i64 = 1_797_814_800;

    #[test]
    fn wib_timestamp_matches_known_instants() {
        assert_eq!(wib_timestamp(0), "1970-01-01T07:00:00+07:00");
        assert_eq!(wib_timestamp(T), "2026-12-21T08:00:00+07:00");
        // 17:00 UTC is already the next day in WIB.
        assert_eq!(wib_timestamp(T + 16 * 3600), "2026-12-22T00:00:00+07:00");
        // Leap day 2028-02-29 12:00 UTC.
        assert_eq!(wib_timestamp(1_835_438_400), "2028-02-29T19:00:00+07:00");
    }

    #[test]
    fn saves_the_rent_reminder_request_with_all_fields() {
        let mut s = RequestStore::in_memory();
        let r = s
            .save(
                "owner-1",
                "O01",
                "  remind tenants 3 days before rent is due  ",
                T,
            )
            .unwrap()
            .clone();
        assert_eq!(r.id, "REQ-0001");
        assert_eq!(r.owner_id, "owner-1");
        assert_eq!(r.pseudonym, "O01");
        assert_eq!(r.text, "remind tenants 3 days before rent is due");
        assert_eq!(r.created_at, "2026-12-21T08:00:00+07:00");
        assert_eq!(s.get("REQ-0001"), Some(&r));
    }

    #[test]
    fn works_for_other_businesses_and_numbers_ids_in_order() {
        let mut s = RequestStore::in_memory();
        s.save(
            "owner-1",
            "O01",
            "tell subscribers the day before their plan renews",
            T,
        )
        .unwrap();
        s.save(
            "owner-2",
            "O02",
            "chase unpaid invoices 7 days after the due date",
            T + 60,
        )
        .unwrap();
        s.save(
            "owner-1",
            "O01",
            "warn me when stock of any item drops below 5",
            T + 120,
        )
        .unwrap();
        let ids: Vec<&str> = s.all().iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["REQ-0001", "REQ-0002", "REQ-0003"]);
    }

    #[test]
    fn rejects_empty_and_unattributed_requests() {
        let mut s = RequestStore::in_memory();
        assert_eq!(
            s.save("owner-1", "O01", "", T).unwrap_err(),
            RequestError::EmptyText
        );
        assert_eq!(
            s.save("owner-1", "O01", "   \n\t ", T).unwrap_err(),
            RequestError::EmptyText
        );
        assert_eq!(
            s.save("", "O01", "remind tenants", T).unwrap_err(),
            RequestError::MissingOwner
        );
        assert_eq!(
            s.save("  ", "O01", "remind tenants", T).unwrap_err(),
            RequestError::MissingOwner
        );
        assert_eq!(
            s.save("owner-1", "", "remind tenants", T).unwrap_err(),
            RequestError::MissingPseudonym
        );
        assert_eq!(
            s.save("owner-1", "owner-1", "remind tenants", T)
                .unwrap_err(),
            RequestError::PseudonymIsOwnerId
        );
        assert!(
            s.all().is_empty(),
            "a refused request must leave nothing behind"
        );
    }

    #[test]
    fn rejects_text_over_the_limit_and_keeps_text_at_the_limit() {
        let mut s = RequestStore::in_memory();
        let long = "a".repeat(MAX_TEXT_CHARS + 1);
        assert_eq!(
            s.save("owner-1", "O01", &long, T).unwrap_err(),
            RequestError::TextTooLong {
                chars: MAX_TEXT_CHARS + 1
            }
        );
        assert!(s
            .save("owner-1", "O01", &"a".repeat(MAX_TEXT_CHARS), T)
            .is_ok());
    }

    #[test]
    fn file_store_survives_a_restart_and_keeps_numbering() {
        let dir = std::env::temp_dir().join(format!("reeve-requests-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("requests.jsonl");
        let _ = fs::remove_file(&path);
        {
            let mut s = RequestStore::open(&path).unwrap();
            s.save(
                "owner-1",
                "O01",
                "remind tenants 3 days before rent is due",
                T,
            )
            .unwrap();
        }
        let mut s = RequestStore::open(&path).unwrap();
        assert_eq!(s.all().len(), 1);
        assert_eq!(s.all()[0].created_at, "2026-12-21T08:00:00+07:00");
        assert_eq!(
            s.save(
                "owner-1",
                "O01",
                "post the weekly special every Monday",
                T + 1
            )
            .unwrap()
            .id,
            "REQ-0002"
        );
        assert_eq!(fs::read_to_string(&path).unwrap().lines().count(), 2);
        let _ = fs::remove_dir_all(&dir);
    }
}
