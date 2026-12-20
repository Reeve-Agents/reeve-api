use reeve_receipts::merkle::merkle_root;
use serde::Deserialize;
use sha2::{Digest, Sha256};

#[derive(Deserialize)]
struct Vector {
    count: usize,
    root: String,
}

#[test]
fn roots_match_typescript_vectors_for_empty_odd_even_and_thousand() {
    let vectors: Vec<Vector> = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/06-design/rnd/fixtures/merkle-vectors.json"
    )))
    .unwrap();
    assert_eq!(
        vectors.iter().map(|v| v.count).collect::<Vec<_>>(),
        [0, 1, 9, 10, 1000]
    );
    for vector in vectors {
        let leaves: Vec<[u8; 32]> = (0..vector.count)
            .map(|i| Sha256::digest(format!("synthetic receipt {i}").as_bytes()).into())
            .collect();
        let actual: String = merkle_root(&leaves)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(actual, vector.root, "{} leaves", vector.count);
    }
}
