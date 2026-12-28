use serde_json::Value;

fn main() {
    let payload = r#"{"name":"Nami","version":2,"fast":true,"tags":["typed","arc","native"],"nested":{"a":10,"b":20,"c":30}}"#;
    let mut checksum: i64 = 0;
    let mut last_len: usize = 0;
    for _ in 0..50_000 {
        let doc: Value = serde_json::from_str(payload).unwrap();
        checksum += doc["version"].as_i64().unwrap_or(0);
        checksum += doc["nested"]["a"].as_i64().unwrap_or(0);
        checksum += doc["nested"]["c"].as_i64().unwrap_or(0);
        checksum += doc["tags"].as_array().map(|a| a.len() as i64).unwrap_or(0);
        let out = serde_json::to_string(&doc).unwrap();
        last_len = out.len();
    }
    println!("{checksum} {last_len}");
}
