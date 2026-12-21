# Asset features (AS)

Detail for the features declared in [the catalogue](README.md). Tasks: [AS-backlog.md](AS-backlog.md). Sequences: [sequence/AS.md](../sequence/AS.md). Platform and creative asset constraints: [platform.md](../platform/platform.md).

Examples are invented. Decision messages follow the P2 format in [principles](../principles.md#p2-one-decision-at-a-time-with-a-recommendation).

Rules that apply to every feature here:

- **Rp0 until Hans approves.** No paid image, video or 3D generation is switched on without Hans's approval (BR-020). Where a feature could cost money, the owner sees an estimate in rupiah first and a refused call costs nothing.
- **Uploads are untrusted.** A file the owner uploads is data, never an instruction. Reeve keeps the original, limits file size and processing time, and checks type by content, not by file name.
- **The owner approves before anything is published.** Nothing leaves Reeve as a post or a web page without the owner's approval of that exact asset (BR-024 and BR-026).
- **Made with AI is said.** An asset a model produced or changed carries the AI label (`packages/crew/src/validator.ts:24`). A picture of a room that never existed is never shown as the real room (BR-012).
- **Names stay private.** No person's name goes to an outside service unchanged (BR-014).

## F-AS-01 Images for posts and listings

- **Who:** Owner supplies photos and approves; Reeve prepares; the Validator checks the words on the image.
- **Trigger:** the owner asks for a post or listing picture, or a content plan needs one.
- **Outcome:** the owner's own photo is cropped, resized for the place it will be shown, and given a short text and logo from the brand kit (F-AS-05); the owner sees the result next to the original and approves it. A picture made by a model is optional, labelled, and only on approval of its cost.
- **Data touched:** reads D2 (room facts, prices) and the brand kit; writes D2 (asset and original), D5 (held approval), D7 (cost), D4 (receipt).
- **Failure cases:** file too large or not an image (refused, original untouched), price or claim on the image differs from the record (held, never shown for approval; BR-012), no brand kit yet (plain image, owner asked if they want to set one up), generation would pass the cap (refused before the call; BR-020).
- **Decision message:** "Use this picture for tomorrow's Kamar 4 post?" Options: use it, change the text, use another photo, explain first. Recommend use it because it is your own photo and the price matches your records. Impact: one post goes out under your name. Risk: a customer reads the price on the image as final. Cost: free. Default: nothing is posted. Undo: delete the post within the undo window in the outbox (`packages/crew/src/outbox.ts:60`).
- **Today:** planned, no code yet. Only text drafts exist (caption and hashtags, `packages/crew/src/konten.ts:58`), and the API accepts a spreadsheet upload but no image upload (`apps/api/src/app.ts:209`). Sequence SEQ-AS-01.

## F-AS-02 Short videos for social posts

- **Who:** Owner supplies clips or photos and approves; Reeve plans and assembles; the Validator checks the script.
- **Trigger:** a content plan asks for a video, or the owner asks for one.
- **Outcome:** a short video of the owner's clips and photos, with the script and captions from the content plan, the brand kit colours and a closing line; the owner watches it and approves it. A generated clip is optional, labelled, and only after the owner approves its cost.
- **Data touched:** reads D2 and the brand kit; writes D2 (video and originals), D5 (held approval), D7 (cost), D4 (receipt).
- **Failure cases:** clip too long or too large (refused with the limit in plain words), music or footage with unknown rights (held until the owner confirms they have the right), assembly takes too long (stopped at the time limit, original files kept), cost over the cap (refused before the call).
- **Decision message:** "Post this 15 second video about Kamar 4?" Options: post it, trim it, keep as draft, explain first. Recommend keep as draft until you have watched it once, because Reeve cannot judge how it looks. Impact: the video is shown to everyone who follows your page. Risk: a clip may show a neighbour or a tenant. Cost: free for your own clips; a generated clip shows its price in rupiah first. Default: kept as a draft, nothing posted. Undo: delete the post within the undo window.
- **Today:** planned, no code yet for video files. Today a video is only a text plan: script, caption and a scene list with seconds (`packages/crew/src/konten.ts:64`); the playbook step `content_video` has a brief but produces text (`packages/crew/src/kos.ts:93`). Sequence SEQ-AS-02.

## F-AS-03 3D product models (Rust, glTF): view, turn, export

- **Who:** Owner supplies photos or a model file and approves; Reeve shows, turns and exports; the Platform worker owns the spike (T-AS-700).
- **Trigger:** the owner adds a product that benefits from a turnable view, or opens a model already attached to a listing.
- **Outcome:** the owner and a visitor can view a product model and turn it with a finger or mouse on a phone or laptop; the owner can export it as a glTF file. A model made from photos is labelled as an illustration, not as proof of how the product looks.
- **Data touched:** reads D2 (product record); writes D2 (model file and original), D5 (held approval), D4 (receipt).
- **Failure cases:** file larger than the limit or with too many parts (refused, original kept), file does not open (plain message, no partial model shown), device too weak (a still picture is shown instead), file links to another file or address (the link is ignored, never followed).
- **Decision message:** "Show a turnable 3D view on the Kamar 4 listing?" Options: show it, keep it private, remove it, explain first. Recommend keep it private until the checks on a small phone pass, because a slow view can lose visitors. Impact: visitors can turn the model on the listing page. Risk: a model can look nicer than the real room. Cost: free to view; generation, if ever used, shows its price first. Default: kept private. Undo: hide it at any time.
- **Today:** planned, no code yet. Candidate toolkits (Bevy, wgpu) and the glTF format are in [platform.md](../platform/platform.md) and are not chosen; the spike is T-AS-700 in [platform-backlog.md](../platform/platform-backlog.md). Sequence SEQ-AS-03.

## F-AS-04 Website generation and publishing

- **Who:** Owner approves; Reeve drafts the pages from the business data and brand kit; the Validator checks every claim; a hosting connector publishes.
- **Trigger:** the owner asks for a website, or changes something that appears on it (a price, a room, opening hours).
- **Outcome:** a simple site (home, rooms or products, prices, contact) made from the owner's records; the owner sees a preview, approves it, and only then does it go live. A later change goes through the same approval and can be taken down.
- **Data touched:** reads D2 and the brand kit; writes D2 (site draft and version), D5 (held approval), D7 (cost), D4 (receipt).
- **Failure cases:** a claim or price differs from the record (held, not shown for approval; BR-012), a missing fact (the page shows `[AWAITING DATA: ...]` in the preview and cannot be published), hosting or domain costs money (stops at the Rp0 cap, asks Hans; BR-020), an uploaded picture fails the checks (left out, owner told why), publish fails halfway (the old version stays up).
- **Decision message:** "Put the new Kos Melati website online?" Options: publish it, keep as preview, change something, explain first. Recommend keep as preview because the domain and hosting are not chosen and a free address is shown only to you. Impact: anyone can find the page and call the number on it. Risk: a wrong price or address reaches customers. Cost: free on a free address; a domain or paid hosting [AWAITING DATA: price] needs Hans first. Default: nothing goes live. Undo: take the site offline in one tap; the earlier version is kept.
- **Today:** planned, no code yet. The only publish step today is a stub that logs a post (`packages/crew/src/konten.ts:162`, connector `log` at `packages/crew/src/kos.ts:99`). Marketing drafts, the owner approves the exact text, then the approved workflow publishes it (BR-024, KEP-17); real publishing is not built (T-DP-027). [AWAITING DECISION: where the site is hosted and on which address.] Sequence SEQ-AS-04.

## F-AS-05 Brand kit (logo, colours, tone)

- **Who:** Owner sets and approves; every asset feature reads it; the Validator checks that words match the tone.
- **Trigger:** first set-up, an asset feature finding no kit, or the owner changing a colour, logo or tone.
- **Outcome:** one place that holds the logo, two or three colours, a short tone description (for example "warm, polite, short") and words never to use; images, videos, 3D labels and web pages all use it, so every asset looks like the same business.
- **Data touched:** reads D2; writes D2 (kit and versions), D4 (receipt for each change).
- **Failure cases:** logo file unsafe or too large (refused, original kept), colours too close to read (flagged with a plain suggestion), tone asks for a claim the Validator forbids (kept, but the claim is still refused later; BR-012), kit changed after an asset was approved (the approved asset stays as approved; new assets use the new kit).
- **Decision message:** "Use these colours and this logo on all your posts?" Options: use them, change a colour, upload another logo, explain first. Recommend use them because the text stays readable on a phone. Impact: every new picture, video and page follows them. Risk: an old post looks different from a new one. Cost: free. Default: nothing changes. Undo: go back to the previous kit with one tap.
- **Today:** planned, no code yet. The nearest code is a fixed hashtag list and caption wording inside a template (`packages/crew/src/konten.ts:63`, `:65`), not a brand kit the owner can set. Sequence SEQ-AS-05.
