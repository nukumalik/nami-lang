use std::collections::HashMap;

fn main() {
    let mut m: HashMap<String, i64> = HashMap::new();
    let n: i64 = 200_000;
    for i in 0..n {
        m.insert(format!("k{i}"), i);
    }
    let mut sum: i64 = 0;
    for i in 0..n {
        let k = format!("k{i}");
        if let Some(v) = m.get(&k) {
            sum += *v;
        }
    }
    let mut i: i64 = 0;
    while i < n {
        let k = format!("k{i}");
        m.remove(&k);
        i += 2;
    }
    println!("{sum} {}", m.len());
}
