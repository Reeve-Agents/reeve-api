B=["form_booking","quote_send","customer_record"]
T={"form_booking":["form_booking"],"inbound_gate":["form_booking","workflow_events"],"customer_record":["form_booking","customer_record"],"quote_send":["quote_send"]}
M=[
("burst entry forgotten after a failed step","form_booking","            gate.put_back(&accepted, body);","            let _ = (&accepted, body);"),
("unreadable entry waits for ever","form_booking","Ok(_) | Err(FormError::Unreadable | FormError::Zone)","Ok(_)"),
("release takes every kind","form_booking","desks.now, Some(KIND))","desks.now, None)"),
("moved time still counts as asked","form_booking","Ok(!cancelled && !moved)","Ok(!cancelled)"),
("cancelled time still counts as asked","form_booking","Ok(!cancelled && !moved)","Ok(!moved)"),
("entry done is not looked up","form_booking","        if Self::done(desks, &reference)? {","        if false && Self::done(desks, &reference)? {"),
("consent assumed","form_booking","                Consent::Unknown\n","                Consent::Given\n"),
("another room by the form","form_booking","length_minutes: self.settings.length_minutes,","length_minutes: self.settings.length_minutes * 2,"),
("names start again after a restart","customer_record","self.next_alias = self.next_alias.max(n.saturating_add(1));","let _ = n;"),
("import names not kept","customer_record","                Some(IMPORTED) => text(\"conversation_id\").and_then(|c| c.strip_prefix(UP_TO)),\n",""),
("cut off entry gets a new name","customer_record","                had = Some(name.to_string());","                had = None;"),
("last import name one short","customer_record","preview.valid_rows.len() as u64 - 1;","preview.valid_rows.len() as u64 - 2;"),
("quote ends inside the pause","quote_send","now.saturating_add(UNDO_WINDOW_SECS) >= draft.valid_until","now >= draft.valid_until"),
("limit not read again at the yes","quote_send","            QuoteResult::Held(hold) => return Err(QuoteSendError::Held(hold)),\n        }\n        let stage","            QuoteResult::Held(_) => {}\n        }\n        let stage"),
("edit stops another quote","quote_send","format!(\"qt-{}\", &sha256_hex(quote_id.as_bytes())[..24])","format!(\"qt-{}\", &sha256_hex(quote_id.as_bytes())[..0])"),
("discount yes covers every version","quote_send",".any(|(_, approved)| approved == content);",".any(|(_, approved)| !approved.is_empty());"),
("staff approves","quote_send","        let pending = self.open(version)?.clone();\n        if pending.queued {\n            return Ok(Approved::Already);","        let pending = self.open(version)?.clone();\n        if pending.queued && role.may_decide() {\n            return Ok(Approved::Already);"),
("a no is not kept","quote_send","        if declined_in_ledger(desks.ledger, &key).map_err(QuoteSendError::Message)? {","        if false && declined_in_ledger(desks.ledger, &key).map_err(QuoteSendError::Message)? {"),
("earlier version stays queued","quote_send","                earlier_may_be_out |= fate == MessageFate::MayBeOut;","                earlier_may_be_out |= fate == MessageFate::Stopped;"),
]
# not a defect: a queued card answered by staff is refused by the role check above it
M=[m for m in M if m[0]!="staff approves"]
