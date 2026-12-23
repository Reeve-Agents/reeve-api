import os
os.chdir(os.path.dirname(os.path.abspath(__file__))+"/../crates/reeve-control")
def ed(f,rs):
    s=open(f).read()
    for a,b in rs:
        assert s.count(a)==1,(f,s.count(a),a); s=s.replace(a,b)
    open(f,"w").write(s)
ed("src/inbound_gate.rs",[
("""        now: Option<u64>,
    ) -> Result<Vec<Accepted>, GateError> {
        let now = now.ok_or(GateError::ClockUnavailable)?;
        let names""","""        now: Option<u64>,
    ) -> Result<Vec<Accepted>, GateError> {
        self.release_kind(ledger, scanner, now, None)
    }

    /// [`Self::release`] for one kind of event. The others keep their place in line.
    pub(crate) fn release_kind<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        kind: Option<&str>,
    ) -> Result<Vec<Accepted>, GateError> {
        let now = now.ok_or(GateError::ClockUnavailable)?;
        let mine = |q: &Queued| kind.is_none_or(|k| q.event.kind == k);
        let names"""),
("""                let Some(next) = self.queues.get(&name).and_then(|q| q.front()).cloned() else {
                    break;
                };
""","""                let line = self.queues.get(&name);
                let Some((place, next)) = line.and_then(|q| {
                    let place = q.iter().position(mine)?;
                    Some((place, q[place].clone()))
                }) else {
                    break;
                };
"""),
])
s=open("src/inbound_gate.rs").read(); i=s.index("fn release_kind"); assert s[i:].count("q.pop_front();")==2
open("src/inbound_gate.rs","w").write(s[:i]+s[i:].replace("q.pop_front();","q.remove(place);"))

s=open("src/form_booking.rs").read()
def r(a,b,n=1):
    global s
    assert s.count(a)==n,(s.count(a),a); s=s.replace(a,b)
r("fn reference(event: &InboundEvent) -> String {","fn reference(event: &Accepted) -> String {")
r('format!("{}\\n{}", event.source, event.event_id)','format!("{}\\n{}", event.source(), event.event_id())')
r("    /// True when this customer already asked for this time and that booking was not cancelled.","    /// True when this customer already asked for this time and still has it: that booking was not\n    /// cancelled and not moved to another time.")
r("""            .any(|m| m.is_cancel());
        Ok(!cancelled)
""","""            .any(|m| m.is_cancel());
        let moved = desks
            .bookings
            .get(first)
            .map_err(|_| FormError::Record)?
            .is_some_and(|(_, slot)| slot.start_utc != who.1);
        Ok(!cancelled && !moved)
""")
r("self.handle(desks, &accepted, event, offered, run)","self.handle(desks, &accepted, &event.body, offered, run)")
r("""        outcome
    }

    fn handle""","""        outcome
    }

    /// Takes the entries that waited out a burst, oldest first. Call it with every sweep: the
    /// sender was told they arrived, so nobody delivers them again. An entry whose step failed
    /// goes back in line; one that cannot be read does not.
    pub fn release<S: Store>(
        &mut self,
        desks: &mut Desks<'_, S>,
        gate: &mut InboundGate,
        offered: &[Slot],
        run: &Run<'_>,
    ) -> Result<Vec<Result<FormOutcome, FormError>>, FormError> {
        let released = gate
            .release_kind(desks.ledger, desks.scanner, desks.now, Some(KIND))
            .map_err(|_| FormError::Record)?;
        let mut done = Vec::with_capacity(released.len());
        let mut again = Vec::new();
        for accepted in released {
            let body = plain(&accepted);
            let outcome = self.handle(desks, &accepted, &body, offered, run);
            if !matches!(
                outcome,
                Ok(_) | Err(FormError::Unreadable | FormError::Zone)
            ) {
                again.push((accepted, body));
            }
            done.push(outcome);
        }
        for (accepted, body) in again.into_iter().rev() {
            gate.put_back(&accepted, body);
        }
        Ok(done)
    }

    fn handle""")
r("        event: &InboundEvent,\n        offered: &[Slot],\n        run: &Run<'_>,\n    ) -> Result<FormOutcome, FormError> {\n        if accepted","        body: &str,\n        offered: &[Slot],\n        run: &Run<'_>,\n    ) -> Result<FormOutcome, FormError> {\n        if accepted")
r("""        let fields: Fields =
            serde_json::from_str(&event.body).map_err(|_| FormError::Unreadable)?;
""","""        let fields: Fields = serde_json::from_str(body).map_err(|_| FormError::Unreadable)?;
""")
r("let reference = reference(event);","let reference = reference(accepted);")
r("                &event.body,\n                desks.now","                body,\n                desks.now")
r("    /// Waiting for the source's rate limit.\n","    /// Waiting for the source's rate limit. [`FormBooking::release`] takes it later.\n")
r("use crate::inbound_gate::","use crate::inbound_day::plain;\nuse crate::inbound_gate::")
open("src/form_booking.rs","w").write(s)

ed("src/customer_record.rs",[
("""    fn next_alias(&mut self) -> String {
        let alias = format!("K{:02}", self.next_alias);
        self.next_alias += 1;
        alias
    }
""","""    fn next_alias(&mut self) -> String {
        let alias = format!("K{:02}", self.next_alias);
        self.next_alias += 1;
        alias
    }

    /// Moves past every name the ledger shows as given before a restart, and returns the one this
    /// `event` already had. A STOP, an owner's no and a sent message are kept under the name, so
    /// one name is one person for good.
    fn skip_given_names<S: Store>(
        &mut self,
        ledger: &Ledger<S>,
        event: Option<(&str, &str)>,
    ) -> Result<Option<String>, CustomerError> {
        let entries = ledger.store().entries().map_err(|e| {
            CustomerError::Receipt(GuardError::Ledger(reeve_receipts::LedgerError::Read(e)))
        })?;
        let mut had = None;
        for entry in &entries {
            let f = entry.fields();
            let text = |k: &str| f.get(k).and_then(|v| v.as_str());
            if text("agent") != Some(AGENT) {
                continue;
            }
            let last = match text("action") {
                Some(CAPTURED) => text("subject"),
                Some(IMPORTED) => text("conversation_id").and_then(|c| c.strip_prefix(UP_TO)),
                _ => None,
            };
            let Some(name) = last else { continue };
            if let Some(n) = name.strip_prefix('K').and_then(|n| n.parse::<u64>().ok()) {
                self.next_alias = self.next_alias.max(n.saturating_add(1));
            }
            if event.is_some_and(|(label, id)| {
                text("trace_hash") == Some(&self.capture_trace(name, label, id))
            }) {
                had = Some(name.to_string());
            }
        }
        Ok(had)
    }

    /// Ties a name to the event that made the record. No name, phone, email or text is in it.
    fn capture_trace(&self, alias: &str, source_label: &str, event_id: &str) -> String {
        sha256_hex(
            canonical_json(&json!({
                "owner_hash": sha256_hex(self.owner.as_bytes()),
                "alias": alias,
                "source": source_label,
                "event": event_id,
            }))
            .expect("canonical")
            .as_bytes(),
        )
    }
"""),
("""        let alias = self.next_alias();
        let record = CustomerRecord {
            alias: alias.clone(),
            display_name: name,
""","""        // An entry cut off before a restart keeps the name it had, or its next step would not fit.
        let alias = match self.skip_given_names(ledger, Some((&source_label, &event_id)))? {
            Some(had) if !self.records.contains_key(&had) => had,
            _ => self.next_alias(),
        };
        let record = CustomerRecord {
            alias: alias.clone(),
            display_name: name,
"""),
("""        let trace_hash = sha256_hex(
            canonical_json(&json!({
                "owner_hash": sha256_hex(self.owner.as_bytes()),
                "alias": alias,
                "source": input.source.code(),
                "matches": candidate_matches.len(),
            }))
            .expect("canonical")
            .as_bytes(),
        );
""","""        let trace_hash = self.capture_trace(&alias, &source_label, &event_id);
"""),
('Some("capture_customer".to_string())','Some(CAPTURED.to_string())'),
('Some("import_customers".to_string())','Some(IMPORTED.to_string())'),
('                conversation_id: "import".to_string(),\n','                conversation_id: format!("{UP_TO}K{last:02}"),\n'),
("""        append_checked(
            ledger,
            scanner,
            &Body::Decision(DecisionBody {
                at,
                workspace: WORKSPACE.to_string(),
                run_id: format!("import-""","""        // The receipt names the last of the names this import gives, so none is given again.
        self.skip_given_names(ledger, None)?;
        let last = self.next_alias + preview.valid_rows.len() as u64 - 1;
        append_checked(
            ledger,
            scanner,
            &Body::Decision(DecisionBody {
                at,
                workspace: WORKSPACE.to_string(),
                run_id: format!("import-"""),
("const MAX_NAME_CHARS",'const CAPTURED: &str = "capture_customer";\nconst IMPORTED: &str = "import_customers";\n/// On an import receipt, before the last name it gave.\nconst UP_TO: &str = "import-up-to-";\n\nconst MAX_NAME_CHARS'),
])
ed("src/quote_send.rs",[
("""    let allowed = marks(""","""    // The message waits out the undo window first, so the quote must still be good after that.
    if desks
        .now
        .is_some_and(|now| now.saturating_add(UNDO_WINDOW_SECS) >= draft.valid_until)
    {
        return Ok(QuoteResult::Held(QuoteHold::Expired));
    }
    let allowed = marks("""),
])
