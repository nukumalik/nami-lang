fn main() {
    let pi: f64 = 3.14159;
    let mut last = String::new();
    for i in 0_i64..100000 {
        last = format!("{:06}:{:04x}:{:.2}", i, i, pi);
    }
    println!("{}", last);
}
