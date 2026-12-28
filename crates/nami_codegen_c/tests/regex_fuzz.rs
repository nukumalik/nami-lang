use std::process::Command;

/// Deterministic zero-dependency C11 fuzz harness for the Pike VM regex engine.
/// Exercises:
/// - Invalid UTF-8 byte sequences (truncated, overlong, surrogates, > U+10FFFF, 0xFE/0xFF)
/// - Adversarial patterns ((a*)*, ((a{100}){100}){100}, nesting > 64, groups > 32,
///   unclosed [, [:invalid:], trailing \, (?<=a), (?i), (?<name>a), overflow {9999...})
/// - Embedded NUL bytes via length-based (const uint8_t*, size_t) API
/// - 25,000 PRNG-mutated (pattern, input) pairs
/// - Verifies ARC_LIVE=0 and (when supported by cc) ASan + UBSan clean.
#[test]
fn pike_vm_deterministic_fuzz_harness() {
    let src = r#"
import { match } from "std/regex"
function main(): void {
  const [ok, err] = match("a", "a")
  if (err != null) {
    return
  }
  if (ok) {
    return
  }
}
"#;
    let program = nami_parser::parse(src).unwrap();
    nami_types::check(&program).unwrap();
    let mut c = nami_codegen_c::emit_c(&program).unwrap();

    // Replace the generated main() with our deterministic fuzz driver.
    let main_marker = "int main(int _nami_argc, char** _nami_argv) {";
    let main_pos = c
        .find(main_marker)
        .expect("generated C should contain main()");
    c.truncate(main_pos);

    let fuzz_driver = r#"
static uint64_t fuzz_state = UINT64_C(0x9E3779B97F4A7C15);
static uint64_t fuzz_next(void) {
    uint64_t x = fuzz_state;
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    fuzz_state = x;
    return x * UINT64_C(2685821657736338717);
}

static void fuzz_case(const uint8_t* pat, size_t plen, const uint8_t* inp, size_t ilen, bool expect_err) {
    nami_rx_prog_t prog;
    const char* err = NULL;
    bool ok = nami_rx_compile(pat, plen, &prog, &err);
    if (expect_err && ok) {
        fprintf(stderr, "fuzz: expected compile error for adversarial pattern\n");
        nami_rx_prog_free(&prog);
        exit(2);
    }
    if (!ok) return;
    size_t ms = 0, me = 0;
    (void)nami_rx_exec(&prog, inp, ilen, 0, &ms, &me);
    if (ms > ilen || me > ilen || ms > me) {
        fprintf(stderr, "fuzz: out-of-bounds match [%zu, %zu) on len %zu\n", ms, me, ilen);
        nami_rx_prog_free(&prog);
        exit(3);
    }
    nami_rx_prog_free(&prog);
}

int main(void) {
    /* 1. Adversarial patterns that must deterministically fail compile */
    const char* must_fail[] = {
        "((a{100}){100}){100}",
        "a{99999999999999999999}",
        "a{5,2}",
        "[abc",
        "[[:invalid:]]",
        "trailing\\",
        "(?<=a)b",
        "(?<!a)b",
        "(?=a)b",
        "(?!a)b",
        "(?<name>a)",
        "(?i)abc",
        "(a)\\1",
        "unclosed(group",
        "extra)paren",
        "[z-a]"
    };
    const uint8_t sample_inp[] = { 'a', 'b', 'c', 0x00, 'd', 'e', 'f', 0xEF, 0xBF, 0xBD };
    for (size_t i = 0; i < sizeof(must_fail) / sizeof(must_fail[0]); i++) {
        fuzz_case((const uint8_t*)must_fail[i], strlen(must_fail[i]), sample_inp, sizeof(sample_inp), true);
    }

    /* Nesting depth > 64 must fail */
    char deep_pat[200];
    size_t dp = 0;
    for (int i = 0; i < 65; i++) deep_pat[dp++] = '(';
    deep_pat[dp++] = 'a';
    for (int i = 0; i < 65; i++) deep_pat[dp++] = ')';
    deep_pat[dp] = '\0';
    fuzz_case((const uint8_t*)deep_pat, dp, sample_inp, 3, true);

    /* Capturing groups > 32 must fail */
    char grp_pat[200];
    size_t gp = 0;
    for (int i = 0; i < 33; i++) { grp_pat[gp++] = '('; grp_pat[gp++] = 'a'; grp_pat[gp++] = ')'; }
    grp_pat[gp] = '\0';
    fuzz_case((const uint8_t*)grp_pat, gp, sample_inp, 3, true);

    /* Pattern > 4096 bytes must fail */
    uint8_t huge_pat[4097];
    memset(huge_pat, 'a', sizeof(huge_pat));
    fuzz_case(huge_pat, sizeof(huge_pat), sample_inp, 3, true);

    /* 2. Valid adversarial & UTF-8 quirk patterns */
    const char* tricky[] = {
        "(a*)*",
        "(?:)*",
        "(|a)+",
        "(?:^)*",
        "[]a]",
        "[^]a]",
        "[-a]",
        "[a-]",
        "^ERROR:.*",
        "a|ab",
        "<.*?>",
        "a{0}",
        "a{0,0}",
        "a{1,3}?",
        "\\0+",
        "[\\d\\D]"
    };
    const uint8_t bad_utf8[] = {
        0xC0, 0xAF,                         /* overlong '/' */
        0xE0, 0x80, 0xAF,                   /* overlong 3-byte */
        0xED, 0xA0, 0x80,                   /* surrogate U+D800 */
        0xED, 0xBF, 0xBF,                   /* surrogate U+DFFF */
        0xF4, 0x90, 0x80, 0x80,             /* > U+10FFFF */
        0xFE, 0xFF,                         /* invalid lead bytes */
        0xE2, 0x82,                         /* truncated 3-byte */
        0xF0, 0x9F, 0x9A,                   /* truncated 4-byte emoji */
        0x00, 'a', 0x00, 'b',               /* embedded NUL bytes */
        0xF0, 0x9F, 0x9A, 0x80              /* valid U+1F680 rocket */
    };
    for (size_t i = 0; i < sizeof(tricky) / sizeof(tricky[0]); i++) {
        fuzz_case((const uint8_t*)tricky[i], strlen(tricky[i]), bad_utf8, sizeof(bad_utf8), false);
    }

    /* 3. Embedded NUL byte matching via length-based API */
    {
        nami_rx_prog_t prog;
        const char* err = NULL;
        const uint8_t pat_nul[] = { 'a', '\\', '0', 'b' };
        const uint8_t inp_nul[] = { 'x', 'a', 0x00, 'b', 'y' };
        if (!nami_rx_compile(pat_nul, sizeof(pat_nul), &prog, &err)) {
            fprintf(stderr, "fuzz: failed to compile NUL pattern: %s\n", err ? err : "?");
            exit(4);
        }
        size_t ms = 0, me = 0;
        if (!nami_rx_exec(&prog, inp_nul, sizeof(inp_nul), 0, &ms, &me) || ms != 1 || me != 4) {
            fprintf(stderr, "fuzz: NUL match mismatch [%zu, %zu)\n", ms, me);
            nami_rx_prog_free(&prog);
            exit(5);
        }
        nami_rx_prog_free(&prog);
    }

    /* 4. 25,000 PRNG-mutated (pattern, input) pairs including malformed UTF-8 */
    static const char alphabet[] = "ab0123.*+?^$|()[]{}<>:-_\\dwsDWS!\xEF\xBF\xBD\xFF\xFE\xC0\xED";
    const size_t alpha_len = sizeof(alphabet) - 1;
    uint8_t pbuf[64];
    uint8_t ibuf[64];
    for (int iter = 0; iter < 25000; iter++) {
        size_t plen = (size_t)(fuzz_next() % 32);
        size_t ilen = (size_t)(fuzz_next() % 48);
        for (size_t j = 0; j < plen; j++) {
            pbuf[j] = (uint8_t)alphabet[fuzz_next() % alpha_len];
        }
        for (size_t j = 0; j < ilen; j++) {
            if ((fuzz_next() & 3u) == 0) {
                ibuf[j] = (uint8_t)(fuzz_next() & 0xFFu);
            } else {
                ibuf[j] = (uint8_t)alphabet[fuzz_next() % alpha_len];
            }
        }
        fuzz_case(pbuf, plen, ibuf, ilen, false);
    }

#ifdef NAMI_ARC_DEBUG
    fprintf(stderr, "ARC_LIVE=%lld\n", (long long)nami_arc_live);
#endif
    return 0;
}
"#;
    c.push_str(fuzz_driver);

    let tmp_dir = std::env::temp_dir();
    let stamp = std::process::id();
    let c_path = tmp_dir.join(format!("nami_regex_fuzz_{stamp}.c"));
    let bin_path = tmp_dir.join(format!("nami_regex_fuzz_{stamp}"));
    std::fs::write(&c_path, &c).unwrap();

    // Try compiling with ASan + UBSan first; fall back without sanitizers if unsupported.
    let san_status = Command::new("cc")
        .args([
            "-O2",
            "-std=c11",
            "-fsanitize=address,undefined",
            "-fno-omit-frame-pointer",
            "-DNAMI_ARC_DEBUG",
            "-o",
        ])
        .arg(&bin_path)
        .arg(&c_path)
        .arg("-lm")
        .status();

    let compiled_ok = match san_status {
        Ok(s) if s.success() => true,
        _ => Command::new("cc")
            .args(["-O2", "-std=c11", "-DNAMI_ARC_DEBUG", "-o"])
            .arg(&bin_path)
            .arg(&c_path)
            .arg("-lm")
            .status()
            .expect("cc should compile regex fuzz harness")
            .success(),
    };
    assert!(compiled_ok, "failed to compile regex fuzz harness");

    let mut run_cmd = Command::new(&bin_path);
    #[cfg(target_os = "android")]
    run_cmd.env("ASAN_OPTIONS", "detect_leaks=0");
    let output = run_cmd.output().expect("run regex fuzz harness");
    let _ = std::fs::remove_file(&c_path);
    let _ = std::fs::remove_file(&bin_path);

    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    assert!(output.status.success(), "fuzz harness failed: {stderr}");
    assert_eq!(stderr, "ARC_LIVE=0", "unexpected stderr/leak: {stderr}");
}
