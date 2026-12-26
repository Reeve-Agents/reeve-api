//! T-PL-755: the book. One form for the money of a shop, a service, a trip, content and rent
//! (`docs/06-design/engine/book-and-trials.md`).
//!
//! | Part | Does |
//! |---|---|
//! | [`line`] | What a money line is, the file one import is kept in, and what may not be in it |
//! | [`buyers`] | Takes out what is about a buyer, and tells a wrong column from a good file |
//! | [`lines`] | Turns the named rows of a file into money lines, as the card of the form says |
//! | [`payout`] | Compares them with what was paid out, to the rupiah |
//! | [`count`] | Which lines count when several files tell about the same rows |
//! | [`shares`] | Shares the money of an order out to the things that were in it |
//! | [`costs`] | What a thing costs the owner, since when, and what to ask next |
//! | [`ads`] | What was spent on ads in a month, and when a figure is "before ads" |
//! | [`earned`] | What is left of the sales of a month, how sure that is, and every line behind it |
//! | [`shop_file`] | Reads the file of a place as its card says: headings found, buyers cut, new columns named |
//! | [`ad_report`] | The report of the ads of a place: what was spent, for which place and period |
//! | [`plain_sheet`] | A file that fits no card: the owner chooses the columns, the rest is cut |
//! | [`once`] | Which source is in a sum when an order file, a payout and the bank tell about the same money |
//!
//! **The fact that makes it safe:** a file of an import holds everything that was read, also what an
//! earlier import holds. What counts is decided when the book is read, from the imports that are
//! there. So the book depends on nothing but these imports: an overlapping period adds nothing, and
//! an import that is taken out leaves the book as if it had never been read.
//!
//! No clock, no disk, no network. Keeping the files is `reeve_app::book_store`.

pub mod ads;
pub mod ad_report;
pub mod buyers;
pub mod costs;
pub mod count;
pub mod earned;
pub mod line;
pub mod lines;
pub mod once;
pub mod payout;
pub mod plain_sheet;
pub mod shares;
pub mod shop_file;
