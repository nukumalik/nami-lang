fn main() {
    let mut nums: Vec<i64> = Vec::new();
    let n: i64 = 500_000;
    for i in 0..n {
        nums.push(i);
    }
    let evens: Vec<i64> = nums.into_iter().filter(|x| x % 2 == 0).collect();
    let scaled: Vec<i64> = evens.into_iter().map(|x| x * 3 + 1).collect();
    let sum: i64 = scaled.into_iter().sum();
    println!("{sum}");
}
