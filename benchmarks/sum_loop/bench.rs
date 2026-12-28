fn main() {
    let mut sum: i64 = 0;
    for i in 0_i64..100_000_000 {
        sum += (i * 3 + 1) % 97;
    }
    println!("{sum}");
}
