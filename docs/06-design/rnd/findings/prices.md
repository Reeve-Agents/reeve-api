# Public price research

Checked 2026-12-20. Public list prices change, exclude tax unless stated, and are not an authorisation to sign up or spend. **Rp0 cap:** only the free tier within its published limits or an offline mock is a candidate; paid usage, domains and overages are not permitted without approval. Actual account eligibility and API access remain unverified. This is a partial comparison, not a comprehensive vendor quote.

## Messaging

| Channel and example provider | Public price and free tier | Source and date |
|---|---|---|
| SMS to Indonesia, Twilio | $0.4414 per outbound segment; carrier and number fees may add cost. Trial available; ongoing free allowance not established. Paid usage exceeds Rp0 cap. | [Twilio Indonesia](https://www.twilio.com/en-us/sms/pricing/id), 2026-12-20 |
| WhatsApp, Twilio | $0.005 per inbound or outbound message plus Meta template fees based on category and destination; a conversation can contain multiple charged messages. Trial available, ongoing free Twilio allowance not established. Paid usage exceeds cap. | [Twilio](https://www.twilio.com/en-us/whatsapp/pricing), 2026-12-20 |
| Bulk email, Resend | Free: 3,000 emails/month, 100/day; Pro $20/month including 50,000 emails, additional $0.90/1,000. Free tier is a candidate within limits. | [Resend](https://resend.com/pricing), 2026-12-20 |
| Bulk email, Mailchimp | Free: 250 contacts, 500 sends/month, 250/day; additional capacity requires a paid plan. Free tier is a candidate within limits. | [Mailchimp](https://mailchimp.com/help/about-mailchimp-pricing-plans/), 2026-12-20 |
| Telegram bot | Standard bot messages free subject to rate limits; paid broadcast over free rate is 0.1 Stars/message. Standard tier is a candidate within limits. | [Telegram](https://core.telegram.org/bots/faq), 2026-12-20 |
| Slack | Free plan $0 with unlimited messages, 90 days of visible history and 10 app integrations; high-volume restrictions apply. Candidate within limits. | [Pricing](https://slack.com/pricing/paid-vs-free), [usage limits](https://slack.com/help/articles/115002422943-Usage-limits-for-free-workspaces), 2026-12-20 |
| Discord | Standard messaging is free; most bot endpoints share 50 requests/second across an app and have additional route limits. Candidate within limits. | [Discord bot limits](https://support-dev.discord.com/hc/en-us/articles/6223003921559-My-Bot-is-Being-Rate-Limited), [Slack comparison](https://slack.com/blog/compare/slack-vs-discord), 2026-12-20 |
| SMTP send | Protocol, not a priced service: provider mailbox, hosting and sending limits apply. For a free Gmail account see the Gmail row; other prices and free allowances depend on the provider. | [Gmail sending limits](https://support.google.com/mail/answer/22839?hl=en), 2026-12-20 |
| IMAP read | Protocol for reading, not a sending service; cost and read limits depend on mailbox provider. Gmail personal storage is included within its free 15 GB shared allowance. | [Google storage](https://support.google.com/accounts/answer/6374270?hl=En), 2026-12-20 |
| Gmail | Personal account: $0; Google says 500 outgoing emails/day and may limit 500 recipients in one message. Work and school plans differ; use a bulk provider for campaigns. Candidate within limits. | [Google](https://support.google.com/mail/answer/12921167?hl=en-3), 2026-12-20 |
| Outlook.com | Free account exists; its numerical sending limit is not public on the checked page and is lower than subscriber limits. Subscribers: 5,000 recipients/day, 500/message, 1,000 new recipients/day; history may reduce limits. Candidate only within actual free account limits. | [Microsoft](https://support.microsoft.com/en-us/outlook/sending-limits-in-outlook-com), 2026-12-20 |

### Meta WhatsApp list rates for Indonesia

The [Meta rate calculator](https://whatsappbusiness.com/products/platform-pricing/) was checked on 2026-12-20 by selecting Indonesia and IDR. Values below are Meta list prices per delivered message, not per conversation, before provider fees and tax. Utility and authentication have volume tiers. Meta's [current developer pricing](https://developers.facebook.com/documentation/business-messaging/whatsapp/pricing) says its current card took effect 2026-10-01 and IDR rates for Indonesia are unchanged on 2027-01-01. A provider such as Twilio adds its own charge.

| Category | Meta list rate | Free allowance and cap fit |
|---|---|---|
| Marketing | Rp586.33 | Paid unless a qualifying free entry point applies; not a general Rp0 option. |
| Utility | Rp356.65 | Paid unless a qualifying free entry point applies; not a general Rp0 option. |
| Authentication | Rp356.65 | Paid unless a qualifying free entry point applies; not a general Rp0 option. |
| Service | Rp356.65 | First 1,000 delivered service messages per business number per month are free; within that limit direct Meta charges fit Rp0. Provider fees may still apply. |

**Source conflict:** Meta's business pricing page also says service and responsive utility messages are not charged and describes a 72-hour free entry window. Its newer developer page instead specifies 1,000 monthly free service messages and describes up to seven days for qualifying click-to-WhatsApp ad entry. Treat the developer documentation as the more specific dated statement, but confirm current terms before use. Ads and provider charges can still cost money.

## Model prices and example calculations

| Model | Standard input/output USD per million tokens | Free tier and source |
|---|---|---|
| Claude Opus 5.5 | $4 / $20 | Ongoing API free tier [AWAITING DATA]; [Anthropic](https://claude.com/pricing), checked 2026-12-20 |
| Claude Sonnet 5.5 | $2 / $10 | Ongoing API free tier [AWAITING DATA]; [Anthropic](https://claude.com/pricing), checked 2026-12-20 |
| Claude Haiku 5.5 | $0.10 / $0.50 for input up to 100,000 tokens; above that $0.50 / $2.50 | Ongoing API free tier [AWAITING DATA]; [Anthropic](https://claude.com/pricing), checked 2026-12-20 |
| Other configured providers and models | [AWAITING DATA: owner-selected model and provider pricing.] | [Model configuration](../../../05-ai/models-and-costs.md), checked 2026-12-20 |

Worked example, not measured usage: using Haiku 5.5 standard rates, no cache, 1,000 input plus 300 output tokens for a draft costs $0.00025, about Rp4.59. An Ask question with 2,000 input plus 500 output tokens costs $0.00045, about Rp8.26. Conversion uses Rp18,355.76 per USD, the 18 December 2026 BI buying rate [reported here](https://currencyapi.com/central-bank-exchange-rates/bi/usd), checked 2026-12-20; this is a reference, not a card settlement rate. Taxes, caching, retries, provider changes and actual token counts alter costs. These paid calls exceed the Rp0 cap unless an applicable free allowance and approval are established.

## Services

| Service | Price and free tier | Source and date |
|---|---|---|
| Supabase storage | Free plan: 1 GB file storage and 5 GB egress; free projects may pause after a week of inactivity. Pro from $25/month. Free tier is a candidate within limits. | [Supabase](https://supabase.com/pricing), 2026-12-20 |
| Buffer social posting | Free: up to three channels and ten scheduled posts per channel. Candidate within limits; API access and integration terms [AWAITING DATA]. | [Buffer](https://buffer.com/pricing), 2026-12-20 |
| Company lookup, HubSpot | Per-lookup price and usable free allowance not public on the checked credits page; do not assume a free lookup. | [HubSpot credits](https://www.hubspot.com/products/artificial-intelligence/credits), 2026-12-20 |
| Storage, Cloudflare R2 Standard | 10 GB-month, 1 million Class A and 10 million Class B requests/month free; egress free. Above allowance $0.015/GB-month for existing pay-as-you-go until 2027-03-15; new subscriptions from 2027-01-01 pay $0.0185/GB-month. API operations can incur charges. Free allowance candidate within all limits. | [Cloudflare](https://developers.cloudflare.com/r2/pricing/), 2026-12-20 |
| Storage, Google Drive | Personal account $0 for 15 GB shared with Gmail and Photos. Paid expansion varies by location; [AWAITING DATA: API plan eligibility and cost for the intended deployment]. | [Google](https://support.google.com/googleone/answer/9004013?hl=en), [API quotas](https://developers.google.com/workspace/drive/api/guides/quotas), 2026-12-20 |
| Company lookup, OpenCorporates | Essentials GBP 225/month or GBP 2,250/year for up to 500 calls/month and 200/day. No general free commercial API tier stated; public-benefit access is conditional. Paid plan exceeds cap. | [OpenCorporates](https://opencorporates.com/pricing/), 2026-12-20 |
| Company lookup, Apollo | Free Starter exists; a numerical free company lookup allowance and API eligibility are not public on the checked page. Do not assume the API is free. | [Apollo](https://www.apollo.io/pricing), 2026-12-20 |
| Social posting, YouTube Data API | Default project quotas: 100 video inserts/day and 10,000 units/day for other endpoints, with separate search quota. Per-call price not public on the checked quota page; access, audit and account terms apply. | [Google](https://developers.google.com/youtube/data/determine_quota_cost), 2026-12-20 |
| Social posting, Instagram API | Per-post price and free-tier allowance not public on the checked page; publishing needs the relevant permission and API limits apply. Do not assume access. | [Meta](https://developers.facebook.com/docs/instagram/platform/instagram-api/changelog/), 2026-12-20 |

## Domains and static hosting

Registrar list prices are annual; names may be unavailable or premium and promotions can end. None of the paid domains fits the current cap without approval. [Rumahweb domain pricing](https://www.rumahweb.com/domain-murah/), checked 2026-12-20:

| Extension | Registration per year | Renewal per year |
|---|---:|---:|
| .com | Rp163,000 first-year promotion | Rp225,000 |
| .id | Rp219,000 | Rp219,000 |
| .co.id | Rp300,000 | Rp300,000; documentation required |
| .my.id | Rp25,000 | Rp25,000 |
| .biz.id | Rp60,000 | Rp60,000 |

| Host | Free allowance and qualification | Source and date |
|---|---|---|
| Cloudflare Pages | Up to 20,000 files/site; static requests and bandwidth stated unlimited. Aggregate storage cap not public on the checked limits page; each file is at most 25 MiB. Functions have separate limits. Candidate within free limits. | [Limits](https://developers.cloudflare.com/pages/platform/limits/), [Pages](https://www.cloudflare.com/products/pages/), 2026-12-20 |
| GitHub Pages | Published site maximum 1 GB, soft bandwidth limit 100 GB/month; review terms for commercial use before use. | [GitHub](https://docs.github.com/en/pages/getting-started-with-github-pages/github-pages-limits), 2026-12-20 |
| Netlify | Free plan uses 300 shared credits; bandwidth consumes 20 credits/GB alongside other usage. Aggregate site storage cap not public on the checked deploy and pricing pages; 54,000 files per directory maximum. Candidate only while all free limits and terms hold. | [Netlify pricing](https://docs.netlify.com/manage/billing/billing-for-credit-based-plans/credit-based-pricing-plans/), [deploy limits](https://docs.netlify.com/deploy/deploy-overview/), 2026-12-20 |

[AWAITING DATA: other configured model prices and remaining catalogue messaging providers, including Amazon SES, SendGrid, Mailgun, MailerLite and Vonage.] Pricing and allowances can change. Confirm conflicting Meta terms and eligibility before choosing or enabling a service.
