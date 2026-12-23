fn main() {
    let mut checksum: i64 = 0;
    for round in 0..3_i64 {
        let mut nums: Vec<i64> = Vec::new();
        for i in 0..200_000_i64 {
            nums.push(i + round);
        }
        while let Some(v) = nums.pop() {
            checksum += v % 97;
        }
    }
    let mut strs: Vec<String> = Vec::new();
    for i in 0..50_000_i64 {
        strs.push(format!("item_{i}"));
    }
    while let Some(s) = strs.pop() {
        checksum += s.len() as i64;
    }
    println!("{checksum}");
}
