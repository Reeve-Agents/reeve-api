//! Who a message may reach (T-PL-966, T-CN-956). The same number or email on two entries is one
//! person for STOP. The first message to a new address names the business and says how to stop.
//! What a card shows about each person comes from here too.

use crate::address::shown;
use crate::api::{Reach, Tongue};
use crate::core::Core;
use crate::plan::Person;
use crate::words::pick;
use reeve_verify::Lang;

/// The number and the email of an entry, and the ones it had while its STOP stood.
fn addresses(p: &Person) -> impl Iterator<Item = &String> {
    p.phone.iter().chain(&p.email).chain(&p.was)
}

impl Core {
    fn entries(&self) -> impl Iterator<Item = &Person> {
        self.state.people.iter().chain(&self.state.gone)
    }

    /// Every entry that is the same person as this one: itself, and whoever has one of its
    /// addresses, also off the list.
    pub(crate) fn same_person(&self, alias: &str) -> Vec<String> {
        let mine: Vec<&String> = self
            .entries()
            .filter(|p| p.alias == alias)
            .flat_map(addresses)
            .collect();
        let others = self
            .entries()
            .filter(|p| p.alias != alias && addresses(p).any(|a| mine.contains(&a)))
            .map(|p| p.alias.clone());
        std::iter::once(alias.to_string()).chain(others).collect()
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

    /// What a card shows about each person it is about. A post and a note to the owner have none.
    pub(crate) fn reach<'a>(
        &self,
        aliases: impl IntoIterator<Item = &'a String>,
        t: Tongue,
    ) -> Vec<Reach> {
        aliases
            .into_iter()
            .filter_map(|alias| self.person(alias))
            .map(|p| {
                let address = p.phone.as_deref().map(shown).or_else(|| p.email.clone());
                let agreed = p.agreed.is_some();
                let text = match (&address, agreed) {
                    (Some(address), true) => address.clone(),
                    (None, true) => pick(t, "No number yet.", "Belum ada nomor.").into(),
                    (_, false) => {
                        let why = pick(
                            t,
                            "Gets nothing yet: no permission written down.",
                            "Belum dikirimi: belum ada persetujuan tercatat.",
                        );
                        match &address {
                            Some(address) => format!("{address}. {why}"),
                            None => why.into(),
                        }
                    }
                };
                Reach {
                    alias: p.alias.clone(),
                    name: p.name.clone(),
                    address,
                    agreed,
                    text,
                }
            })
            .collect()
    }
}
