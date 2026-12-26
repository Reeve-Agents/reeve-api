//! T-DP-755 (BP-5.8.1.2): the payout is the judge. What the lines of a payout come to is compared with
//! what the file says was paid out, to the rupiah. What does not add up is a line of its own,
//! [`Kind::Difference`] or [`Kind::DifferenceMore`], so that the book always comes to the money that
//! came, and the difference can be opened down to its cells. Nothing is rounded away.

use super::line::{Kind, Line, Origin, Way};
use super::lines::{Fault, Form, Named, Paid, Read};

/// The rule by its name, as the owner finds it behind the figure.
pub const ROW: &str = "payout_check";
/// The same for the payout as a whole: its total against every line of the file that was paid out.
pub const WHOLE: &str = "payout_total";

/// What the rows of a file became.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Made {
    pub lines: Vec<Line>,
    /// Rows in which there was no money.
    pub without_money: u32,
    /// How many differences were written down.
    pub differences: u32,
}

/// What these lines come to: in less out.
pub fn comes_to<'a>(lines: impl IntoIterator<Item = &'a Line>) -> i64 {
    let one = |l: &Line| {
        let n = l.amount as i64;
        if l.kind.way() == Way::In {
            n
        } else {
            -n
        }
    };
    lines.into_iter().map(one).sum()
}

fn cell_of(l: &Line) -> &str {
    match &l.origin {
        Origin::Cell(at) => at,
        Origin::Rule { cells, .. } => cells.first().map_or("", String::as_str),
    }
}

/// The line for what is missing or too much. `None`: equal to the rupiah.
fn difference(rule: &str, lines: &[&Line], paid: &Paid, cells: Vec<String>) -> Option<Line> {
    let off = paid.amount - comes_to(lines.iter().copied());
    let kind = match off {
        0 => return None,
        n if n < 0 => Kind::Difference,
        _ => Kind::DifferenceMore,
    };
    Some(Line {
        kind,
        amount: off.unsigned_abs(),
        day: paid.day,
        paid_out: Some(paid.day),
        order: paid.order.clone(),
        sum: paid.sum.clone(),
        thing: None,
        name: None,
        pieces: None,
        place: paid.place.clone(),
        origin: Origin::Rule {
            name: rule.into(),
            cells,
        },
    })
}

/// All rows of a file, or the first fault. A row that says what was paid out for it is judged by it.
pub fn made(form: &Form, rows: &[Vec<Named>]) -> Result<Made, Fault> {
    let mut out = Made::default();
    for row in rows {
        let Read { lines, paid } = form.row(row)?;
        out.without_money += u32::from(lines.is_empty() && paid.is_none());
        if let Some(paid) = paid {
            let of: Vec<&Line> = lines.iter().collect();
            let mut cells: Vec<String> = of.iter().map(|l| cell_of(l).to_string()).collect();
            cells.push(paid.at.clone());
            if let Some(off) = difference(ROW, &of, &paid, cells) {
                out.differences += 1;
                out.lines.extend(lines);
                out.lines.push(off);
                continue;
            }
        }
        out.lines.extend(lines);
    }
    Ok(out)
}

/// The total of a payout against every line that was paid out on its day, or against all that were
/// paid out when `whole_file`. The cells of the difference are the total, and the first and the last
/// line that went into it: the lines between them are in the file in this order.
pub fn against_total(made: &mut Made, total: &Paid, whole_file: bool) {
    let inside = |l: &&Line| match l.paid_out {
        Some(day) => whole_file || day == total.day,
        None => false,
    };
    let of: Vec<&Line> = made.lines.iter().filter(inside).collect();
    let ends = of.first().into_iter().chain(of.last());
    let mut cells: Vec<String> = ends.map(|l| cell_of(l).to_string()).collect();
    cells.dedup();
    cells.insert(0, total.at.clone());
    if let Some(off) = difference(WHOLE, &of, total, cells) {
        made.differences += 1;
        made.lines.push(off);
    }
}
