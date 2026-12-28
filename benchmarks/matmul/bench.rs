fn main() {
    let n: usize = 200;
    let sz = n * n;
    let mut a = vec![0.0_f64; sz];
    let mut b = vec![0.0_f64; sz];
    let mut c = vec![0.0_f64; sz];
    for i in 0..n {
        for j in 0..n {
            a[i * n + j] = ((i * 17 + j * 31) % 100) as f64 / 100.0;
            b[i * n + j] = ((i * 29 + j * 13) % 100) as f64 / 100.0;
        }
    }
    for i in 0..n {
        let row_a = i * n;
        for k in 0..n {
            let aik = a[row_a + k];
            let row_b = k * n;
            for j in 0..n {
                c[row_a + j] += aik * b[row_b + j];
            }
        }
    }
    let mut sum = 0.0_f64;
    for v in &c {
        sum += *v;
    }
    println!("{sum:.4}");
}
