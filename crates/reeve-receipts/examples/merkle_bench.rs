//! Local-only synthetic measurement; does not read receipts or use a network.
use reeve_receipts::merkle::merkle_root;
use sha2::{Digest, Sha256};
use std::{hint::black_box, time::Instant};

fn main() {
    let leaves: Vec<[u8; 32]> = (0..1000)
        .map(|i| Sha256::digest(format!("synthetic receipt {i}").as_bytes()).into())
        .collect();
    let root = merkle_root(&leaves);
    let hex: String = root.iter().map(|b| format!("{b:02x}")).collect();
    let mut samples = Vec::new();
    for _ in 0..101 {
        let start = Instant::now();
        black_box(merkle_root(black_box(&leaves)));
        samples.push(start.elapsed().as_nanos());
    }
    samples.sort_unstable();
    println!("leaves=1000 runs=101 median_ns={} root={hex}", samples[50]);
}
