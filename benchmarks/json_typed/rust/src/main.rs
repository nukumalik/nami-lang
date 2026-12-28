use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
struct Nested {
    a: i64,
    b: i64,
    c: i64,
}

#[derive(Deserialize, Serialize)]
struct Payload {
    name: String,
    version: i64,
    fast: bool,
    tags: Vec<String>,
    nested: Nested,
}

fn main() {
    let raw = r#"{"name":"Nami","version":2,"fast":true,"tags":["typed","arc","native"],"nested":{"a":10,"b":20,"c":30}}"#;
    let mut checksum: i64 = 0;
    let mut last_len: usize = 0;
    for _ in 0..50_000 {
        let doc: Payload = serde_json::from_str(raw).unwrap();
        checksum += doc.version + doc.nested.a + doc.nested.c + doc.tags.len() as i64;
        let out = serde_json::to_string(&doc).unwrap();
        last_len = out.len();
    }
    println!("{checksum} {last_len}");
}
