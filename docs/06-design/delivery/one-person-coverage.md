# From requirement to test: one person, one whole digital business

Every requirement of [one person, one whole digital business](../one-person-business.md) with its feature, process, data flow, sequence, tasks and tests, and back: 96 tasks, none without a requirement. `npm run check` fails when a requirement has no task or a task names a requirement that does not exist (check-design).

| Requirement | Feature | Process | DFD | Sequence | Built by | Attacked or walked by | Test programs |
|---|---|---|---|---|---|---|---|
| `REQ-01` | F-DP-14 | BP-5.7.1 | DFD-2.9 | SEQ-DP-14 | T-PL-750, T-CN-750, T-PL-751, T-UX-750 | T-VF-750 | `app-not-in-yet`, `promise_lines`, `promises` |
| `REQ-02` | F-DP-14, F-CN-02 | BP-5.7.2 | DFD-2.6 | SEQ-DP-14 | T-CT-750, T-UX-750 | T-VF-750 | `app-not-in-yet`, `promise_text` |
| `REQ-03` | F-DP-14 | BP-5.7.3 | DFD-2.8 | SEQ-DP-14 | T-WF-750, T-DP-750, T-UX-750 | T-VF-751 | `app-not-in-yet`, `came_in`, `promises` |
| `REQ-04` | F-DP-14, F-UX-10 | BP-5.7.4 | DFD-2.9 | SEQ-DP-14 | T-DP-751 | T-VF-750 | `came_after` |
| `REQ-05` | F-CN-19 | BP-14.9 | DFD-2.9 | SEQ-CN-19 | T-CN-756, T-CN-757, T-CN-758, T-PL-755, T-UX-755 | T-VF-756 | `app-file`, `book_store`, `other_files`, `sheet`, `shop_files` |
| `REQ-06` | F-DP-15 | BP-5.8.2 | DFD-2.9 | SEQ-DP-15 | T-DP-755, T-DP-756, T-DP-758, T-UX-756 | T-VF-755 | `app-earned`, `book_costs`, `book_earned`, `book_lines` |
| `REQ-07` | F-DP-15, F-DP-16 | BP-5.8.3 | DFD-2.9, DFD-2.10 | SEQ-DP-15 | T-DP-757, T-UX-756, T-DP-760 | T-VF-755 | `app-earned`, `book_ads`, `trial_reason` |
| `REQ-08` | F-DP-15 | BP-5.8.2 | DFD-2.9 | SEQ-DP-15 | T-DP-758, T-UX-756 | T-VF-755 | `app-earned`, `book_earned` |
| `REQ-09` | F-DP-15 | BP-5.8.1 | DFD-2.9 | SEQ-DP-15 | T-DP-755 | T-VF-755 | `book_lines` |
| `REQ-10` | F-DP-16 | BP-9.5.1 | DFD-2.10 | SEQ-DP-16 | T-DP-760, T-DP-761, T-UX-760 | T-VF-760 | `app-try-first`, `trial_reason`, `trials` |
| `REQ-11` | F-DP-16 | BP-9.5.3 | DFD-2.10 | SEQ-DP-16 | T-DP-762, T-UX-760 | T-VF-760 | `app-try-first`, `trial_answer` |
| `REQ-12` | F-DP-16, F-AG-06 | BP-9.6 | DFD-2.10 | SEQ-DP-16 | T-AG-760, T-UX-760 | T-VF-760 | `app-try-first`, `lessons` |
| `REQ-13` | F-CN-20 | BP-14.6 | DFD-2.6, DFD-2.9 | SEQ-CN-20 | T-CN-768, T-CN-772 | T-VF-765 | `place_round`, `tiktok_shop` |
| `REQ-14` | F-CN-20, F-CN-19 | BP-14.6, BP-14.9 | DFD-2.6, DFD-2.9 | SEQ-CN-20 | T-CN-769, T-CN-778, T-UX-765 | T-VF-765 | `app-places`, `shop_tool`, `shopee` |
| `REQ-15` | F-CN-20 | BP-14.6 | DFD-2.6 | SEQ-CN-20 | T-CN-766, T-CN-770, T-CN-771 | T-VF-765 | `fake_shop`, `lazada` |
| `REQ-16` | F-CN-21 | BP-14.6 | DFD-2.6, DFD-2.9 | SEQ-CN-21 | T-CN-766, T-CN-773, T-CN-774, T-CN-775 | T-VF-765 | `bridge`, `fake_shop`, `shopify`, `woocommerce` |
| `REQ-17` | F-CN-22 | BP-14.6 | DFD-2.6, DFD-2.9 | SEQ-CN-22 | T-CN-776 | T-VF-765 | `social_read` |
| `REQ-18` | F-CN-24, F-PL-06 | BP-14.6.3 | DFD-2.6 | SEQ-CN-24 | T-CN-765, T-CN-767, T-CN-777, T-UX-765 | T-VF-765 | `app-places`, `place_call`, `place_remove`, `renew` |
| `REQ-19` | F-CN-24, F-UX-11 | BP-16.6 | DFD-2.6 | SEQ-UX-11 | T-CN-755, T-UX-757, T-UX-765 | T-VF-757 | `app-places`, `cards`, `places` |
| `REQ-20` | F-CN-24 | BP-16.6 | DFD-2.9 | SEQ-CN-24 | T-CN-759 | T-VF-756 | `jump` |
| `REQ-21` | F-CT-09, F-CN-20 to F-CN-22 | BP-14.8 | DFD-2.6 | SEQ-CT-09 | T-CT-771, T-CT-772, T-CN-781, T-UX-770 | T-VF-770 | `app-change`, `place_change`, `shop_change` |
| `REQ-22` | F-CT-09 | BP-14.8.1 | DFD-2.6 | SEQ-CT-09 | T-CT-770, T-UX-770 | T-VF-770 | `app-change`, `brake` |
| `REQ-23` | F-DP-22 | BP-7.9 | DFD-2.10, DFD-2.6 | SEQ-DP-22 | T-DP-775, T-DP-776, T-UX-770 | T-VF-771 | `app-change`, `facts` |
| `REQ-24` | F-DP-19, F-AS-01, F-AS-02 | BP-7.7.1 | DFD-2.10 | SEQ-DP-19 | T-AS-760, T-AS-761, T-UX-762 | T-VF-761 | `app-creator`, `cut_list`, `versions` |
| `REQ-25` | F-DP-03, F-CN-22 | BP-7.3, BP-14.8 | DFD-2.6 | SEQ-CN-22 | T-CN-780 | T-VF-770 | `social_publish` |
| `REQ-26` | F-DP-19 | BP-2.6 | DFD-2.10 | SEQ-DP-19 | T-DP-766, T-DP-767, T-UX-762 | T-VF-761 | `app-creator`, `brand_work` |
| `REQ-27` | F-DP-19, F-DP-16 | BP-7.7.2 | DFD-2.10 | SEQ-DP-19 | T-DP-768 | T-VF-761 | `trial_reason` |
| `REQ-28` | F-DP-21 | BP-7.8 | DFD-2.10 | SEQ-DP-21 | T-DP-771, T-DP-772 | T-VF-766 | `page_health`, `search_words` |
| `REQ-29` | F-DP-18 | BP-3.6 | DFD-2.10 | SEQ-DP-18 | T-DP-763, T-DP-764, T-DP-765, T-UX-761 | T-VF-761 | `app-trip-call`, `trips` |
| `REQ-30` | F-DP-18 | BP-3.6.2 | DFD-2.10 | SEQ-DP-18 | T-DP-764 | T-VF-761 | `trips` |
| `REQ-31` | F-DP-17, F-CT-08 | BP-6.6.1, BP-6.6.2 | DFD-2.6 | SEQ-CT-08 | T-CT-775, T-DP-780, T-UX-775 | T-VF-775 | `app-job`, `jobs`, `reserve` |
| `REQ-32` | F-DP-17, F-CT-02 | BP-6.6.4 | DFD-2.6 | SEQ-DP-17 | T-CT-776 | T-VF-775 | `job_ladder` |
| `REQ-33` | F-DP-17 | BP-6.6.3 | DFD-2.8 | SEQ-DP-17 | T-DP-781, T-UX-775, T-DC-775 | T-VF-775 | `app-job`, `jobs` |
| `REQ-34` | F-DP-17 | BP-6.6.1 | DFD-2.6 | SEQ-DP-17 | T-DP-780 | T-VF-775 | `jobs` |
| `REQ-35` | F-CN-25 | BP-4.6 | DFD-2.8 | SEQ-CN-25 | T-CN-760, T-UX-761 | T-VF-761 | `app-trip-call`, `calls` |
| `REQ-36` | F-CN-03, F-DP-14 | BP-5.7.2 | DFD-2.6 | SEQ-CN-03 | T-CN-751 | T-VF-751 | `promise_text` |
| `REQ-37` | F-CN-23 | BP-14.7 | DFD-2.6, DFD-2.9 | SEQ-CN-23 | T-CN-785, T-CN-786, T-CN-788, T-UX-780 | T-VF-780 | `app-outside`, `official_figure`, `outside_ask`, `outside_source` |
| `REQ-38` | F-CN-23 | BP-14.7 | DFD-2.6 | SEQ-CN-23 | T-CN-787, T-UX-780 | T-VF-780 | `app-outside`, `feed` |
| `REQ-39` | F-DP-20 | BP-1.6 | DFD-2.10 | SEQ-DP-20 | T-DP-770 | T-VF-766 | `round` |
| `REQ-40` | F-UX-10 | BP-1.6.1 | DFD-2.8 | SEQ-UX-10 | T-UX-751, T-UX-760 | T-VF-750 | `app-try-first`, `desk` |
| `REQ-41` | F-CT-04 | BP-1.5 | DFD-2.6 | SEQ-CT-04 | T-CT-751 | T-VF-751 | `promises` |
| `REQ-42` | F-PL-08, F-CN-24 | BP-15.4 | DFD-2.9 | SEQ-UX-11 | T-PL-756, T-CN-777 | T-VF-756 | `export`, `place_remove` |
| `REQ-43` | F-UX-05, F-PL-05 | BP-10.4 | DFD-2.8 | SEQ-UX-05 | T-UX-752 | none | screen or finding |
| `REQ-44` | F-UX-07, F-UX-08 | BP-10.2 | DFD-2.8 | SEQ-UX-07 | T-UX-750 | T-VF-750, T-VF-757, T-VF-762, T-VF-767, T-VF-771, T-VF-776 | `app-not-in-yet` |
| `REQ-45` | F-CT-05 | BP-13.4 | DFD-2.6 | SEQ-CT-05 | T-CT-751, T-CN-785 | T-VF-780 | `outside_source`, `promises` |
| `REQ-46` | F-CT-05 | BP-15.1 | DFD-2.8 | SEQ-CT-05 | T-DC-750 | none | screen or finding |
| `REQ-47` | F-UX-10, F-DP-12 | BP-1.6.3 | DFD-2.9 | SEQ-UX-10 | T-DP-751, T-DC-750 | T-VF-762 | `came_after` |
| `REQ-48` | F-DP-14 to F-DP-16 | BP-1.6 | DFD-2.9 | SEQ-DP-15 | none | T-VF-750, T-VF-757 | screen or finding |
| `REQ-49` | F-WF-06, F-CT-08, F-CT-09 | BP-13.3 | DFD-2.6, DFD-2.9 | SEQ-CT-08 | T-PL-750, T-PL-755, T-CN-767, T-CT-771, T-CT-775 | T-VF-751, T-VF-765 | `book_store`, `place_change`, `promises`, `renew`, `reserve` |
| `REQ-50` | F-VF-07, F-PL-06 | BP-8.3 | DFD-2.9 | SEQ-CN-19 | T-CN-757 | T-VF-751, T-VF-756 | `shop_files` |

## What has no task on purpose

| Asked for or possible | Why there is no task | What would bring one |
|---|---|---|
| A voice that calls by itself | Costs for each minute, needs consent to be recorded, and a wrong call cannot be taken back | An owner who asks for it, a price, and a yes by Hans |
| Buying ads | Money moves | A decision by Hans, after INC-14 has run |
| Selling tickets and packages | Licence and supplier contract | A licensed partner |
| Answering marketplace chats | Forbidden by Shopee's partner rules | A written yes |
| Data of Shopee and TikTok pages by robots | The owner's shop is at risk | Nothing |
| Cutting a video inside Reeve | Needs a large tool that is not installed | A yes by Hans to install one; until then T-AS-761 gives the cut list |
| A marketplace of workers | Reeve would hold money and answer for strangers | Nothing planned; known people only (F-DP-17) |
| A server that reads places while the computer is off | Costs every month and would hold the owner's keys | A decision by Hans, see "The owner without a daily computer" |
