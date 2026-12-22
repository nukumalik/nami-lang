use super::*;
use nami_parser::parse;
use nami_types::check;

#[test]
fn emits_c_for_hello_nm() {
    let src = r#"
function add(a: int, b: int): int {
  return a + b
}

function main(): void {
  const sum = add(10, 32)
  println(sum)
}
"#;
    let program = parse(src).unwrap();
    check(&program).unwrap();
    let c = emit_c(&program).unwrap();
    assert!(c.contains("int64_t nami_fn_add(int64_t a, int64_t b);"));
    assert!(c.contains("int main(int _nami_argc, char** _nami_argv) {"));
    assert!(c.contains("const int64_t sum = nami_fn_add(INT64_C(10), INT64_C(32));"));
    assert!(c.contains("printf(\"%\" PRId64 \"\\n\", sum);"));
    assert!(c.contains("return 0;"));
}

#[test]
fn emits_println_for_string_bool_and_float() {
    let src = r#"
function main(): void {
  const msg = "halo\nnami"
  const ok = true
  const pi = 3.14
  println(msg)
  println(ok)
  println(pi)
}
"#;
    let program = parse(src).unwrap();
    check(&program).unwrap();
    let c = emit_c(&program).unwrap();
    assert!(c.contains("const nami_str_t msg = nami_str_lit(\"halo\\nnami\");"));
    assert!(c.contains("printf(\"%s\\n\", (msg).ptr);"));
    assert!(c.contains("printf(\"%s\\n\", (ok) ? \"true\" : \"false\");"));
    assert!(c.contains("printf(\"%g\\n\", (double)(pi));"));
}

#[test]
fn emits_nami_format_for_template_strings() {
    let src = r#"
function greeting(name: string): string {
  return `Hello, ${name}!`
}
"#;
    let program = parse(src).unwrap();
    check(&program).unwrap();
    let c = emit_c(&program).unwrap();
    assert!(c.contains("nami_str_alloc("));
    assert!(c.contains("memcpy("));
}

#[test]
fn emits_go_style_error_handling_and_coalesce() {
    let src = r#"
function parseAge(input: string): [int, Error?] {
  const n = toInt(input)
  if (n == null) {
    return [0, Error("angka tidak valid")]
  }
  return [n, null]
}

function main(): void {
  const [age, err] = parseAge("25")
  if (err != null) {
    println(`Gagal: ${err.message}`)
    return
  }
  println(`Umur: ${age}`)
  const fallback = toInt("abc") ?? 99
  println(fallback)
}
"#;
    let program = parse(src).unwrap();
    check(&program).unwrap();
    let c = emit_c(&program).unwrap();
    assert!(c.contains(
        "typedef struct { int64_t v0; nami_opt_error_t v1; } nami_tuple_int_opt_error_t;"
    ));
    assert!(c.contains("if ((!n.has_value)) {"));
    assert!(c.contains("if ((err.has_value)) {"));
    assert!(c.contains("err.value.message"));
    assert!(c.contains("nami_opt_int_or(toInt(nami_str_lit(\"abc\")), INT64_C(99))"));
}

#[test]
fn emits_conversion_builtins() {
    let src = r#"
function main(): void {
  const i = toInt(3.9)
  const f = toFloat("3.5") ?? 0.0
  const s = toString(i)
  const b = toBool("hi")
  println(`${i} ${f} ${s} ${b}`)
}
"#;
    let program = parse(src).unwrap();
    check(&program).unwrap();
    let c = emit_c(&program).unwrap();
    assert!(c.contains("((int64_t)(3.9))"));
    assert!(c.contains("nami_opt_float_or(toFloat(nami_str_lit(\"3.5\")), 0.0)"));
    assert!(c.contains("nami_i64_to_str((int64_t)(i))"));
    assert!(c.contains("((nami_str_lit(\"hi\")).ptr[0] != '\\0')"));
}

#[test]
fn emits_struct_typedef_and_object_literal() {
    let src = r#"
type User = {
  id: int
  name: string
  email?: string
}

function main(): void {
  const u: User = { id: 1, name: "Nami" }
  println(`${u.id}: ${u.name}`)
}
"#;
    let program = parse(src).unwrap();
    check(&program).unwrap();
    let c = emit_c(&program).unwrap();
    assert!(c.contains("struct User_s { int64_t id; nami_str_t name; nami_opt_string_t email; };"));
    assert!(c.contains("(User){ .id = INT64_C(1), .name = nami_str_lit(\"Nami\"), .email = (nami_opt_string_t){ .has_value = false } }"));
}

#[test]
fn emits_extension_methods_value_and_pointer_self() {
    let src = r#"
type User = {
  id!: int
  name: string
}

function User.greeting(self): string {
  return `Hello, ${self.name}`
}

function User.rename(self, next: string): void {
  self.name = next
}

function int.double(self): int {
  return self * 2
}

function main(): void {
  let bob: User = { id: 1, name: "Bob" }
  bob.rename("Robert")
  println(bob.greeting())
  const n = 21
  println(n.double())
}
"#;
    let program = parse(src).unwrap();
    check(&program).unwrap();
    let c = emit_c(&program).unwrap();
    assert!(c.contains("nami_str_t User_greeting(User self)"));
    assert!(c.contains("void User_rename(User* self, nami_str_t next)"));
    assert!(c.contains("nami_str_release(self->name);"));
    assert!(c.contains("self->name = _assign_"));
    assert!(c.contains("User_rename(&bob, nami_str_lit(\"Robert\"));"));
    assert!(c.contains("User_greeting(bob)"));
    assert!(c.contains("int64_t int_double(int64_t self)"));
    assert!(c.contains("int_double(n)"));
}

#[test]
fn emits_discriminated_union_and_switch_c() {
    let src = r#"
type ApiResult =
  | { ok: true, value: string }
  | { ok: false, error: string }

function handle(res: ApiResult): string {
  return switch (res) {
    case { ok: true, value } => `OK: ${value}`,
    case { ok: false, error } => `Error: ${error}`,
  }
}

function main(): void {
  const r: ApiResult = { ok: true, value: "nami" }
  println(handle(r))
}
"#;
    let program = parse(src).unwrap();
    check(&program).unwrap();
    let c = emit_c(&program).unwrap();
    assert!(c.contains("struct ApiResult_s { int tag; union { struct { nami_str_t value; } v0; struct { nami_str_t error; } v1; } data; };"));
    assert!(c.contains("(ApiResult){ .tag = 0, .data.v0 = { .value = nami_str_lit(\"nami\") } }"));
    assert!(c.contains("switch (_sw_0.tag) {"));
}

fn run_with_arc_debug(test_name: &str, src: &str) -> (String, String, bool) {
    use std::process::Command;
    let program = parse(src).unwrap();
    check(&program).unwrap();
    let c = emit_c(&program).unwrap();

    let tmp_dir = std::env::temp_dir();
    let stamp = std::process::id();
    let c_path = tmp_dir.join(format!("nami_{test_name}_{stamp}.c"));
    let bin_path = tmp_dir.join(format!("nami_{test_name}_{stamp}"));
    std::fs::write(&c_path, &c).unwrap();

    let status = Command::new("cc")
        .args(["-O2", "-std=c11", "-DNAMI_ARC_DEBUG", "-o"])
        .arg(&bin_path)
        .arg(&c_path)
        .status()
        .expect("cc should compile generated C");
    assert!(status.success(), "cc failed for {test_name}");

    let output = Command::new(&bin_path).output().expect("run binary");
    let _ = std::fs::remove_file(&c_path);
    let _ = std::fs::remove_file(&bin_path);

    (
        String::from_utf8_lossy(&output.stdout).trim().to_string(),
        String::from_utf8_lossy(&output.stderr).trim().to_string(),
        output.status.success(),
    )
}

#[test]
fn arc_strings_have_zero_leaks_under_debug_counter() {
    let src = r#"
function makeGreeting(name: string, n: int): string {
  let msg = `Hello, ${name} #${n}`
  msg = `${msg}!`
  return msg
}

function main(): void {
  let last = ""
  for (let i = 0; i < 1000; i = i + 1) {
    const g = makeGreeting("Nami", i)
    const copy = g
    last = copy
  }
  println(last)
}
"#;
    let (stdout, stderr, ok) = run_with_arc_debug("arc_strings", src);
    assert!(ok);
    assert_eq!(stdout, "Hello, Nami #999!");
    assert_eq!(stderr, "ARC_LIVE=0", "memory leak detected: {stderr}");
}

#[test]
fn arc_string_array_join_concat_and_loop_break_continue_have_zero_leaks() {
    let src = r#"
function main(): void {
  let items: string[] = []
  for (let i = 0; i < 20; i = i + 1) {
    const tag = "item-" + toString(i)
    if (i % 2 == 0) {
      continue
    }
    if (i > 9) {
      break
    }
    items.push(tag)
  }
  const joined = items.join(", ")
  println(joined)
  items.clear()
}
"#;
    let (stdout, stderr, ok) = run_with_arc_debug("arc_arrays_loop", src);
    assert!(ok);
    assert_eq!(stdout, "item-1, item-3, item-5, item-7, item-9");
    assert_eq!(stderr, "ARC_LIVE=0", "memory leak detected: {stderr}");
}

#[test]
fn arc_nested_structs_unions_arrays_and_maps_have_zero_leaks() {
    let src = r#"
type Profile = {
  name: string,
  tags: string[],
  scores: Map<string, int>
}

type Event =
  | { kind: "note", text: string, nums: int[] }
  | { kind: "empty" }

function makeProfile(name: string): Profile {
  let tags: string[] = []
  tags.push("lang")
  tags.push("arc")
  let scores: Map<string, int> = {}
  scores.set("safety", 100)
  return { name: name, tags: tags, scores: scores }
}

function main(): void {
  const p = makeProfile("nami")
  let people: Profile[] = []
  people.push(p)
  let groups: Map<string, string[]> = {}
  let g1: string[] = []
  g1.push("a")
  g1.push("b")
  groups.set("core", g1)
  const fetched = groups.get("core")
  if (fetched != null) {
    println(fetched.length)
  }
  for (let i = 0; i < 5; i = i + 1) {
    const ev: Event = { kind: "note", text: "ev-" + toString(i), nums: [1, 2, 3] }
    switch (ev) {
      case { kind: "note", text, nums } => println(text),
      case { kind: "empty" } => println("empty"),
    }
  }
  println(people.length)
}
"#;
    let (stdout, stderr, ok) = run_with_arc_debug("arc_nested_all", src);
    assert!(ok, "stderr: {stderr}");
    assert_eq!(stdout, "2\nev-0\nev-1\nev-2\nev-3\nev-4\n1");
    assert_eq!(stderr, "ARC_LIVE=0", "memory leak detected: {stderr}");
}

#[test]
fn arc_ref_type_cycle_and_weak_expiration_have_zero_leaks() {
    let src = r#"
ref type Node = {
  name: string,
  child?: Node,
  parent?: weak Node
}

function makeTempName(id: int): string {
  return "node-" + toString(id)
}

function main(): void {
  let savedWeak: weak Node? = null
  if (true) {
    let root: Node = { name: makeTempName(1) }
    let leaf: Node = { name: makeTempName(2), parent: root }
    root.child = leaf
    savedWeak = leaf
    println(leaf.parent?.name ?? "gone")
    const up: Node? = leaf.parent
    if (up != null) {
      println(up.name)
    }
    if (savedWeak != null) {
      println(savedWeak.name)
    }
  }
  println(savedWeak?.name ?? "expired")
  if (savedWeak == null) {
    println("weak is dead")
  }
  const deadLoad: Node? = savedWeak
  if (deadLoad == null) {
    println("upgrade returned null")
  }
  let a: Node = { name: "a" }
  let b: Node = { name: "b" }
  a.child = b
  a.child = null
  println(a.name)
}
"#;
    let (stdout, stderr, ok) = run_with_arc_debug("arc_ref_weak", src);
    assert!(ok, "stderr: {stderr}");
    assert_eq!(
        stdout,
        "node-1\nnode-1\nnode-2\nexpired\nweak is dead\nupgrade returned null\na"
    );
    assert_eq!(stderr, "ARC_LIVE=0", "memory leak detected: {stderr}");
}

#[test]
fn json_parse_stringify_and_errors_have_zero_leaks() {
    let src = r#"
function main(): void {
  const [doc, err] = parseJSON("{\"name\":\"Nami\",\"ok\":true,\"pi\":3.5,\"empty\":null,\"tags\":[\"fast\",\"safe\"],\"esc\":\"a\\nb\\t\\\"c\\\"\"}")
  if (err != null) {
    println(err.message)
    exit(1)
  }
  const name = doc.get("name")
  if (name != null) {
    println(name.asString() ?? "none")
  }
  const ok = doc.get("ok")
  if (ok != null) {
    println(ok.asBool() ?? false)
  }
  const pi = doc.get("pi")
  if (pi != null) {
    println(pi.asFloat() ?? 0.0)
  }
  const empty = doc.get("empty")
  if (empty != null) {
    println(empty.isNull())
  }
  const tags = doc.get("tags")
  if (tags != null) {
    println(tags.length)
    const t1 = tags.at(1)
    if (t1 != null) {
      println(t1.asString() ?? "none")
    }
  }
  println(toJSON(doc))

  const [bad, badErr] = parseJSON("{\"broken\": [1, 2, }")
  if (badErr != null) {
    println(badErr.message)
  } else {
    println(toJSON(bad))
  }

  const [trail, trailErr] = parseJSON("123 extra")
  if (trailErr != null) {
    println(trailErr.message)
  } else {
    println(toJSON(trail))
  }
}
"#;
    let (stdout, stderr, ok) = run_with_arc_debug("json_stdlib", src);
    assert!(ok, "stderr: {stderr}");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines[0], "Nami");
    assert_eq!(lines[1], "true");
    assert_eq!(lines[2], "3.5");
    assert_eq!(lines[3], "true");
    assert_eq!(lines[4], "2");
    assert_eq!(lines[5], "safe");
    assert_eq!(
        lines[6],
        "{\"name\":\"Nami\",\"ok\":true,\"pi\":3.5,\"empty\":null,\"tags\":[\"fast\",\"safe\"],\"esc\":\"a\\nb\\t\\\"c\\\"\"}"
    );
    assert_eq!(lines[7], "unexpected character in JSON input");
    assert_eq!(lines[8], "trailing characters after JSON value");
    assert_eq!(stderr, "ARC_LIVE=0", "memory leak detected: {stderr}");
}

#[test]
fn os_helpers_have_zero_leaks() {
    let src = r#"
function main(): void {
  const path = "/tmp/nami_os_helper_test_file.txt"
  const [ok, werr] = writeFile(path, "hi")
  if (werr != null) {
    println(werr.message)
    exit(1)
  }
  println(ok)
  println(fileExists(path))
  const [rok, rerr] = removeFile(path)
  if (rerr != null) {
    println(rerr.message)
    exit(1)
  }
  println(rok)
  println(fileExists(path))
  const missing = env("NAMI_DEFINITELY_UNSET_ENV_VAR_999")
  println(missing ?? "unset")
  const [dir, derr] = cwd()
  if (derr != null) {
    println(derr.message)
    exit(1)
  }
  println(dir.length > 0)
}
"#;
    let (stdout, stderr, ok) = run_with_arc_debug("os_helpers", src);
    assert!(ok, "stderr: {stderr}");
    assert_eq!(stdout, "true\ntrue\ntrue\nfalse\nunset\ntrue");
    assert_eq!(stderr, "ARC_LIVE=0", "memory leak detected: {stderr}");
}

#[test]
fn json_edge_cases_have_zero_leaks() {
    let src = r#"
function main(): void {
  const [u, uerr] = parseJSON("{\"emoji\":\"\\uD83D\\uDE00\",\"dup\":1,\"dup\":2,\"exp\":1e2,\"neg\":-42}")
  if (uerr != null) {
    println(uerr.message)
    exit(1)
  }
  const dup = u.get("dup")
  if (dup != null) {
    println(dup.asInt() ?? -1)
  }
  const neg = u.get("neg")
  if (neg != null) {
    println(neg.asInt() ?? 0)
  }
  const exp = u.get("exp")
  if (exp != null) {
    println(exp.asFloat() ?? 0.0)
  }
  println(u.length)
  println(toJSON(u))

  const [bad, badErr] = parseJSON("{\"a\":\"bad\\u123\"}")
  if (badErr != null) {
    println(badErr.message)
  } else {
    println(toJSON(bad))
  }
}
"#;
    let (stdout, stderr, ok) = run_with_arc_debug("json_edges", src);
    assert!(ok, "stderr: {stderr}");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines[0], "2");
    assert_eq!(lines[1], "-42");
    assert_eq!(lines[2], "100");
    assert_eq!(lines[3], "4");
    assert_eq!(
        lines[4],
        "{\"emoji\":\"😀\",\"dup\":2,\"exp\":100,\"neg\":-42}"
    );
    assert_eq!(lines[5], "invalid \\u escape in JSON string");
    assert_eq!(stderr, "ARC_LIVE=0", "memory leak detected: {stderr}");
}

#[test]
fn builtin_scan_ignores_string_literals_and_remove_file_error() {
    let src = r#"
function main(): void {
  const s = "parseJSON readFile writeFile cwd"
  println(s)
}
"#;
    let program = parse(src).unwrap();
    check(&program).unwrap();
    let c = emit_c(&program).unwrap();
    assert!(!c.contains("NAMI_JSON_OBJECT"));
    assert!(!c.contains("readFile("));
    assert!(!c.contains("nami_getcwd"));

    let err_src = r#"
function main(): void {
  const [ok, err] = removeFile("/tmp/nami_definitely_missing_xyz_9999.txt")
  if (err != null) {
    println("err")
    println(err.message.length > 0)
    return
  }
  println(ok)
}
"#;
    let (stdout, stderr, ok) = run_with_arc_debug("remove_err", err_src);
    assert!(ok, "stderr: {stderr}");
    assert_eq!(stdout, "err\ntrue");
    assert_eq!(stderr, "ARC_LIVE=0", "memory leak detected: {stderr}");
}

#[test]
fn weak_reassignment_and_string_replace_overflow_safe() {
    let src = r#"
ref type Item = { name: string }

function main(): void {
  let w: weak Item? = null
  if (true) {
    let a: Item = { name: "first" }
    let b: Item = { name: "second" }
    w = a
    println(w?.name ?? "gone")
    w = b
    println(w?.name ?? "gone")
    w = null
    println(w?.name ?? "gone")
  }
  const r = "hello world".replace("world", "nami")
  println(r)
}
"#;
    let (stdout, stderr, ok) = run_with_arc_debug("weak_reassign", src);
    assert!(ok, "stderr: {stderr}");
    assert_eq!(stdout, "first\nsecond\ngone\nhello nami");
    assert_eq!(stderr, "ARC_LIVE=0", "memory leak detected: {stderr}");
}

#[test]
fn division_by_zero_panics_cleanly() {
    let src = r#"
function safeDiv(a: int, b: int): int {
  return a / b
}

function main(): void {
  println(safeDiv(10, 0))
}
"#;
    let (_stdout, stderr, ok) = run_with_arc_debug("div_zero", src);
    assert!(!ok, "expected non-zero exit on division by zero");
    assert!(
        stderr.contains("panic: division by zero"),
        "unexpected stderr: {stderr}"
    );
}

#[test]
fn emits_arrays_bounds_check_and_for_loops() {
    let src = r#"
function main(): void {
  const nums: int[] = [10, 20, 30]
  for (const n of nums) {
    println(n)
  }
  for (let i = 0; i < nums.length; i = i + 1) {
    println(nums[i])
  }
}
"#;
    let program = parse(src).unwrap();
    check(&program).unwrap();
    let c = emit_c(&program).unwrap();
    assert!(c.contains(
        "struct nami_arr_int_t_s { int64_t* data; int64_t length; int64_t cap; bool heap; };"
    ));
    assert!(c.contains("nami_arr_int_t_get(nums, i)"));
    assert!(c.contains("for (int64_t _i_0 = 0; _i_0 < nums.length; _i_0++)"));
}

#[test]
fn test_runner_executes_and_reports_pass_fail_with_zero_leaks() {
    let src = r#"
function doubleIt(x: int): int {
  return x * 2
}

test "passing test" {
  const s = `val=${doubleIt(21)}`
  assertEq(s, "val=42")
  assert(doubleIt(3) == 6)
}

test "failing test" {
  const s = `got=${doubleIt(5)}`
  assertEq(s, "got=999")
}
"#;
    let program = parse(src).unwrap();
    check(&program).unwrap();
    let c = emit_c_tests(&program).unwrap();

    let pid = std::process::id();
    let c_path = format!("/tmp/nami_test_runner_{pid}.c");
    let bin_path = format!("/tmp/nami_test_runner_{pid}");
    std::fs::write(&c_path, &c).unwrap();
    let status = std::process::Command::new("cc")
        .args([
            "-O2",
            "-std=c11",
            "-DNAMI_ARC_DEBUG",
            &c_path,
            "-o",
            &bin_path,
        ])
        .status()
        .unwrap();
    assert!(status.success(), "cc failed for test runner");
    let out = std::process::Command::new(&bin_path).output().unwrap();
    let _ = std::fs::remove_file(&c_path);
    let _ = std::fs::remove_file(&bin_path);

    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "expected non-zero exit when a test fails"
    );
    assert!(stdout.contains("PASS passing test"), "stdout: {stdout}");
    assert!(stdout.contains("1 passed, 1 failed"), "stdout: {stdout}");
    assert!(stderr.contains("FAIL failing test"), "stderr: {stderr}");
    assert!(stderr.contains("ARC_LIVE=0"), "leak detected: {stderr}");
}

#[test]
fn fixed_width_numeric_types_run_and_convert() {
    let src = r#"
function main(): void {
  const a: i32 = 42
  const b: i32 = 8
  const sum: i32 = a + b
  const byte: u8 = 255
  const f: f32 = 1.5
  const g: f32 = 2.0
  const prod: f32 = f * g
  const wide: int = toInt(sum)
  const back: i32 = toI32(wide)
  const clamped: u8 = toU8(200)
  const f32val: f32 = toF32(prod)
  println(back)
  println(byte)
  println(clamped)
  println(f32val)
  println(`sum=${sum} byte=${byte} prod=${prod}`)
}
"#;
    let program = parse(src).unwrap();
    check(&program).unwrap();
    let c = emit_c(&program).unwrap();
    assert!(c.contains("int32_t"));
    assert!(c.contains("uint8_t"));
    assert!(c.contains("float"));

    let pid = std::process::id();
    let c_path = format!("/tmp/nami_v03_num_{pid}.c");
    let bin_path = format!("/tmp/nami_v03_num_{pid}");
    std::fs::write(&c_path, &c).unwrap();
    let status = std::process::Command::new("cc")
        .args([
            "-O2",
            "-std=c11",
            "-DNAMI_ARC_DEBUG",
            &c_path,
            "-o",
            &bin_path,
        ])
        .status()
        .unwrap();
    assert!(status.success(), "cc failed for numeric types");
    let out = std::process::Command::new(&bin_path).output().unwrap();
    let _ = std::fs::remove_file(&c_path);
    let _ = std::fs::remove_file(&bin_path);

    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(stdout, "50\n255\n200\n3\nsum=50 byte=255 prod=3\n");
    assert!(stderr.contains("ARC_LIVE=0"), "leak detected: {stderr}");
}

#[test]
fn fixed_width_numeric_mismatch_is_rejected() {
    let src = r#"
function main(): void {
  const a: i32 = 10
  const b: int = 20
  const c = a + b
  println(c)
}
"#;
    let program = parse(src).unwrap();
    assert!(check(&program).is_err());
}

#[test]
fn http_get_and_post_compile_and_report_errors_cleanly() {
    let src = r#"
function main(): void {
  const [body, err] = httpGet("ftp://invalid.local/test")
  if (err != null) {
    println("get-err")
  } else {
    println(body)
  }
  const [postBody, postErr] = httpPost("ftp://invalid.local/test", "{}", "application/json")
  if (postErr != null) {
    println("post-err")
  } else {
    println(postBody)
  }
}
"#;
    let program = parse(src).unwrap();
    check(&program).unwrap();
    let c = emit_c(&program).unwrap();
    assert!(c.contains("httpGet("));
    assert!(c.contains("httpPost("));

    let pid = std::process::id();
    let c_path = format!("/tmp/nami_v03_http_{pid}.c");
    let bin_path = format!("/tmp/nami_v03_http_{pid}");
    std::fs::write(&c_path, &c).unwrap();
    let status = std::process::Command::new("cc")
        .args([
            "-O2",
            "-std=c11",
            "-DNAMI_ARC_DEBUG",
            &c_path,
            "-o",
            &bin_path,
        ])
        .status()
        .unwrap();
    assert!(status.success(), "cc failed for http runtime");
    let out = std::process::Command::new(&bin_path).output().unwrap();
    let _ = std::fs::remove_file(&c_path);
    let _ = std::fs::remove_file(&bin_path);

    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(stdout, "get-err\npost-err\n");
    assert!(stderr.contains("ARC_LIVE=0"), "leak detected: {stderr}");
}

#[test]
fn first_class_closures_capture_pass_return_with_zero_leaks() {
    let src = r#"
function apply(f: (int) => int, x: int): int {
  return f(x)
}

function makeAdder(base: int): (int) => int {
  const adder = (x: int): int => {
    return base + x
  }
  return adder
}

function main(): void {
  const doubleFn: (int) => int = (x: int) => x * 2
  println(doubleFn(21))
  println(apply(doubleFn, 5))

  const prefix = `hi-`
  const greeter = (name: string): string => `${prefix}${name}`
  println(greeter("nami"))

  const add10 = makeAdder(10)
  println(add10(32))
  println(apply(add10, 7))
}
"#;
    let program = parse(src).unwrap();
    check(&program).unwrap();
    let c = emit_c(&program).unwrap();
    assert!(c.contains("_nami_clos_fn_"));

    let pid = std::process::id();
    let c_path = format!("/tmp/nami_v03_clos_{pid}.c");
    let bin_path = format!("/tmp/nami_v03_clos_{pid}");
    std::fs::write(&c_path, &c).unwrap();
    let status = std::process::Command::new("cc")
        .args([
            "-O2",
            "-std=c11",
            "-DNAMI_ARC_DEBUG",
            &c_path,
            "-o",
            &bin_path,
        ])
        .status()
        .unwrap();
    assert!(status.success(), "cc failed for closures:\n{c}");
    let out = std::process::Command::new(&bin_path).output().unwrap();
    let _ = std::fs::remove_file(&c_path);
    let _ = std::fs::remove_file(&bin_path);

    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(stdout, "42\n10\nhi-nami\n42\n17\n");
    assert!(stderr.contains("ARC_LIVE=0"), "leak detected: {stderr}");
}
