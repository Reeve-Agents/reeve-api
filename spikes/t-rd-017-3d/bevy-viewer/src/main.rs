use bevy::{
    asset::LoadState,
    diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin},
    input::mouse::AccumulatedMouseMotion,
    prelude::*,
    window::WindowResolution,
};

#[derive(Component)]
struct Turntable;

#[derive(Resource)]
struct BenchState { handle: Handle<WorldAsset>, ready: bool, frames: u64, drags: u32, t0_ms: f64, last_log_ms: f64 }

fn now_ms() -> f64 {
    #[cfg(target_arch = "wasm32")]
    { web_sys::window().and_then(|w| w.performance()).map(|p| p.now()).unwrap_or(0.0) }
    #[cfg(not(target_arch = "wasm32"))]
    { static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new(); T0.get_or_init(std::time::Instant::now).elapsed().as_secs_f64() * 1000.0 }
}

fn setup(mut commands: Commands, assets: Res<AssetServer>) {
    let handle: Handle<WorldAsset> = assets.load(GltfAssetLabel::Scene(0).from_asset("WaterBottle.glb"));
    let now = now_ms();
    commands.insert_resource(BenchState { handle: handle.clone(), ready: false, frames: 0, drags: 0, t0_ms: now, last_log_ms: now });
    commands.spawn((WorldAssetRoot(handle), Transform::from_scale(Vec3::splat(6.0)), Turntable));
    commands.spawn((DirectionalLight { illuminance: 10_000.0, ..default() }, Transform::from_xyz(3.0, 5.0, 4.0).looking_at(Vec3::ZERO, Vec3::Y)));
    commands.spawn((Camera3d::default(), Transform::from_xyz(0.0, 0.35, 2.5).looking_at(Vec3::ZERO, Vec3::Y)));
}

fn update(
    time: Res<Time>, buttons: Res<ButtonInput<MouseButton>>, motion: Res<AccumulatedMouseMotion>,
    touches: Res<Touches>, assets: Res<AssetServer>, diag: Res<DiagnosticsStore>,
    mut state: ResMut<BenchState>, mut q: Query<&mut Transform, With<Turntable>>,
) {
    state.frames += 1;
    let dragging = buttons.pressed(MouseButton::Left) || touches.iter().next().is_some();
    for mut tr in &mut q {
        if dragging && motion.delta != Vec2::ZERO {
            tr.rotate_y(motion.delta.x * 0.01); tr.rotate_x(motion.delta.y * 0.01); state.drags += 1;
        } else { tr.rotate_y(0.6 * time.delta_secs()); }
    }
    let now = now_ms();
    if !state.ready && matches!(assets.get_load_state(&state.handle), Some(LoadState::Loaded)) {
        state.ready = true; let ready = now - state.t0_ms;
        #[cfg(not(target_arch = "wasm32"))] println!("READY_MS={ready:.2}");
        #[cfg(target_arch = "wasm32")] if let Some(el) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("status")) {
            let _ = el.set_attribute("data-ready-ms", &format!("{ready:.2}")); let _ = el.set_attribute("data-backend", "Bevy");
            el.set_text_content(Some(&format!("Ready in {ready:.0} ms | Drag to rotate")));
        }
    }
    if now - state.last_log_ms >= 500.0 {
        state.last_log_ms = now;
        let fps = diag.get(&FrameTimeDiagnosticsPlugin::FPS).and_then(|d| d.smoothed()).unwrap_or(0.0);
        #[cfg(not(target_arch = "wasm32"))] println!("FPS={fps:.1} FRAMES={} DRAGS={}", state.frames, state.drags);
        #[cfg(target_arch = "wasm32")] if let Some(el) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("status")) {
            let _ = el.set_attribute("data-fps", &format!("{fps:.1}")); let _ = el.set_attribute("data-frames", &state.frames.to_string()); let _ = el.set_attribute("data-drags", &state.drags.to_string());
            el.set_text_content(Some(&format!("Bevy | {fps:.1} FPS | {} drags", state.drags)));
        }
    }
}

fn main() {
    #[cfg(target_arch = "wasm32")] console_error_panic_hook::set_once();
    let _ = now_ms();
    let asset_dir = if std::path::Path::new("assets/WaterBottle.glb").exists() { "assets" } else if std::path::Path::new("../assets/WaterBottle.glb").exists() { "../assets" } else { "assets" };
    App::new()
        .add_plugins((
            DefaultPlugins
                .set(WindowPlugin { primary_window: Some(Window { title: "Reeve 3D Preview (Bevy + glTF)".into(), resolution: WindowResolution::new(640, 480), canvas: Some("#canvas".into()), ..default() }), ..default() })
                .set(AssetPlugin { file_path: asset_dir.to_string(), ..default() }),
            FrameTimeDiagnosticsPlugin::default(),
        ))
        .add_systems(Startup, setup).add_systems(Update, update).run();
}
