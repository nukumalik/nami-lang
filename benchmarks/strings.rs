fn make_greeting(name: &str, n: i64) -> String {
    let mut msg = format!("Hello, {name} #{n}");
    msg = format!("{msg}!");
    msg
}

fn main() {
    let mut last = String::new();
    for i in 0_i64..200_000 {
        let g = make_greeting("Nami", i);
        last = g;
    }
    println!("{last}");
}
