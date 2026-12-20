//! Merkle roots compatible with the TypeScript receipt package for 32-byte hashes.
use sha2::{Digest, Sha256};

/// Hash ordered receipt digests, duplicating the last node at odd levels.
/// Empty input hashes empty bytes. Inputs are fixed-size binary digests to reject malformed hex.
pub fn merkle_root(leaves: &[[u8; 32]]) -> [u8; 32] {
    if leaves.is_empty() {
        return Sha256::digest([]).into();
    }
    let mut level: Vec<[u8; 32]> = leaves
        .iter()
        .map(|leaf| Sha256::digest(leaf).into())
        .collect();
    while level.len() > 1 {
        level = level
            .chunks(2)
            .map(|pair| {
                let right = pair.get(1).unwrap_or(&pair[0]);
                let mut h = Sha256::new();
                h.update(pair[0]);
                h.update(right);
                h.finalize().into()
            })
            .collect();
    }
    level[0]
}
