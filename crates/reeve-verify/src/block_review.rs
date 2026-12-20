//! Review counts are derived from verified blocked receipts, never from mutable counters.
use reeve_receipts::{verify, Ledger, Store};

#[derive(Debug, PartialEq, Eq)]
pub struct ReviewStatus {
    pub blocked: usize,
    pub review: bool,
    pub owner_en: &'static str,
    pub owner_id: &'static str,
}

/// None is the separate unbound bucket. A zero threshold is rejected.
pub fn status<S: Store>(
    ledger: &Ledger<S>,
    version: Option<&str>,
    threshold: usize,
) -> Result<ReviewStatus, &'static str> {
    if threshold == 0 {
        return Err("threshold must be positive");
    }
    if let Some(v) = version {
        if v.len() != 64
            || !v
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err("invalid version");
        }
    }
    let entries = ledger.store().entries().map_err(|_| "ledger unavailable")?;
    verify(&entries).map_err(|_| "ledger invalid")?;
    let blocked = entries
        .iter()
        .filter(|entry| {
            let f = entry.fields();
            f.get("kind").and_then(|x| x.as_str()) == Some("operation")
                && f.get("event").and_then(|x| x.as_str()) == Some("blocked")
                && f.get("recipe_version_hash").and_then(|x| x.as_str()) == version
        })
        .count();
    let review = blocked >= threshold;
    let (owner_en, owner_id) = if review {
        (
            "Several messages were held. Please review this automation with support.",
            "Beberapa pesan ditahan. Tinjau otomatisasi ini bersama tim bantuan.",
        )
    } else {
        (
            "Messages held for safety are being counted.",
            "Pesan yang ditahan demi keamanan sedang dihitung.",
        )
    };
    Ok(ReviewStatus {
        blocked,
        review,
        owner_en,
        owner_id,
    })
}
