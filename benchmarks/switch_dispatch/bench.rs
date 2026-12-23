fn classify(n: i64) -> i64 {
    match n {
        0 => 1,
        1 => 3,
        2 => 7,
        3 => 13,
        4 => 21,
        5 => 31,
        6 => 43,
        _ => 5,
    }
}

fn main() {
    let mut acc: i64 = 0;
    for i in 0_i64..2000000 {
        acc += classify(i % 8);
    }
    println!("{}", acc);
}
