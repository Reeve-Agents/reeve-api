//! What is written down about reaching a person (T-PL-966): a phone number, an email, and that they
//! agreed to get messages. Only the owner writes it. All of it stays in the state: a receipt says
//! that a permission was written down or taken back, with the person's code and nothing else.

use crate::address::{self, shown};
use crate::api::{AddressChange, AgreeAll, AgreedHow, ChangePerson, Consent, Field, Tongue};
use crate::core::Core;
use crate::owner::plain_line;
use crate::plan::{Agreement, Both, Person};
use crate::state::No;
use crate::words::pick;
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{append_checked, sha256_hex, Body, DecisionBody};

/// How long the owner's own words about a permission may be.
const MAX_HOW: usize = 200;

/// An address as written, checked for its form. Nothing written: none.
fn checked(
    words: &str,
    form: fn(&str) -> Option<String>,
    field: Field,
    why: [&str; 2],
) -> Result<Option<String>, No> {
    if words.trim().is_empty() {
        return Ok(None);
    }
    form(words)
        .map(Some)
        .ok_or_else(|| No::not_accepted(why).at(field))
}

pub(crate) fn phone_of(words: &str) -> Result<Option<String>, No> {
    checked(
        words,
        address::phone,
        Field::Phone,
        [
            "This does not look like a phone number. Write it like 0812-3456-7890, or with + for another country.",
            "Ini tidak terlihat seperti nomor telepon. Tulis seperti 0812-3456-7890, atau pakai + untuk negara lain.",
        ],
    )
}

pub(crate) fn email_of(words: &str) -> Result<Option<String>, No> {
    checked(
        words,
        address::email,
        Field::Email,
        [
            "This does not look like an email address.",
            "Ini tidak terlihat seperti alamat email.",
        ],
    )
}

pub(crate) fn agreement(how: AgreedHow, words: Option<&str>, now: u64) -> Result<Agreement, No> {
    let words = match how {
        AgreedHow::Other => Some(plain_line(words.unwrap_or_default(), MAX_HOW).ok_or_else(
            || {
                No::not_accepted([
                    "Say in a few words how they agreed.",
                    "Tulis singkat bagaimana mereka setuju.",
                ])
                .at(Field::Words)
            },
        )?),
        _ => None,
    };
    Ok(Agreement {
        how,
        words,
        at: now,
    })
}

pub(crate) fn consent(said: Option<&Consent>, now: u64) -> Result<Option<Agreement>, No> {
    said.map(|c| agreement(c.how, c.words.as_deref(), now))
        .transpose()
}

impl Core {
    /// The receipt of a permission: which person, and whether it was written or taken back.
    pub(crate) fn permission_receipt(
        &mut self,
        alias: &str,
        given: bool,
        now: u64,
    ) -> Result<(), No> {
        let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
        let action = if given {
            "permission_written"
        } else {
            "permission_taken_back"
        };
        let id = format!("permission-{alias}-{now}");
        let body = Body::Decision(DecisionBody {
            at: wib_timestamp(now as i64),
            workspace: "people".into(),
            run_id: id,
            agent: "people".into(),
            conversation_id: alias.into(),
            trace_hash: sha256_hex(action.as_bytes()),
            action: Some(action.into()),
            action_class: None,
            subject: None,
        });
        append_checked(ledger, &self.scanner, &body)
            .map(|_| ())
            .map_err(|e| No::stopped_by(&e))
    }

    /// Old and new beside each other, for an address that would change or go. Empty when nothing
    /// that is already written down would change.
    pub fn address_check(
        &self,
        alias: &str,
        new: &ChangePerson,
        t: Tongue,
    ) -> Result<Vec<AddressChange>, No> {
        let person = self.person(alias).ok_or_else(No::not_here)?;
        let mut all = Vec::new();
        let mut look = |label: &str,
                        old: &Option<String>,
                        next: Option<Option<String>>,
                        seen: fn(&str) -> String| {
            let (Some(old), Some(next)) = (old, next) else {
                return;
            };
            if next.as_ref() != Some(old) {
                all.push(AddressChange {
                    label: label.into(),
                    before: seen(old),
                    after: next.as_deref().map(seen).unwrap_or_default(),
                });
            }
        };
        let phone = new.phone.as_deref().map(phone_of).transpose()?;
        let email = new.email.as_deref().map(email_of).transpose()?;
        look(pick(t, "Phone", "Telepon"), &person.phone, phone, shown);
        look("Email", &person.email, email, |e| e.into());
        Ok(all)
    }

    /// Writes what a change says about reaching them into `person`. Gives back whether a
    /// permission was written (`true`), taken back (`false`) or left as it was.
    pub(crate) fn change_contact(
        person: &mut Person,
        new: &ChangePerson,
        now: u64,
    ) -> Result<Option<bool>, No> {
        if let Some(words) = &new.phone {
            person.phone = phone_of(words)?;
        }
        if let Some(words) = &new.email {
            person.email = email_of(words)?;
        }
        match (consent(new.agreed.as_ref(), now)?, new.not_agreed) {
            (Some(_), true) => Err(No::not_accepted([
                "Either they agreed or they did not. Choose one.",
                "Mereka setuju atau tidak. Pilih salah satu.",
            ])),
            (Some(agreed), false) => {
                person.agreed = Some(agreed);
                Ok(Some(true))
            }
            (None, true) => Ok(person.agreed.take().map(|_| false)),
            (None, false) => Ok(None),
        }
    }

    /// "They all agreed": for the named people who have no permission yet.
    pub fn agree_all(&mut self, said: &AgreeAll, now: u64) -> Result<Both, No> {
        self.must_be_set_up()?;
        let agreed = agreement(said.how, said.words.as_deref(), now)?;
        // Every name first: all of it or none.
        if said.aliases.iter().any(|a| self.person(a).is_none()) {
            return Err(No::not_here());
        }
        let mut written = Vec::new();
        for person in &mut self.state.people {
            if person.agreed.is_none() && said.aliases.contains(&person.alias) {
                person.agreed = Some(agreed.clone());
                written.push(person.alias.clone());
            }
        }
        for alias in &written {
            self.permission_receipt(alias, true, now)?;
        }
        let n = written.len();
        Ok(Both {
            en: format!("Written down for {n}."),
            id: format!("Dicatat untuk {n} orang."),
        })
    }
}
