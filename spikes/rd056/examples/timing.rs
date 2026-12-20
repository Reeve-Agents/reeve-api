use std::time::Instant;
fn main() {
    let guest = "(module (func (export \"run\") (result i32) i32.const 0))";
    let mut micros = Vec::new();
    for _ in 0..20 {
        let start = Instant::now();
        rd056_wasm_isolation::run_wasi(guest).unwrap();
        micros.push(start.elapsed().as_micros());
    }
    micros.sort_unstable();
    println!("median_us={}", (micros[9] + micros[10]) / 2);
}
