use regex::Regex;

fn main() {
    let pattern = r"[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}";
    let sample = "contact alice.smith@example.com or bob+dev@nami-lang.org, ignore bad@, ok: carol@sub.domain.io; end.";
    let re = Regex::new(pattern).unwrap();
    let mut total_matches: i64 = 0;
    let mut total_len: i64 = 0;
    for _ in 0..5000 {
        if re.is_match(sample) {
            total_matches += 1;
        }
        for m in re.find_iter(sample) {
            total_len += m.as_str().len() as i64;
        }
    }
    println!("{total_matches} {total_len}");
}
