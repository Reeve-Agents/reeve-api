# RQ-007: 3D product model spike with wgpu, Bevy and glTF (T-RD-017)

Measured on 2026-12-20 and 2026-12-21 on a MacBook Pro (Apple M5, 16 GB RAM, macOS 26.5.1, `aarch64-apple-darwin`). Status: **partial (laptop, web and phone Chrome done; a native Android build is still not made)** (see Phone run). Spike source lives in `spikes/t-rd-017-3d/` outside npm workspaces.

Plain words: showing one turnable 3D product model (a CC0 water bottle, 8.55 MiB) directly with `wgpu` + `gltf` uses about 215 MiB on Mac desktop (4.18 MiB binary) and 182 MiB in a Chrome WebGPU tab (1.15 MiB gzipped app download, plus the model). Using Bevy `DefaultPlugins` out of the box triples memory to 596 MiB on Mac desktop (56.70 MiB binary) and 421 MiB in a Chrome tab (10.21 MiB gzipped app download), so direct `wgpu` (or a stripped custom renderer) is far safer for low-end phones. All four core licences allow closed-source and paid use subject to notices.

## Pinned versions and model

- Toolchain: `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `wasm-bindgen 0.2.129`, Google Chrome `155.0.8059.40`.
- `wgpu-viewer`: `wgpu = "=31.0.1"`, `winit = "=0.30.13"`, `gltf = "=1.4.1"`, `glam = "=0.34.3"`, `bytemuck = "=1.25.2"`, `image = "=0.25.10"`.
- `bevy-viewer`: `bevy = "=0.20.1"` (`default-features = true`, resolves `wgpu 30.0.2`, `gltf 1.4.1`, `winit 0.30.13`).
- Model asset: `WaterBottle.glb` (`8,966,700 B` / `8.55 MiB`, `8,607.1 KiB` gzipped, `13,530` indices) from Khronos `glTF-Sample-Assets`, fetched via `spikes/t-rd-017-3d/fetch-model.sh` (not committed).

## Licences

- **Bevy (`0.20.1`, 2026-10-28):** `MIT OR Apache-2.0`. Permissive; closed-source and paid use allowed with licence notices (`DefaultPlugins` pulls audio, UI and font crates unless trimmed).
- **wgpu (`31.0.1`, 2026-12-05):** `MIT OR Apache-2.0`. Permissive; closed-source and paid use allowed with licence notices.
- **glTF loader (`gltf 1.4.1`, 2024-05-10):** `MIT OR Apache-2.0`. Permissive; closed-source and paid use allowed with licence notices.
- **Windowing (`winit 0.30.13`, 2026-03-02):** `Apache-2.0`. Permissive; closed-source and paid use allowed with notices.
- **Model asset (`WaterBottle.glb`, Khronos `glTF-Sample-Assets`):** `Creative Commons Zero v1.0 Universal (CC0-1.0)`. Public domain dedication; free for commercial use without attribution.

## Measurements (5 runs each, median and min-max spread)

| Device | Build | Idle MB | Peak MB | Download KB | Package MB | Cold start ms | Frame rate FPS | Notes |
|---|---|---|---|---|---|---|---|---|
| MacBook Pro M5 16 GB | wgpu + gltf macOS (Metal) | 215.0 (215.0-216.0) | 215.0 (215.0-216.0) | n/a | 4.18 bin / 12.73 .app / 10.55 .dmg | 212.8 (207.1-214.9) | 120.1 (120.0-120.1) | `.app`/`.dmg` include 8.55 MiB `.glb` |
| MacBook Pro M5 16 GB (`taskpolicy -b`) | wgpu + gltf macOS (Metal) | 215.0 (215.0-216.0) | 215.0 (215.0-218.0) | n/a | 4.18 bin / 12.73 .app / 10.55 .dmg | 448.7 (435.0-485.2) | 120.0 (104.2-120.0) | Throttled to efficiency cores |
| MacBook Pro M5 16 GB | wgpu + gltf Chrome (WebGPU) | 182.0 tab (168.0-183.0); 283.0 GPU; 804.0 total | 182.0 tab (171.0-183.0); 283.0 GPU; 804.0 total | 1182.5 code + 8607.1 model (gzip) | n/a (web) | 305.8 (301.7-325.4) | 120.0 (120.0-120.0) | Raw app shell 4065.6 KiB; 20 mouse drags |
| MacBook Pro M5 16 GB (CPU 4x) | wgpu + gltf Chrome (WebGPU) | 179.0 tab (178.0-180.0); 284.0 GPU; 803.0 total | 181.0 tab (180.0-183.0); 284.0 GPU; 803.0 total | 1182.5 code + 8607.1 model (gzip) | n/a (web) | 796.7 (719.7-1093.8) | 120.3 (120.1-120.5) | `Emulation.setCPUThrottlingRate(4)` |
| MacBook Pro M5 16 GB | wgpu + gltf Chrome (WebGL2) | 186.0 tab (183.0-188.0); 263.0 GPU; 793.0 total | 189.0 tab (186.0-190.0); 293.0 GPU; 823.0 total | 1182.5 code + 8607.1 model (gzip) | n/a (web) | 346.8 (344.4-371.5) | 120.0 (120.0-120.0) | `?backend=webgl` fallback |
| MacBook Pro M5 16 GB (CPU 4x) | wgpu + gltf Chrome (WebGL2) | 185.0 tab (182.0-186.0); 295.0 GPU; 821.0 total | 188.0 tab (185.0-188.0); 295.0 GPU; 821.0 total | 1182.5 code + 8607.1 model (gzip) | n/a (web) | 883.8 (874.3-937.2) | 120.0 (119.5-120.4) | `Emulation.setCPUThrottlingRate(4)` |
| MacBook Pro M5 16 GB | Bevy 0.20 macOS (Metal) | 596.0 (589.0-598.0) | 597.0 (590.0-599.0) | n/a | 56.70 bin / 65.25 .app / 28.33 .dmg | 291.2 (267.6-398.7) | 120.4 (69.5-122.0) | `DefaultPlugins`; `.app`/`.dmg` include `.glb` |
| MacBook Pro M5 16 GB (`taskpolicy -b`) | Bevy 0.20 macOS (Metal) | 593.0 (592.0-595.0) | 594.0 (593.0-596.0) | n/a | 56.70 bin / 65.25 .app / 28.33 .dmg | 440.6 (169.9-556.2) | 120.1 (99.7-124.4) | Throttled; `setup()` log 440.6 ms |
| MacBook Pro M5 16 GB | Bevy 0.20 Chrome (WebGL2) | 421.0 tab (417.0-423.0); 462.0 GPU; 1227.0 total | 430.0 tab (428.0-431.0); 462.0 GPU; 1229.0 total | 10457.5 code + 8607.1 model (gzip) | n/a (web) | 478.9 (448.1-502.7) | 118.9 (117.9-120.8) | Raw app shell 61564.3 KiB; 20 mouse drags |
| MacBook Pro M5 16 GB (CPU 4x) | Bevy 0.20 Chrome (WebGL2) | 431.0 tab (418.0-432.0); 453.0 GPU; 1226.0 total | 432.0 tab (427.0-440.0); 453.0 GPU; 1226.0 total | 10457.5 code + 8607.1 model (gzip) | n/a (web) | 1373.4 (1295.1-1383.7) | 129.0 (124.3-146.0) | `Emulation.setCPUThrottlingRate(4)` |
| Infinix GT 30 (Android 16) | wgpu + gltf Chrome 158 (WebGPU) | 155.6 tab (154.8-155.9); 349.3 GPU | 164.2 tab (163.8-164.8) | 12823.0 raw (code + model, not compressed) | n/a (web) | 947.1 (858.6-960.3) | 60.2 (60.1-60.3) | Over the USB bridge; 20 touch drags; 0 frames over 33 ms in 980-986 |
| Infinix GT 30 (Android 16) | wgpu + gltf Chrome 158 (WebGL2) | 161.5 tab (161.1-162.7); 359.3 GPU | 169.4 tab (169.3-169.5) | 12823.0 raw (code + model, not compressed) | n/a (web) | 1227.7 (1095.2-1377.7) | 59.8 (58.4-60.4) | `?backend=webgl` fallback; 0 to 1 frames over 33 ms |
| Infinix GT 30 (Android 16) | Bevy 0.20 Chrome 158 (WebGL2) | 400.0 tab (398.2-405.0); 758.1 GPU | 409.4 tab (407.5-414.6) | 70322.2 raw (code + model, not compressed) | n/a (web) | 1949.1 (1731.8-1957.1) | 55.9 (27.0-62.1) | 28-37 frames over 33 ms of about 900; slowest single frame 33.7-83.4 ms |

## Phone run (2026-12-21)

Hans allowed Chrome on the phone for this one web build (the same use as in the baseline run), so no app was installed. The existing web builds were served from the laptop on `127.0.0.1` and shown on the phone through the USB bridge (`adb reverse`), opened in Chrome and measured over DevTools (`spikes/phone-android/measure-3d-web.mjs`, 5 runs per build, a fresh tab per run, cache off, tab closed after each run). No public tunnel, no hosting, no screenshots. The bridge and the laptop server were removed afterwards.

- **Frame time:** wgpu on WebGPU held the phone screen rate every run: 60.2 FPS while dragging, frame time p50 and p95 both 16.7 ms, 0 frames over 33 ms in about 980 frames. The WebGL2 fallback was the same (59.8 FPS, 0 to 1 slow frames), only slower to start (1228 ms against 947 ms).
- **Bevy:** the default Bevy build runs, but it drops frames: p95 33.4 ms, 28 to 37 slow frames per run, one frame of 83 ms, and the rate it reports itself varied from 27 to 62 FPS between runs. It also needs 1949 ms to start and 70 MiB of raw download.
- **Memory:** Android PSS (`dumpsys meminfo`) of the tab process and of Chrome's graphics process. wgpu uses about 156 MiB in the tab plus 349 MiB in the graphics process; Bevy about 400 MiB plus 758 MiB. On this phone the graphics process is bigger than on the laptop, so the tab number alone understates the cost of 3D. "Peak" is the tab after the drags (the graphics process was not larger after dragging).
- **Not comparable with the laptop rows:** the phone numbers are PSS, the laptop numbers are `footprint`, and the download column here is the raw bytes (the laptop server compressed them). The phone also caps drawing at 60 FPS while the laptop showed 120. Total Chrome memory is not quoted because it includes the owner's other open tabs.
- **Not measured:** the native Android port (still no `.apk` of the 3D spike), sustained heat over minutes, and a stripped Bevy build.

## Method and problems hit

- **Memory (`footprint`):** Measured with macOS `footprint -p <pid> --noCategories` (`phys_footprint`), matching `baseline.md` and `dioxus-spike.md`. Idle is sampled 3 seconds after the first rendered 3D frame; peak is the maximum across 20 pointer-drag rotations in Chrome (or 3 seconds of continuous rotation on native). Chrome reports the tab renderer, Chrome's shared GPU process, and the full Chrome process tree separately.
- **Cold start:** Time from navigation (web) or process spawn (native) until `WaterBottle.glb` finishes loading and the first frame renders. Note: native `taskpolicy -b` Bevy reported from `Startup` (`440.6 ms`), while plain native Bevy was also timed from process spawn (`291.2 ms`).
- **Problems hit:**
  1. `wgpu 31` / `glam 0.34` breaking changes: `RenderPipelineDescriptor.multiview_mask`, `TextureDescriptor.texture_binding_view_dimension`, `DepthStencilState.depth_write_enabled: Option<bool>`, `CurrentSurfaceTexture`, `queue.present(frame)`, and `glam::camera::rh::{view,proj::directx}`.
  2. Bevy `AssetPlugin` resolves relative paths against the executable directory unless `BEVY_ASSET_ROOT` is set on native, and loading both `Handle<Gltf>` and `Handle<WorldAsset>` fetched `WaterBottle.glb` twice over `Cache-Control: no-store`; switching to a single `Handle<WorldAsset>` fixed the duplicate download.
  3. Model size: `WaterBottle.glb` alone is `8.55 MiB`, dominating web download bytes; production listings should compress textures (KTX2/WebP) and cap file size per `T-AS-009`.

## Reproduce

```bash
cd spikes/t-rd-017-3d
./fetch-model.sh
cd wgpu-viewer && cargo build --release && cargo build --release --target wasm32-unknown-unknown
wasm-bindgen --out-dir dist --out-name reeve_wgpu_spike --target web target/wasm32-unknown-unknown/release/reeve-wgpu-spike.wasm
cp web/index.html dist/index.html && cp ../assets/WaterBottle.glb dist/WaterBottle.glb
cd .. && ./wgpu-viewer/target/release/reeve-wgpu-spike

cd bevy-viewer && cargo build --release && cargo build --release --target wasm32-unknown-unknown
mkdir -p dist/assets && wasm-bindgen --out-dir dist --out-name reeve_bevy_spike --target web target/wasm32-unknown-unknown/release/reeve-bevy-spike.wasm
cp web/index.html dist/index.html && cp ../assets/WaterBottle.glb dist/assets/WaterBottle.glb
cd .. && BEVY_ASSET_ROOT="$PWD" ./bevy-viewer/target/release/reeve-bevy-spike
```

Phone web run (needs the `dist` folders from above, `adb`, Node 22):

```bash
cd spikes/t-rd-017-3d/wgpu-viewer/dist && python3 -m http.server 4183 --bind 127.0.0.1 &
adb reverse tcp:4183 tcp:4183
adb shell am start -a android.intent.action.VIEW -d "http://localhost:4183/" -p com.android.chrome
adb forward tcp:9333 localabstract:chrome_devtools_remote
node spikes/phone-android/measure-3d-web.mjs --url "http://localhost:4183/?backend=auto" --runs 5
adb forward --remove tcp:9333 && adb reverse --remove-all
```
