fn main() {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() == Some("--web") {
        let port = args.next().and_then(|s| s.parse().ok()).unwrap_or(4173);
        let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
        rt.block_on(reeve_tauri_spike_lib::run_web(port));
    } else {
        reeve_tauri_spike_lib::run();
    }
}
