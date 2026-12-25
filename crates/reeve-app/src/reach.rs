//! Who a message may reach (T-PL-966, T-CN-956). The same number or email on two entries is one
//! person for STOP. The first message to a new address names the business and says how to stop.
//! What a card shows about each person comes from here too.

use crate::address::shown;
use crate::api::{Reach, Tongue, Way};
use crate::core::Core;
use crate::parts::{OWNER, PAGE};
use crate::plan::{Both, Person};
use crate::reopen::REPLY;
use crate::say::run_question;
use crate::trust::Who;
use crate::words::pick;
use reeve_verify::Lang;
use std::collections::BTreeSet;

/// The number and the email of an entry, and the ones it had while its STOP stood, each as the
/// code that is kept of an address (T-PL-969). A person who was erased has only the codes.
fn addresses<'a>(key: &'a str, p: &'a Person) -> impl Iterator<Item = String> + 'a {
    let plain = p.phone.iter().chain(&p.email).chain(&p.was);
    let coded = plain.map(move |a| crate::erase::key_of(key, a));
    coded.chain(p.keys.iter().cloned())
}

impl Core {
    fn entries(&self) -> impl Iterator<Item = &Person> {
        self.state.people.iter().chain(&self.state.gone)
    }

    /// Every entry, also off the list, with the codes of its addresses.
    pub(crate) fn addresses_of_all(&self) -> Vec<(&str, Vec<String>)> {
        let key = self.state.chat_key.as_str();
        let all = self.entries();
        all.map(|p| (p.alias.as_str(), addresses(key, p).collect()))
            .collect()
    }

    /// Every entry that is the same person as this one: itself first, and whoever has one of its
    /// addresses, or one of theirs, and so on, also off the list. An email may join two entries
    /// and a number the next two: a STOP goes all the way (T-VF-956).
    pub(crate) fn same_person(&self, alias: &str) -> Vec<String> {
        let mut same = vec![alias.to_string()];
        let key = self.state.chat_key.as_str();
        let mut known: BTreeSet<String> = BTreeSet::new();
        let mut next = 0;
        while let Some(one) = same.get(next).cloned() {
            next += 1;
            known.extend(
                self.entries()
                    .filter(|p| p.alias == one)
                    .flat_map(|p| addresses(key, p)),
            );
            for p in self.entries() {
                if !same.contains(&p.alias) && addresses(key, p).any(|a| known.contains(&a)) {
                    same.push(p.alias.clone());
                }
            }
        }
        same
    }

    /// Words from the same number or address may mean stop, and the owner has not said yet.
    pub(crate) fn may_have_stopped_elsewhere(&self, alias: &str) -> bool {
        let same = self.same_person(alias);
        same.iter()
            .skip(1)
            .any(|other| self.may_have_stopped(other))
    }

    /// Another entry on the list with the same number or address, said so that the owner knows
    /// that one STOP stops both.
    pub(crate) fn shared_text(&self, alias: &str, t: Tongue) -> Option<String> {
        let same = self.same_person(alias);
        let names: Vec<&str> = same
            .iter()
            .skip(1)
            .filter_map(|a| self.person(a))
            .map(|p| p.name.as_str())
            .collect();
        if names.is_empty() {
            return None;
        }
        let names = names.join(", ");
        Some(match t {
            Tongue::En => format!("Same number or email as {names}: one STOP stops all of them."),
            Tongue::Id => {
                format!("Nomor atau email sama dengan {names}: satu STOP menghentikan semuanya.")
            }
        })
    }

    /// The words the first message to a new address carries too, in the language of the business.
    pub(crate) fn first_words(&self, language: Lang) -> Option<String> {
        let business = &self.state.setup.as_ref()?.business_name;
        Some(match language {
            Lang::English => {
                format!("This is {business}. Reply STOP if you do not want more messages.")
            }
            Lang::Indonesian => {
                format!("Ini dari {business}. Balas STOP kalau tidak mau dikirimi lagi.")
            }
        })
    }

    /// The words of the first text to an email address. Reeve cannot read a reply by email yet, so
    /// they do not say "STOP": they say what is true, and the owner takes the permission back.
    pub(crate) fn first_words_on(&self, language: Lang, way: Way) -> Option<String> {
        if way == Way::Chat {
            return self.first_words(language);
        }
        let business = &self.state.setup.as_ref()?.business_name;
        Some(match language {
            Lang::English => {
                format!("This is {business}. Let us know if you do not want more messages.")
            }
            Lang::Indonesian => {
                format!("Ini dari {business}. Kabari kami kalau tidak mau dikirimi lagi.")
            }
        })
    }

    /// Nothing was ever sent to this address of this person, by this way, with the words that say
    /// how to stop.
    pub(crate) fn new_address_on(&self, alias: &str, way: Way) -> bool {
        self.person(alias).is_some_and(|p| {
            let address = match way {
                Way::Chat => p.phone.as_ref(),
                Way::Email => p.email.as_ref(),
            };
            address.is_some_and(|a| !self.state.greeted.contains(a))
        })
    }

    /// The words under a text about money, when this way to this person never got them.
    pub(crate) fn stop_words_on(&self, alias: &str, way: Way) -> Option<String> {
        if !self.new_address_on(alias, way) {
            return None;
        }
        self.first_words_on(crate::words::lang(self.language()), way)
    }

    /// The text without the words about STOP under it, if it has them: the owner's own words are
    /// theirs, and the words are put under them by Reeve.
    pub(crate) fn without_stop_words(&self, text: &str) -> String {
        let mut text = text.trim_end().to_string();
        for language in [Lang::English, Lang::Indonesian] {
            for way in [Way::Chat, Way::Email] {
                let Some(words) = self.first_words_on(language, way) else {
                    continue;
                };
                if let Some(rest) = text.strip_suffix(words.as_str()) {
                    text = rest.trim_end().to_string();
                }
            }
        }
        text
    }

    /// Nothing was ever sent to this address with the words that say how to stop.
    pub(crate) fn new_address(&self, alias: &str) -> bool {
        self.person(alias).is_some_and(|p| {
            let mut all = p.phone.iter().chain(&p.email).peekable();
            all.peek().is_some() && all.all(|a| !self.state.greeted.contains(a))
        })
    }

    /// The text of a message as it goes to this person.
    pub(crate) fn as_it_goes(&self, alias: &str, text: &str, language: Lang) -> String {
        match self.first_words(language) {
            Some(words) if self.new_address(alias) => format!("{text}\n{words}"),
            _ => text.into(),
        }
    }

    /// The text with the line about STOP under it, as the first message to an address goes. For
    /// measuring what a link carries.
    pub(crate) fn with_stop_line(&self, text: &str, language: Lang) -> String {
        match self.first_words(language) {
            Some(words) => format!("{text}\n{words}"),
            None => text.into(),
        }
    }

    /// A message with those words left: the address is not new any more.
    pub(crate) fn greet(&mut self, alias: &str, text: &str) {
        let said = [Lang::English, Lang::Indonesian]
            .into_iter()
            .filter_map(|l| self.first_words(l))
            .any(|words| text.ends_with(&words));
        if !said {
            return;
        }
        let all = self.person(alias).into_iter();
        let all: Vec<String> = all
            .flat_map(|p| p.phone.iter().chain(&p.email))
            .cloned()
            .collect();
        self.state.greeted.extend(all);
    }

    /// A text that went by this way has those words: that address is not new any more.
    pub(crate) fn greet_on(&mut self, alias: &str, text: &str, way: Way) {
        let said = [Lang::English, Lang::Indonesian]
            .into_iter()
            .filter_map(|l| self.first_words_on(l, way))
            .any(|words| text.ends_with(&words));
        if !said {
            return;
        }
        let address = self.person(alias).and_then(|p| match way {
            Way::Chat => p.phone.clone(),
            Way::Email => p.email.clone(),
        });
        self.state.greeted.extend(address);
    }

    /// Whether a message of this run would reach them as things stand: nothing goes to somebody
    /// who wrote STOP, and what Reeve starts needs a permission. An answer to somebody who wrote,
    /// theirs or Reeve's, needs none. The same rules as before it leaves (`leaving.rs`).
    pub(crate) fn would_get(&self, run: &str, workflow: &str, alias: &str, now: u64) -> bool {
        if alias == PAGE || alias == OWNER {
            return true;
        }
        if self.has_stopped(alias, now) || self.may_have_stopped_elsewhere(alias) {
            return false;
        }
        let answer =
            run.starts_with(REPLY) || matches!(Who::of_workflow(workflow), Who::Answers(_));
        answer || self.person(alias).is_some_and(|p| p.agreed.is_some())
    }

    /// What a card shows about each person it is about, for a run of this automation. A post and a
    /// note to the owner have none.
    pub(crate) fn reach<'a>(
        &self,
        aliases: impl IntoIterator<Item = &'a String>,
        run: &str,
        workflow: &str,
        t: Tongue,
    ) -> Vec<Reach> {
        let now = self.now().unwrap_or_default();
        aliases
            .into_iter()
            .filter_map(|alias| self.person(alias))
            .map(|p| {
                let address = p.phone.as_deref().map(shown).or_else(|| p.email.clone());
                let agreed = p.agreed.is_some();
                let gets = self.would_get(run, workflow, &p.alias, now);
                let why = if gets {
                    None
                } else if self.has_stopped(&p.alias, now) {
                    Some(pick(
                        t,
                        "Gets nothing: they wrote STOP.",
                        "Tidak dikirimi: mereka menulis STOP.",
                    ))
                } else if self.may_have_stopped_elsewhere(&p.alias) {
                    Some(pick(
                        t,
                        "Gets nothing for now: words from the same number or email may mean stop.",
                        "Belum dikirimi: kata-kata dari nomor atau email yang sama mungkin berarti berhenti.",
                    ))
                } else {
                    Some(pick(
                        t,
                        "Gets nothing yet: no permission written down.",
                        "Belum dikirimi: belum ada persetujuan tercatat.",
                    ))
                };
                let text = match (&address, why) {
                    (Some(address), Some(why)) => format!("{address}. {why}"),
                    (None, Some(why)) => why.into(),
                    (Some(address), None) => address.clone(),
                    (None, None) => pick(t, "No number yet.", "Belum ada nomor.").into(),
                };
                Reach {
                    alias: p.alias.clone(),
                    name: p.name.clone(),
                    address,
                    agreed,
                    gets,
                    text,
                }
            })
            .collect()
    }
}

/// Who of one card can get it. A card counts and promises only those.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Count {
    pub gets: usize,
    pub all: usize,
    /// Everyone left out is left out for want of a permission, not for a STOP.
    pub only_permission: bool,
    by_hand: bool,
}

impl Count {
    pub(crate) fn of(reach: &[Reach], all: usize, by_hand: bool) -> Count {
        let out = reach.iter().filter(|r| !r.gets);
        Count {
            gets: all - out.clone().count().min(all),
            all,
            only_permission: out.into_iter().all(|r| !r.agreed),
            by_hand,
        }
    }

    fn out(self) -> usize {
        self.all - self.gets
    }

    pub(crate) fn question(self, first: &str) -> Both {
        let (n, only) = (self.out(), self.only_permission);
        if n == 0 {
            return run_question(first, self.all, self.by_hand);
        }
        if self.gets == 0 {
            return if only {
                Both::new(
                    "Nobody here has agreed to messages yet",
                    "Belum ada yang setuju menerima pesan di sini",
                )
            } else if self.by_hand {
                Both::new(
                    "No message on this card can be prepared",
                    "Tidak ada pesan di kartu ini yang bisa disiapkan",
                )
            } else {
                Both::new(
                    "Nothing on this card can be sent",
                    "Tidak ada yang bisa dikirim dari kartu ini",
                )
            };
        }
        let q = run_question(first, self.gets, self.by_hand);
        let (en, id) = match (only, n) {
            (true, 1) => (
                "1 person has not agreed yet.".into(),
                "1 orang belum setuju.".into(),
            ),
            (true, n) => (
                format!("{n} people have not agreed yet."),
                format!("{n} orang belum setuju."),
            ),
            (false, n) if self.by_hand => (
                format!("{n} will have no message."),
                format!("{n} orang tidak disiapkan pesannya."),
            ),
            (false, n) => (
                format!("{n} will get nothing."),
                format!("{n} orang tidak dikirimi."),
            ),
        };
        Both {
            en: format!("{} {en}", q.en),
            id: format!("{} {id}", q.id),
        }
    }

    /// What happens after a yes, when not everyone gets it. `night`: what the night already says.
    pub(crate) fn impact(self, night: Option<String>, t: Tongue) -> String {
        if self.by_hand && self.gets == 0 {
            return pick(
                t,
                "No message is prepared.",
                "Tidak ada pesan yang disiapkan.",
            )
            .into();
        }
        if self.gets == 0 {
            return pick(t, "Nothing is sent.", "Tidak ada yang dikirim.").into();
        }
        let (gets, out) = (self.gets, self.out());
        if self.by_hand && night.is_none() {
            return match t {
                Tongue::En => format!("Ten minutes after your yes this exact text is ready for you to send, for {gets}."),
                Tongue::Id => format!("Sepuluh menit setelah Anda setuju, teks ini siap untuk Anda kirim ke {gets} orang."),
            };
        }
        match (night, t) {
            (Some(night), Tongue::En) => format!("{night} Not to the {out} left out above."),
            (Some(night), Tongue::Id) => format!("{night} Tidak untuk {out} orang yang dilewati."),
            (None, Tongue::En) if gets == 1 => {
                "1 person gets exactly this text ten minutes after your yes.".into()
            }
            (None, Tongue::En) => {
                format!("{gets} people get exactly this text ten minutes after your yes.")
            }
            (None, Tongue::Id) => {
                format!("{gets} orang menerima persis teks ini sepuluh menit setelah Anda setuju.")
            }
        }
    }
}

/// For an approval: how many of the people in it have no permission yet, in one sentence.
pub(crate) fn not_agreed_words(without: usize, all: usize) -> Option<Both> {
    match without {
        0 => None,
        n if n == all => Some(Both::new(
            "Nobody on this list has agreed yet, so nothing reaches anyone until you write it down.",
            "Belum ada yang setuju di daftar ini, jadi tidak ada yang menerima pesan sampai Anda mencatatnya.",
        )),
        1 => Some(Both::new(
            "1 person has not agreed yet and gets nothing until you write it down.",
            "1 orang belum setuju dan tidak menerima apa pun sampai Anda mencatatnya.",
        )),
        n => Some(Both {
            en: format!("{n} people have not agreed yet and get nothing until you write it down."),
            id: format!("{n} orang belum setuju dan tidak menerima apa pun sampai Anda mencatatnya."),
        }),
    }
}
