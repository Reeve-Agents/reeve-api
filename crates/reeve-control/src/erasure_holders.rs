//! T-DP-945: the parts of Reeve that erase a customer's data (see [`crate::erasure`]).

use crate::booking_slot::BookingBook;
use crate::customer_record::CustomerBook;
use crate::erasure::{Holder, NotErased};
use crate::form_booking::FormBooking;
use crate::order_record::OrderBook;
use crate::outbox::{ItemStatus, Outbox};
use crate::outbox_gate::{Answer, AskDesk};
use crate::owner_email::OwnerEmailConnector;
use crate::request_card::RequestCards;
use crate::stock_rules::{OrderState, StockBook};
use crate::stop_question::StopDesk;
use crate::whatsapp_cloud::WhatsAppCloudConnector;
use reeve_connectors::http_wire::HttpTransport;
use reeve_connectors::smtp_wire::SmtpTransport;
use reeve_connectors::vault::SecretVault;
use reeve_receipts::{Ledger, PiiScanner, Store};
use reeve_verify::Lang;

/// Name, phone, email and notes, on this record and every record merged with it.
pub struct Customers<'a>(pub &'a mut CustomerBook);

impl<S: Store> Holder<S> for Customers<'_> {
    fn code(&self) -> &'static str {
        "customers"
    }
    fn also(&self, alias: &str) -> Vec<String> {
        self.0.merged_with(alias).into_iter().collect()
    }
    fn removes(&self, lang: Lang) -> &'static str {
        match lang {
            Lang::English => "name, phone, email and notes",
            Lang::Indonesian => "nama, telepon, email dan catatan",
        }
    }
    fn erase(
        &mut self,
        alias: &str,
        _: &mut Ledger<S>,
        _: &PiiScanner,
        _: u64,
    ) -> Result<(), NotErased> {
        self.0.erase_customer(alias);
        Ok(())
    }
    fn holds(&self, alias: &str) -> bool {
        self.0.holds_customer(alias)
    }
}

/// The booking form's own customer records and what it remembers about who asked.
pub struct Forms<'a>(pub &'a mut FormBooking);

impl<S: Store> Holder<S> for Forms<'_> {
    fn code(&self) -> &'static str {
        "booking_form"
    }
    fn also(&self, alias: &str) -> Vec<String> {
        self.0.merged_with(alias).into_iter().collect()
    }
    fn removes(&self, lang: Lang) -> &'static str {
        match lang {
            Lang::English => "booking form details",
            Lang::Indonesian => "isian formulir jadwal",
        }
    }
    fn erase(
        &mut self,
        alias: &str,
        _: &mut Ledger<S>,
        _: &PiiScanner,
        _: u64,
    ) -> Result<(), NotErased> {
        self.0.erase_customer(alias);
        Ok(())
    }
    fn holds(&self, alias: &str) -> bool {
        self.0.holds_customer(alias)
    }
}

/// Delivery addresses and order notes. Items and totals stay.
pub struct Orders<'a> {
    pub book: &'a mut OrderBook,
    pub stock: &'a StockBook,
}

impl<S: Store> Holder<S> for Orders<'_> {
    fn code(&self) -> &'static str {
        "orders"
    }
    fn removes(&self, lang: Lang) -> &'static str {
        match lang {
            Lang::English => "delivery address and order notes",
            Lang::Indonesian => "alamat kirim dan catatan pesanan",
        }
    }
    /// An order is finished once its goods left or it was cancelled.
    fn open_business(&self, alias: &str, _: u64) -> bool {
        self.book.order_ids_of(alias).iter().any(|id| {
            !matches!(
                self.stock.state(id),
                Some(OrderState::Shipped | OrderState::Cancelled)
            )
        })
    }
    fn erase(
        &mut self,
        alias: &str,
        _: &mut Ledger<S>,
        _: &PiiScanner,
        _: u64,
    ) -> Result<(), NotErased> {
        self.book.erase_customer(alias);
        Ok(())
    }
    fn holds(&self, alias: &str) -> bool {
        self.book.holds_customer(alias)
    }
}

/// Bookings keep only the pseudonym, so there is nothing to remove: they can only make it wait.
pub struct Bookings<'a>(pub &'a BookingBook);

impl<S: Store> Holder<S> for Bookings<'_> {
    fn code(&self) -> &'static str {
        "bookings"
    }
    fn removes(&self, lang: Lang) -> &'static str {
        match lang {
            Lang::English => "nothing from past bookings",
            Lang::Indonesian => "tidak ada dari jadwal lama",
        }
    }
    fn open_business(&self, alias: &str, now: u64) -> bool {
        self.0.has_upcoming(alias, now)
    }
    fn erase(
        &mut self,
        _: &str,
        _: &mut Ledger<S>,
        _: &PiiScanner,
        _: u64,
    ) -> Result<(), NotErased> {
        Ok(())
    }
    fn holds(&self, _: &str) -> bool {
        false
    }
}

/// Messages to this customer: waiting ones are cancelled, and the text of all of them is removed.
pub struct Messages<'a> {
    pub outbox: &'a mut Outbox,
    pub ask: &'a mut AskDesk,
}

impl<S: Store> Holder<S> for Messages<'_> {
    fn code(&self) -> &'static str {
        "messages"
    }
    fn removes(&self, lang: Lang) -> &'static str {
        match lang {
            Lang::English => "message texts (waiting ones are cancelled)",
            Lang::Indonesian => "isi pesan (yang menunggu dibatalkan)",
        }
    }
    fn erase(
        &mut self,
        alias: &str,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: u64,
    ) -> Result<(), NotErased> {
        let cards: Vec<_> = self
            .ask
            .pending()
            .iter()
            .filter(|p| p.parts.tenant_alias == alias)
            .map(|p| p.key.clone())
            .collect();
        for key in cards {
            self.ask
                .answer(
                    self.outbox,
                    ledger,
                    scanner,
                    Some(now),
                    &key,
                    Answer::DontSend,
                )
                .map_err(|_| NotErased)?;
        }
        let waiting: Vec<_> = self
            .outbox
            .items()
            .iter()
            .filter(|i| {
                i.parts.tenant_alias == alias
                    && matches!(i.status, ItemStatus::Staged | ItemStatus::Failed)
            })
            .map(|i| i.key.clone())
            .collect();
        for key in waiting {
            self.outbox
                .withdraw(ledger, scanner, now, &key, "erasure")
                .map_err(|_| NotErased)?;
        }
        self.outbox.remove_texts(alias);
        Ok(())
    }
    fn holds(&self, alias: &str) -> bool {
        self.ask
            .pending()
            .iter()
            .any(|p| p.parts.tenant_alias == alias)
            || self.outbox.items().iter().any(|i| {
                i.parts.tenant_alias == alias
                    && (i.status == ItemStatus::Staged || !i.text.is_empty())
            })
    }
}

/// Open and answered request cards: their name, words and history.
pub struct Requests<'a>(pub &'a mut RequestCards);

impl<S: Store> Holder<S> for Requests<'_> {
    fn code(&self) -> &'static str {
        "request_cards"
    }
    fn removes(&self, lang: Lang) -> &'static str {
        match lang {
            Lang::English => "their questions and the suggested answers",
            Lang::Indonesian => "pertanyaan mereka dan saran jawaban",
        }
    }
    fn erase(
        &mut self,
        alias: &str,
        _: &mut Ledger<S>,
        _: &PiiScanner,
        _: u64,
    ) -> Result<(), NotErased> {
        self.0.erase_customer(alias);
        Ok(())
    }
    fn holds(&self, alias: &str) -> bool {
        self.0.holds_customer(alias)
    }
}

/// Their words on the "did they ask us to stop?" question. The STOP receipts, which hold no
/// words, stay.
pub struct StopWords<'a>(pub &'a mut StopDesk);

impl<S: Store> Holder<S> for StopWords<'_> {
    fn code(&self) -> &'static str {
        "stop_words"
    }
    fn removes(&self, lang: Lang) -> &'static str {
        match lang {
            Lang::English => "their words about stopping",
            Lang::Indonesian => "kata-kata mereka soal berhenti",
        }
    }
    fn erase(
        &mut self,
        alias: &str,
        _: &mut Ledger<S>,
        _: &PiiScanner,
        _: u64,
    ) -> Result<(), NotErased> {
        self.0.forget(alias);
        Ok(())
    }
    fn holds(&self, alias: &str) -> bool {
        self.0.holds(alias)
    }
}

/// The address the owner's email sends to.
pub struct Email<'a, 'v, V: SecretVault, T: SmtpTransport>(
    pub &'a mut OwnerEmailConnector<'v, V, T>,
);

impl<S: Store, V: SecretVault, T: SmtpTransport> Holder<S> for Email<'_, '_, V, T> {
    fn code(&self) -> &'static str {
        "email"
    }
    fn removes(&self, lang: Lang) -> &'static str {
        match lang {
            Lang::English => "email address",
            Lang::Indonesian => "alamat email",
        }
    }
    fn erase(
        &mut self,
        alias: &str,
        _: &mut Ledger<S>,
        _: &PiiScanner,
        _: u64,
    ) -> Result<(), NotErased> {
        self.0.erase_customer(alias);
        Ok(())
    }
    fn holds(&self, alias: &str) -> bool {
        self.0.holds_customer(alias)
    }
}

/// The number WhatsApp messages go to.
pub struct WhatsApp<'a, 'v, V: SecretVault, T: HttpTransport>(
    pub &'a mut WhatsAppCloudConnector<'v, V, T>,
);

impl<S: Store, V: SecretVault, T: HttpTransport> Holder<S> for WhatsApp<'_, '_, V, T> {
    fn code(&self) -> &'static str {
        "whatsapp"
    }
    fn removes(&self, lang: Lang) -> &'static str {
        match lang {
            Lang::English => "WhatsApp number",
            Lang::Indonesian => "nomor WhatsApp",
        }
    }
    fn erase(
        &mut self,
        alias: &str,
        _: &mut Ledger<S>,
        _: &PiiScanner,
        _: u64,
    ) -> Result<(), NotErased> {
        self.0.erase_customer(alias);
        Ok(())
    }
    fn holds(&self, alias: &str) -> bool {
        self.0.holds_customer(alias)
    }
}
