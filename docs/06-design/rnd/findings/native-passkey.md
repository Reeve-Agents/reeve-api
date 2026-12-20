# RQ-044: Passkey sign-in and exact-version approval across shells (T-RD-012)

Measured on 2026-12-20 on a MacBook Pro (Apple M5, 16 GB RAM, macOS, `aarch64-apple-darwin`) using Chrome `155.0.8059.40` with a CDP virtual CTAP2 authenticator on a `localhost` test account only. Status: **partial (laptop and web done; mobile pending)** because the passkey step on the phone needs Hans's real fingerprint or screen lock; the test builds install and start on the phone since 2026-12-21 (see `dioxus-spike.md`, Phone run). Spike code reuses `spikes/t-rd-003-dioxus/` and `spikes/t-rd-004-tauri/`.

## Desktop routes evaluated on macOS

1. **Direct in-webview WebAuthn (`dioxus://`, `tauri://localhost`):** Fails with `NotAllowedError` (`T-RD-003`, `T-RD-004`). Both `.app` bundles carry no entitlements (`codesign -d --entitlements -` shows none), `WKWebView` rejects custom schemes and lacks `com.apple.developer.web-browser.public-key-credential` (a restricted Apple entitlement), and `WKWebView` has no virtual authenticator for automated checks.
2. **Native platform API (`AuthenticationServices` / `tauri-plugin-webauthn`):** Blocked for `localhost` and `Rp0` local builds. As flagged in [licences.md](licences.md), `tauri-plugin-webauthn` `0.2.0` excludes macOS and iOS. Apple's `ASAuthorizationPlatformPublicKeyCredentialProvider` requires a paid Apple Developer Team ID, `com.apple.developer.associated-webcredentials`, and a public HTTPS `apple-app-site-association` file; it cannot verify `localhost` or use a virtual authenticator.
3. **System browser loopback handoff (`http://localhost:<port>` + return to desktop app):** **Works on both Dioxus 0.7 and Tauri 2.** The desktop app calls `POST /api/handoff/start` on its local `axum` server, opens `http://localhost:<port>/auth?session=<id>` (or `/?session=<id>` in Tauri) in the system browser, and polls `GET /api/handoff/status?session=<id>`. The browser runs standard WebAuthn (`navigator.credentials.create` and `get`) on `http://localhost:<port>` (`rp.id = "localhost"`). The Rust verifier checks `clientDataJSON` (`type`, `challenge`, `origin`), `authenticatorData` (`rpIdHash` and `UP` + `UV` flags), and the `ECDSA_P256_SHA256_ASN1` signature via `ring` `0.17.14`.

## Results per shell

| Framework | Shell | Route | Sign-in | Exact-version approval | Changed-version refusal | Notes |
|---|---|---|---|---|---|---|
| Dioxus 0.7.10 | Web (Chrome 155 WASM) | Direct `http://localhost:4184` | Pass | Pass (`200 OK`, `4d3c8b1508f8`) | Pass (`403` on 1-byte change, sig flip, replay) | CDP virtual CTAP2 |
| Dioxus 0.7.10 | macOS desktop (`.app`) | Direct `dioxus://index.html` | Fail (`NotAllowedError`) | Fail | n/a | Custom scheme, 0 entitlements |
| Dioxus 0.7.10 | macOS desktop (`.app`) | System browser handoff (`localhost:4184`) | Pass | Pass (`200 OK`, `4d3c8b1508f8`) | Pass (`403`, desktop UI shows `Refused`) | Verified via macOS AX + CDP |
| Dioxus 0.7.10 | Mobile (Android / iOS) | [AWAITING HANS: needs a real fingerprint or screen lock on the phone, see the Phone run section of the Dioxus and Tauri findings] | [AWAITING HANS: needs a real fingerprint or screen lock on the phone, see the Phone run section of the Dioxus and Tauri findings] | [AWAITING HANS: needs a real fingerprint or screen lock on the phone, see the Phone run section of the Dioxus and Tauri findings] | [AWAITING HANS: needs a real fingerprint or screen lock on the phone, see the Phone run section of the Dioxus and Tauri findings] | The test builds now install and start on the phone; the passkey step needs a real fingerprint or screen lock (Hans) |
| Tauri 2.13.1 | Web (Chrome 155) | Direct `http://localhost:4183` | Pass | Pass (`200 OK`, `4d3c8b1508f8`) | Pass (`403` on 1-byte change, sig flip, replay) | CDP virtual CTAP2 |
| Tauri 2.13.1 | macOS desktop (`.app`) | Direct `tauri://localhost` | Fail (`NotAllowedError`) | Fail | n/a | Custom scheme, 0 entitlements |
| Tauri 2.13.1 | macOS desktop (`.app`) | System browser handoff (`localhost:<port>`) | Pass | Pass (`200 OK`, `4d3c8b1508f8`) | Pass (`403`, desktop UI shows `Refused`) | Embedded `axum` + macOS AX + CDP |
| Tauri 2.13.1 | Mobile (Android / iOS) | [AWAITING HANS: needs a real fingerprint or screen lock on the phone, see the Phone run section of the Dioxus and Tauri findings] | [AWAITING HANS: needs a real fingerprint or screen lock on the phone, see the Phone run section of the Dioxus and Tauri findings] | [AWAITING HANS: needs a real fingerprint or screen lock on the phone, see the Phone run section of the Dioxus and Tauri findings] | [AWAITING HANS: needs a real fingerprint or screen lock on the phone, see the Phone run section of the Dioxus and Tauri findings] | The test builds now install and start on the phone; the passkey step needs a real fingerprint or screen lock (Hans) |

## Exact-version binding and refusal checks

- `POST /api/approve/options` takes the recipe payload (for example, a due-date reminder rule covering rent, invoices, bills, subscriptions, or marketing posts), computes `version_hash = sha256(recipe_text)`, and binds the WebAuthn challenge to `sha256(version_hash | nonce)`.
- **Exact match:** submitting the unchanged `recipe_text` with a valid ECDSA P-256 assertion returned `200 OK` and updated both desktop windows to `Approved exact version 4d3c8b1508f8.`.
- **1-byte recipe change:** appending `!` to `recipe_text` after challenge issue returned `403 Forbidden` (`Refused: recipe version changed since approval challenge was issued.`) and displayed the refusal in both desktop windows.
- **Signature tamper and replay:** flipping 1 bit of the DER signature returned `403 Forbidden` (`Refused: passkey signature verification failed.`), and replaying an assertion signed for version A against a challenge for version B returned `403 Forbidden` (`Refused: unknown or non-approval challenge.`).

## Recommendation for INC-1 desktop and web

Use the **system browser loopback handoff** on desktop (`Dioxus` or `Tauri 2`) and standard WebAuthn on web. It keeps passkeys at `Rp0` with zero Apple entitlements, works across real browsers and virtual authenticators, and avoids touching OS keychains from embedded webviews. Mobile still requires real-device checks (Android Credential Manager / Chrome Custom Tabs and iOS `ASWebAuthenticationSession` or associated-domain passkeys).
