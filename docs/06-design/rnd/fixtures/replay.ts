import { readFileSync } from 'node:fs';
import { validate } from '../../../../packages/crew/src/validator';

type Case = { text: string; bad: boolean; group?: number };
const f = JSON.parse(readFileSync(new URL('./synthetic.json', import.meta.url), 'utf8')) as { phrasing: Case[]; reminders: Case[] };
const facts = { prices: [100000], allowed_domains: [], max_length: 300 };
const check = (text: string) => validate(text, facts).length > 0;
const p = f.phrasing.map(c => ({ bad: c.bad, blocked: check(c.text) }));
console.log('phrasing', JSON.stringify({ cases: p.length, passed: p.filter(x => !x.blocked).length, blocked: p.filter(x => x.blocked).length, expectedMatches: p.filter(x => x.bad === x.blocked).length }));
for (const threshold of [1, 2, 3]) {
 let falseAlarms = 0, misses = 0;
 for (let group = 0; group < 10; group++) {
  const items = f.reminders.filter(c => c.group === group);
  const requiresReview = items.filter(c => c.bad).length >= 2;
  const flagged = items.filter(c => check(c.text)).length >= threshold;
  if (flagged && !requiresReview) falseAlarms++;
  if (!flagged && requiresReview) misses++;
 }
 console.log('threshold', threshold, JSON.stringify({ groups: 10, messages: f.reminders.length, falseAlarms, misses }));
}
