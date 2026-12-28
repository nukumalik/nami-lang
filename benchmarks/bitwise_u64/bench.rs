fn main() {
    let mut h: u64 = 14695981039346656037;
    let prime: u64 = 1099511628211;
    let mask: u64 = 0xff;
    for i in 0u64..5000000u64 {
        let b = (i.wrapping_mul(131).wrapping_add(17)) & mask;
        h = (h ^ b).wrapping_mul(prime);
        h = h ^ (h >> 32);
    }
    println!("{h:016x}");
}
