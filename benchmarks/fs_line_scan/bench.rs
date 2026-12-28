use std::fs;
use std::process;

fn main() {
    let content = match fs::read_to_string("/tmp/nami_bench_lines.txt") {
        Ok(s) => s,
        Err(e) => {
            println!("{e}");
            process::exit(1);
        }
    };
    let mut matched: i64 = 0;
    let mut total_bytes: i64 = 0;
    for line in content.split('\n') {
        if !line.is_empty() {
            total_bytes += line.len() as i64;
            if line.contains("ERROR") {
                matched += 1;
            }
        }
    }
    println!("{matched} {total_bytes}");
}
