//! The lists with a number for each row (T-PL-958): what is in stock, and the pay of the people who
//! work here. The owner writes them; Reeve counts nothing by itself.

use crate::api::{AddRow, ChangeRow, Field, ListRow, Lists, NumberList, Tongue};
use crate::core::Core;
use crate::owner::{plain_line, MAX_AMOUNT, MAX_NAME};
use crate::parts::{ListId, What, When, LISTS};
use crate::plan::{Both, Plan, Row};
use crate::state::No;
use crate::words::{both, lang, pick};
use reeve_control::cost_card::rupiah;
use reeve_verify::figures::{figures_in, Kind};

const MAX_ROWS: usize = 200;
/// People in one pay month (INC-5 plan, "Limits").
const MAX_PAID: usize = 60;
const MAX_UNIT: usize = 12;

impl ListId {
    /// From the address of a call.
    pub fn of(word: &str) -> Option<ListId> {
        LISTS.into_iter().find(|l| l.word() == word)
    }

    pub fn word(self) -> &'static str {
        match self {
            ListId::Stock => "stock",
            ListId::Pay => "pay",
        }
    }

    pub fn name(self, t: Tongue) -> &'static str {
        match self {
            ListId::Stock => pick(t, "Stock", "Stok"),
            ListId::Pay => pick(t, "Pay", "Gaji"),
        }
    }
}

/// The rows this plan looks at. `None` when it looks at no list.
pub(crate) fn watched(plan: &Plan) -> Option<&crate::parts::Rows> {
    match (&plan.parts.when, &plan.parts.what) {
        (When::Low { rows }, _) | (_, What::Draft { rows, .. }) => Some(rows),
        _ => None,
    }
}

impl Core {
    pub(crate) fn rows(&self, list: ListId) -> &Vec<Row> {
        match list {
            ListId::Stock => &self.state.lists.stock,
            ListId::Pay => &self.state.lists.pay,
        }
    }

    fn rows_mut(&mut self, list: ListId) -> &mut Vec<Row> {
        match list {
            ListId::Stock => &mut self.state.lists.stock,
            ListId::Pay => &mut self.state.lists.pay,
        }
    }

    pub fn lists_view(&self, t: Tongue) -> Lists {
        let of = |list: ListId| {
            let rows = self.rows(list);
            let money = list == ListId::Pay;
            NumberList {
                id: list,
                name: list.name(t).into(),
                number_label: match list {
                    ListId::Stock => pick(t, "How many there are", "Jumlah yang ada"),
                    ListId::Pay => pick(t, "Pay for a month", "Gaji sebulan"),
                }
                .into(),
                has_limit: !money,
                rows: rows
                    .iter()
                    .map(|r| ListRow {
                        id: r.id.clone(),
                        name: r.name.clone(),
                        number: r.number,
                        number_text: if money {
                            rupiah(r.number, lang(t))
                        } else {
                            r.number_text()
                        },
                        unit: r.unit.clone(),
                        limit: r.limit,
                        limit_text: r.limit_text(),
                        low: r.low(),
                    })
                    .collect(),
                total_text: money.then(|| rupiah(rows.iter().map(|r| r.number).sum(), lang(t))),
            }
        };
        Lists {
            revision: self.state.revision,
            lists: LISTS.map(of).to_vec(),
        }
    }

    /// The row as it may stand in a list and in a text.
    fn check_row(&self, list: ListId, row: &mut Row) -> Result<(), No> {
        let name = plain_line(&row.name, MAX_NAME).ok_or_else(|| {
            No::not_accepted([
                "A name has 1 to 60 letters.",
                "Nama terdiri dari 1 sampai 60 huruf.",
            ])
            .at(Field::Name)
        })?;
        row.name = match list {
            ListId::Stock => name,
            // A person, so the name may not be a word of Reeve's own receipts.
            ListId::Pay => self.check_name(&name)?,
        };
        if let Some(unit) = &row.unit {
            row.unit = match plain_line(unit, MAX_UNIT) {
                Some(unit) => Some(unit),
                None if unit.trim().is_empty() => None,
                None => {
                    return Err(No::not_accepted([
                        "A unit is a short word, such as kg or pcs.",
                        "Satuan adalah kata pendek, misalnya kg atau pcs.",
                    ])
                    .at(Field::Unit))
                }
            };
        }
        if list == ListId::Pay && (row.unit.is_some() || row.limit.is_some()) {
            return Err(No::not_accepted([
                "This list has amounts only, no unit and no limit.",
                "Daftar ini hanya memuat jumlah uang, tanpa satuan dan batas.",
            ]));
        }
        let least = u64::from(list == ListId::Pay);
        let number_fits = (least..=MAX_AMOUNT).contains(&row.number);
        if !number_fits || row.limit.is_some_and(|l| l > MAX_AMOUNT) {
            return Err(No::not_accepted([
                "Write a whole number without marks.",
                "Tulis angka bulat tanpa tanda baca.",
            ])
            .at(if number_fits {
                Field::Limit
            } else {
                Field::Number
            }));
        }
        // A text may not name an amount of money that Reeve does not know.
        let shown = match list {
            ListId::Stock => {
                let limit = row.limit_text().unwrap_or_default();
                format!("{}: {} ({limit})", row.name, row.number_text())
            }
            ListId::Pay => row.name.clone(),
        };
        // An amount in any spelling, a percent or a sum in another currency; a plain number is a number.
        if figures_in(&shown)
            .iter()
            .any(|f| !matches!(f.kind, Kind::Number | Kind::Account | Kind::Link))
        {
            return Err(No::not_accepted([
                "Reeve would read this as an amount of money. Please use another name or unit.",
                "Reeve akan membacanya sebagai jumlah uang. Mohon pakai nama atau satuan lain.",
            ])
            .at(Field::Name));
        }
        Ok(())
    }

    pub fn add_row(&mut self, list: ListId, new: &AddRow) -> Result<(Both, String), No> {
        self.must_be_set_up()?;
        let rows = self.rows(list).len();
        if list == ListId::Pay && rows >= MAX_PAID {
            return Err(No::not_accepted([
                "The pay list is full: Reeve works out the pay of at most 60 people.",
                "Daftar gaji penuh: Reeve menghitung gaji paling banyak 60 orang.",
            ]));
        }
        if rows >= MAX_ROWS {
            return Err(No::not_accepted([
                "The list is full: it holds 200 rows.",
                "Daftar penuh: daftar ini memuat 200 baris.",
            ]));
        }
        let mut row = Row {
            id: String::new(),
            name: new.name.clone(),
            number: new.number,
            unit: new.unit.clone(),
            limit: None,
            shortages: 0,
        };
        row.set(new.number, new.limit);
        self.check_row(list, &mut row)?;
        let given = match list {
            ListId::Stock => &mut self.state.lists.stock_ids,
            ListId::Pay => &mut self.state.lists.pay_ids,
        };
        *given += 1;
        row.id = format!("{}-{given}", list.word());
        let (id, name, low) = (row.id.clone(), row.name.clone(), row.low());
        self.rows_mut(list).push(row);
        self.remember_names();
        let more = if low {
            [
                " It is already at its limit.",
                " Jumlahnya sudah di batasnya.",
            ]
        } else {
            ["", ""]
        };
        let stays = self.pay_list_stays(list);
        let message = Both {
            en: format!("{name} is on the list.{}{}", more[0], stays.en),
            id: format!("{name} masuk daftar.{}{}", more[1], stays.id),
        };
        Ok((message, id))
    }

    /// After a change of the pay list: an approved month stays as it was.
    fn pay_list_stays(&self, list: ListId) -> Both {
        match list {
            ListId::Pay => self.approved_stays().unwrap_or_else(|| Both::new("", "")),
            ListId::Stock => Both::new("", ""),
        }
    }

    fn remember_names(&mut self) {
        let names: Vec<String> = self
            .state
            .lists
            .pay
            .iter()
            .map(|r| r.name.clone())
            .collect();
        self.state.lists.names.extend(names);
        self.know_names();
    }

    pub fn change_row(
        &mut self,
        list: ListId,
        id: &str,
        new: &ChangeRow,
        now: u64,
    ) -> Result<(Both, String), No> {
        let rows = self.rows(list);
        let n = rows.iter().position(|r| r.id == id);
        let n = n.ok_or_else(No::not_here)?;
        let mut row = rows[n].clone();
        let message = if new.remove {
            self.rows_mut(list).remove(n);
            self.off_the_list(list, &row)
        } else {
            row.name = new.name.clone().unwrap_or(row.name);
            row.unit = new.unit.clone().or(row.unit);
            row.set(new.number.unwrap_or(row.number), new.limit.or(row.limit));
            self.check_row(list, &mut row)?;
            let low = row.low();
            self.rows_mut(list)[n] = row;
            self.remember_names();
            if low {
                Both::new(
                    "Changed. It is at its limit.",
                    "Diubah. Jumlahnya di batasnya.",
                )
            } else {
                Both::new("Changed.", "Diubah.")
            }
        };
        self.close_old_notes(now)?;
        let stays = self.pay_list_stays(list);
        let message = Both {
            en: format!("{}{}", message.en, stays.en),
            id: format!("{}{}", message.id, stays.id),
        };
        Ok((message, id.to_string()))
    }

    /// Says so when an automation has nothing left to look at.
    fn off_the_list(&self, list: ListId, row: &Row) -> Both {
        let blind = self.state.automations.iter().find_map(|a| {
            let plan = a.runs()?.plan()?;
            let rows = watched(&plan).filter(|w| w.list == list && w.has(&row.id))?;
            let left = self.rows(list).iter().any(|r| rows.has(&r.id));
            (!left).then_some(plan.parts.name)
        });
        both(|t| {
            let off = format!(
                "{} {}",
                row.name,
                pick(t, "is off the list.", "dihapus dari daftar.")
            );
            match &blind {
                Some(name) => format!(
                    "{off} {} {}",
                    name.get(lang(t)),
                    pick(
                        t,
                        "has nothing left to look at.",
                        "tidak punya apa pun lagi untuk dilihat."
                    )
                ),
                None => off,
            }
        })
    }
}
