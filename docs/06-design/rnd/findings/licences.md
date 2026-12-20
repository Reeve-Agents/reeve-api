# RQ-005: Application framework licence and maintenance review

Reviewed 2026-12-20. **Recommendation:** permit a closed-source, paid-use prototype with Dioxus and axum under the listed permissive licences, subject to notices, a pinned dependency audit and platform terms. Tauri is the control. This is a dependency-screening finding, not a legal opinion or permission to incur costs. Licence compatibility of a release is not clearance of its complete dependency tree.

Crates.io stable means latest non-yanked release without a prerelease suffix as listed by the registry on the review date. Cadence below compares the preceding stable release, not a prediction of future maintenance. Each crate name links to its official registry history and release metadata. MIT and Apache-2.0 allow closed-source and paid use subject to their conditions, including retention of required notices; Apache-2.0 also has patent and modification-notice terms. Choose one licence where offered as alternatives. Platform SDK and distribution agreements still apply.

Security signal: the [OSV API](https://osv.dev/docs/) version query returned no known matching advisory for each exact crate version in the table on 2026-12-20; OSV includes [RustSec](https://rustsec.org/advisories/). This is not an exhaustive review of unselected transitive dependencies, unreported vulnerabilities, withdrawn advisories, or native platform versions. Before shipping, pin a lockfile and run `cargo audit` against RustSec with all actual targets and repeat the licence review. No query result proves security.

| Library | Stable release and date | Licence | Maintenance signal | Closed-source and paid use |
|---|---|---|---|---|
| [dioxus](https://crates.io/crates/dioxus) | 0.7.10, 2026-07-30 | MIT OR Apache-2.0 | Prior stable 2026-05-08; project supports multiple targets | Pass, subject to notices |
| [dioxus-router](https://crates.io/crates/dioxus-router) | 0.7.10, 2026-07-30 | MIT OR Apache-2.0 | Prior stable 2026-05-08 | Pass, subject to notices |
| [dioxus-fullstack](https://crates.io/crates/dioxus-fullstack) | 0.7.10, 2026-07-30 | MIT OR Apache-2.0 | Prior stable 2026-05-08 | Pass, subject to notices |
| [dioxus-desktop](https://crates.io/crates/dioxus-desktop) | 0.7.10, 2026-07-30 | MIT OR Apache-2.0 | Prior stable 2026-05-08 | Pass, subject to notices |
| [dioxus-mobile](https://crates.io/crates/dioxus-mobile) | 0.6.2, 2025-01-22 | MIT OR Apache-2.0 | Prior stable 2024-12-18; standalone crate is older than the 0.7 family | Flag: verify the actual 0.7 mobile dependency graph, not this older standalone crate |
| [tauri](https://crates.io/crates/tauri) | 2.13.1, 2026-12-12 | Apache-2.0 OR MIT | Prior stable 2026-11-28 | Pass, subject to notices |
| [tauri-cli](https://crates.io/crates/tauri-cli) | 2.13.1, 2026-12-12 | Apache-2.0 OR MIT | Prior stable 2026-11-28 | Pass, subject to notices |
| [tauri-plugin-webauthn](https://crates.io/crates/tauri-plugin-webauthn) | 0.2.0, 2025-05-16 | MIT | Prior stable 2025-05-13; third-party, not official Tauri | Flag: [maintainer's platform table](https://github.com/Profiidev/tauri-plugin-webauthn) excludes iOS and macOS; do not assume cross-platform passkeys |
| [axum](https://crates.io/crates/axum) | 0.8.9, 2026-04-14 | MIT | Prior stable 2025-12-20 | Pass, subject to notices |
| [tokio](https://crates.io/crates/tokio) | 1.54.2, 2026-12-11 | MIT | Prior stable 2026-12-11 | Pass, subject to notices |
| [wry](https://crates.io/crates/wry) | 0.58.2, 2026-11-26 | Apache-2.0 OR MIT | Prior stable 2026-11-25 | Pass, subject to notices |
| [tao](https://crates.io/crates/tao) | 0.38.0, 2026-11-24 | Apache-2.0 | Prior stable 2026-11-18 | Pass, subject to notices |

Dioxus documents [0.7 mobile and desktop feature flags](https://dioxuslabs.com/learn/0.7/essentials/fullstack/project_setup/), and its [0.7 release notes](https://dioxuslabs.com/blog/release-070/) describe the axum-based server functions. Resolve the selected package graph with the actual target before deciding whether the older standalone mobile crate applies. Dioxus describes its non-webview renderer as experimental in its [repository](https://github.com/DioxusLabs/dioxus); the review does not establish mobile readiness.

Tauri's mobile and webview paths are platform capabilities of the core and its dependencies, rather than a separately chosen generic mobile or webview plugin in this review. The [official plugin workspace](https://github.com/tauri-apps/plugins-workspace) exists, but no official cross-platform WebAuthn plugin is selected. [AWAITING DATA: select and review a passkey implementation for each target, including any additional plugin licences and advisories.] The platform webviews may differ by device as [Tauri documents](https://tauri.app/reference/webview-versions/).

| Platform component | Version and upkeep | Shipping and licence disposition |
|---|---|---|
| Android System WebView | Device/provider supplied, updated independently; [AWAITING DATA: supported devices and installed versions]. | Flag: [Android WebView documentation](https://developer.android.com/develop/ui/views/layout/webapps/webview) describes use of the platform component; verify provider, distribution and store terms for each target. No fixed crate licence or RustSec result can establish those terms. |
| Apple WKWebView | OS supplied; [AWAITING DATA: minimum OS and supported versions]. | Flag: Apple documents [web views](https://developer.apple.com/design/human-interface-guidelines/web-views) and the [developer programme agreement](https://developer.apple.com/support/terms/apple-developer-program-license-agreement/); review the applicable SDK, store agreement, fees and distribution channel before release. RustSec does not cover this OS component. |

Open checks: record exact versions and licences of all transitive dependencies and the chosen platform plugins, repeat the security query against the actual lockfile, verify mobile passkeys on real devices, and review platform distribution terms and actual costs. A device or store fee is not authorised by this document.
