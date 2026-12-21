# Platform and creative assets

## Delivery

Hans requires a real web app and installable desktop and mobile app packages, not a PWA. The proposed default in ADR-0006 is Dioxus with an axum service and shared Rust core, with Tauri 2 as the control and fallback; see the [D-07 screen framework decision record](d07-screen-framework.md) (`T-UX-905`) for the full comparison across Dioxus 0.7, Tauri 2 with a native web UI, Leptos with Tauri 2, and Flutter with `flutter_rust_bridge`. Screen rendering stays blocked (`[AWAITING DECISION: D-07]`) until Hans decides. Dioxus supports browser WebAssembly and installable desktop and mobile packages; its ordinary package renderer uses a webview. Its GPU native renderer is experimental and is not a production dependency. Tauri 2 also creates installable packages using system webviews. Both need passkey, screen reader and entry-level device tests. The app must work as an app package, not a browser bookmark. See [Dioxus](https://github.com/DioxusLabs/dioxus), [Tauri](https://v2.tauri.app/start/), and [Tauri webview versions](https://tauri.app/reference/webview-versions/).

[AWAITING DATA: measured phone and laptop RAM, app download and installed size for each candidate.] Mobile production readiness is not established by packaging support. The TypeScript system stays the reference until the Rust equivalent passes the same independent Auditor suites. Keep a rollback path.

## Offline, sync and updates

Owners can view previously authorised cached data and edit local drafts offline. Label it stale and never claim a remote action succeeded. On reconnection, authenticate, compare versions, surface conflicts and request a decision before discarding edits. Do not replay money movement or an expired approval automatically. Protect cached data using platform facilities, minimise retention, and clear it on sign-out where feasible. [AWAITING DECISION: retention period and conflict policy]. Test revoked access and shared devices.

Deliver signed updates through appropriate platform channels, with staged rollout and a rollback plan. [AWAITING DATA: distribution account, update signing process and costs]. No update or deployment is authorised by this design.

## Owner control

The owner and a manager may press Pause all. Held actions expire after 24 hours and are declined. An action class can run on its own after 20 clean runs for reminders and 50 for money, subject to the approved control policy. These are design decisions, not claims the controls are built. A paused or expired action must not be silently resumed by an offline client.

## Creative assets

Owners may prepare product images, short videos, and a rotatable 3D product model for a listing. A proposed Rust path uses [Bevy](https://bevy.org/) or [wgpu](https://wgpu.rs/) for display, and [glTF](https://www.khronos.org/gltf/) for portable models. These are candidates, not selected dependencies. Asset creation, export, low-end GPU support, licence review, accessibility and model quality need a spike. [AWAITING DATA: package licences, maintenance review, device memory and processing cost]. No paid generation is assumed; show a cost estimate and obtain approval before any paid tool is enabled. Treat uploaded assets as untrusted, bound file size and processing, preserve originals, check rights and claims, and require owner approval before publishing. 3D rendering is not evidence of a product's appearance or provenance.
