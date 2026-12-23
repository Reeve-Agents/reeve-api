B=["inbound_day"]
M=[
("second question is a repeat","inbound_day",'format!("{sent_on}\\n{answer}")','format!("{sent_on}")'),
("day not in the key","inbound_day",'format!("{sent_on}\\n{answer}")','format!("{answer}")'),
("day of our clock, not the signed one","inbound_day","wib_timestamp(a.at() as i64)[..10]","wib_timestamp(at as i64)[..10]"),
("two customers share a reply","inbound_day",'format!("{}\\n{}", a.source(), a.sender())','format!("{}", a.source())'),
("an open question is an error","inbound_day","                        Err(ReplyStageError::Outbox(OutboxError::NeedsApproval)) => {}\n",""),
("a no is an error","inbound_day","                        Err(ReplyStageError::Outbox(OutboxError::Declined)) => {\n                            return Ok(Handled::Duplicate);\n                        }\n",""),
("auto reply outside the once key","inbound_day","                        Some(&reference),\n","                        None,\n"),
]
