use super::*;
use nami_parser::parse;
use nami_types::check;

#[test]
fn emits_c_for_hello_nm() {
    let src = r#"
import { println } from "std/io"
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
import { println } from "std/io"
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
import { println } from "std/io"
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
import { println } from "std/io"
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
    assert!(c.contains("nami_float_to_i64((double)(3.9))"));
    assert!(c.contains("nami_opt_float_or(toFloat(nami_str_lit(\"3.5\")), 0.0)"));
    assert!(c.contains("nami_i64_to_str((int64_t)(i))"));
    assert!(c.contains("((nami_str_lit(\"hi\")).ptr[0] != '\\0')"));
}

#[test]
fn emits_struct_typedef_and_object_literal() {
    let src = r#"
import { println } from "std/io"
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
import { println } from "std/io"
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
import { println } from "std/io"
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

fn test_cc() -> &'static str {
    if cfg!(windows) { "gcc" } else { "cc" }
}

fn test_tmp(name: &str) -> String {
    std::env::temp_dir()
        .join(name)
        .to_string_lossy()
        .replace('\\', "/")
}

fn run_with_arc_debug(test_name: &str, src: &str) -> (String, String, bool) {
    use std::process::Command;
    let program = parse(src).unwrap();
    check(&program).unwrap();
    let c = emit_c(&program).unwrap();

    let tmp_dir = std::env::temp_dir();
    let stamp = std::process::id();
    let c_path = tmp_dir.join(format!("nami_{test_name}_{stamp}.c"));
    let bin_ext = if cfg!(windows) { ".exe" } else { "" };
    let bin_path = tmp_dir.join(format!("nami_{test_name}_{stamp}{bin_ext}"));
    std::fs::write(&c_path, &c).unwrap();

    let cc = if cfg!(windows) { "gcc" } else { "cc" };
    let mut cmd = Command::new(cc);
    cmd.args(["-O2", "-std=c11", "-DNAMI_ARC_DEBUG", "-o"])
        .arg(&bin_path)
        .arg(&c_path);
    if cfg!(windows) {
        if program_uses_http(&program) {
            cmd.arg("-lws2_32");
        }
        if c.contains("BCryptGenRandom") {
            cmd.arg("-lbcrypt");
        }
    }
    cmd.arg("-lm");
    let output_cc = cmd.output().expect("cc should compile generated C");
    assert!(
        output_cc.status.success(),
        "cc failed for {test_name}:\n{}",
        String::from_utf8_lossy(&output_cc.stderr)
    );

    let output = Command::new(&bin_path).output().expect("run binary");
    let _ = std::fs::remove_file(&c_path);
    let _ = std::fs::remove_file(&bin_path);

    (
        String::from_utf8_lossy(&output.stdout)
            .replace("\r\n", "\n")
            .trim()
            .to_string(),
        String::from_utf8_lossy(&output.stderr)
            .replace("\r\n", "\n")
            .trim()
            .to_string(),
        output.status.success(),
    )
}

#[test]
fn arc_strings_have_zero_leaks_under_debug_counter() {
    let src = r#"
import { println } from "std/io"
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
import { println } from "std/io"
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
import { println } from "std/io"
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
import { println } from "std/io"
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
import { println } from "std/io"
import { exit } from "std/os"
import { parse, stringify } from "std/json"
function main(): void {
  const [doc, err] = parse("{\"name\":\"Nami\",\"ok\":true,\"pi\":3.5,\"empty\":null,\"tags\":[\"fast\",\"safe\"],\"esc\":\"a\\nb\\t\\\"c\\\"\"}")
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
  println(stringify(doc))

  const [bad, badErr] = parse("{\"broken\": [1, 2, }")
  if (badErr != null) {
    println(badErr.message)
  } else {
    println(stringify(bad))
  }

  const [trail, trailErr] = parse("123 extra")
  if (trailErr != null) {
    println(trailErr.message)
  } else {
    println(stringify(trail))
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
import { println } from "std/io"
import { write, exists, remove } from "std/fs"
import { env, cwd, exit } from "std/os"
function main(): void {
  const path = "nami_os_helper_test_file.txt"
  const [ok, werr] = write(path, "hi")
  if (werr != null) {
    println(werr.message)
    exit(1)
  }
  println(ok)
  println(exists(path))
  const [rok, rerr] = remove(path)
  if (rerr != null) {
    println(rerr.message)
    exit(1)
  }
  println(rok)
  println(exists(path))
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
import { println } from "std/io"
import { exit } from "std/os"
import { parse, stringify } from "std/json"
function main(): void {
  const [u, uerr] = parse("{\"emoji\":\"\\uD83D\\uDE00\",\"dup\":1,\"dup\":2,\"exp\":1e2,\"neg\":-42}")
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
  println(stringify(u))

  const [bad, badErr] = parse("{\"a\":\"bad\\u123\"}")
  if (badErr != null) {
    println(badErr.message)
  } else {
    println(stringify(bad))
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
import { println } from "std/io"
function main(): void {
  const s = "parse read write cwd"
  println(s)
}
"#;
    let program = parse(src).unwrap();
    check(&program).unwrap();
    let c = emit_c(&program).unwrap();
    assert!(!c.contains("NAMI_JSON_OBJECT"));
    assert!(!c.contains("read("));
    assert!(!c.contains("nami_getcwd"));

    let err_src = r#"
import { println } from "std/io"
import { remove } from "std/fs"
function main(): void {
  const [ok, err] = remove("/tmp/nami_definitely_missing_xyz_9999.txt")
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
import { println } from "std/io"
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
import { println } from "std/io"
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
import { println } from "std/io"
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
    let c_path = test_tmp(&format!("nami_test_runner_{pid}.c"));
    let bin_path = test_tmp(&format!("nami_test_runner_{pid}"));
    std::fs::write(&c_path, &c).unwrap();
    let status = std::process::Command::new(test_cc())
        .args(if cfg!(windows) {
            vec![
                "-O2",
                "-std=c11",
                "-DNAMI_ARC_DEBUG",
                &c_path,
                "-o",
                &bin_path,
                "-lws2_32",
            ]
        } else {
            vec![
                "-O2",
                "-std=c11",
                "-DNAMI_ARC_DEBUG",
                &c_path,
                "-o",
                &bin_path,
            ]
        })
        .status()
        .unwrap();
    assert!(status.success(), "cc failed for test runner");
    let out = std::process::Command::new(&bin_path).output().unwrap();
    let _ = std::fs::remove_file(&c_path);
    let _ = std::fs::remove_file(&bin_path);

    let stdout = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    let stderr = String::from_utf8_lossy(&out.stderr).replace("\r\n", "\n");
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
import { println } from "std/io"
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
    let c_path = test_tmp(&format!("nami_v03_num_{pid}.c"));
    let bin_path = test_tmp(&format!("nami_v03_num_{pid}"));
    std::fs::write(&c_path, &c).unwrap();
    let status = std::process::Command::new(test_cc())
        .args(if cfg!(windows) {
            vec![
                "-O2",
                "-std=c11",
                "-DNAMI_ARC_DEBUG",
                &c_path,
                "-o",
                &bin_path,
                "-lws2_32",
            ]
        } else {
            vec![
                "-O2",
                "-std=c11",
                "-DNAMI_ARC_DEBUG",
                &c_path,
                "-o",
                &bin_path,
            ]
        })
        .status()
        .unwrap();
    assert!(status.success(), "cc failed for numeric types");
    let out = std::process::Command::new(&bin_path).output().unwrap();
    let _ = std::fs::remove_file(&c_path);
    let _ = std::fs::remove_file(&bin_path);

    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    let stderr = String::from_utf8_lossy(&out.stderr).replace("\r\n", "\n");
    assert_eq!(stdout, "50\n255\n200\n3\nsum=50 byte=255 prod=3\n");
    assert!(stderr.contains("ARC_LIVE=0"), "leak detected: {stderr}");
}

#[test]
fn fixed_width_numeric_mismatch_is_rejected() {
    let src = r#"
import { println } from "std/io"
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
import { println } from "std/io"
import { get, post } from "std/http"
function main(): void {
  const [body, err] = get("ftp://invalid.local/test")
  if (err != null) {
    println("get-err")
  } else {
    println(body)
  }
  const [postBody, postErr] = post("ftp://invalid.local/test", "{}", "application/json")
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
    let c_path = test_tmp(&format!("nami_v03_http_{pid}.c"));
    let bin_path = test_tmp(&format!("nami_v03_http_{pid}"));
    std::fs::write(&c_path, &c).unwrap();
    let status = std::process::Command::new(test_cc())
        .args(if cfg!(windows) {
            vec![
                "-O2",
                "-std=c11",
                "-DNAMI_ARC_DEBUG",
                &c_path,
                "-o",
                &bin_path,
                "-lws2_32",
            ]
        } else {
            vec![
                "-O2",
                "-std=c11",
                "-DNAMI_ARC_DEBUG",
                &c_path,
                "-o",
                &bin_path,
            ]
        })
        .status()
        .unwrap();
    assert!(status.success(), "cc failed for http runtime");
    let out = std::process::Command::new(&bin_path).output().unwrap();
    let _ = std::fs::remove_file(&c_path);
    let _ = std::fs::remove_file(&bin_path);

    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    let stderr = String::from_utf8_lossy(&out.stderr).replace("\r\n", "\n");
    assert_eq!(stdout, "get-err\npost-err\n");
    assert!(stderr.contains("ARC_LIVE=0"), "leak detected: {stderr}");
}

#[test]
fn first_class_closures_capture_pass_return_with_zero_leaks() {
    let src = r#"
import { println } from "std/io"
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
    let c_path = test_tmp(&format!("nami_v03_clos_{pid}.c"));
    let bin_path = test_tmp(&format!("nami_v03_clos_{pid}"));
    std::fs::write(&c_path, &c).unwrap();
    let status = std::process::Command::new(test_cc())
        .args(if cfg!(windows) {
            vec![
                "-O2",
                "-std=c11",
                "-DNAMI_ARC_DEBUG",
                &c_path,
                "-o",
                &bin_path,
                "-lws2_32",
            ]
        } else {
            vec![
                "-O2",
                "-std=c11",
                "-DNAMI_ARC_DEBUG",
                &c_path,
                "-o",
                &bin_path,
            ]
        })
        .status()
        .unwrap();
    assert!(status.success(), "cc failed for closures:\n{c}");
    let out = std::process::Command::new(&bin_path).output().unwrap();
    let _ = std::fs::remove_file(&c_path);
    let _ = std::fs::remove_file(&bin_path);

    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    let stderr = String::from_utf8_lossy(&out.stderr).replace("\r\n", "\n");
    assert_eq!(stdout, "42\n10\nhi-nami\n42\n17\n");
    assert!(stderr.contains("ARC_LIVE=0"), "leak detected: {stderr}");
}

#[test]
fn format_specifiers_run_ub_free_with_zero_leaks() {
    let src = r#"
import { println } from "std/io"
function main(): void {
  const pi = 3.14159
  println(`pi=${pi:.2f} z=${3.5:07.2f}`)
  const n = 7
  const neg = -7
  println(`id=${n:04d} w=${n:4d} neg=${neg:04d}`)
  println(`hex=${255:x} HEX=${255:04X} oct=${8:o} bin=${5:08b}`)

  const b: u8 = toU8(255)
  const i32neg: i32 = toI32(-1)
  const i64neg: int = -1
  println(`twos u8=${b:x} i32=${i32neg:x} i64=${i64neg:x}`)

  const min: int = -9223372036854775808
  println(`min=${min:d} minx=${min:x} mino=${min:o}`)

  const huge = 10000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000.0
  const hugeStr = `${huge:.2f}`
  println(`hugelen=${hugeStr.length}`)
  const negZero = -0.0
  println(`nz=${negZero:.2f}`)
}
"#;
    let program = parse(src).unwrap();
    check(&program).unwrap();
    let c = emit_c(&program).unwrap();

    let pid = std::process::id();
    let c_path = test_tmp(&format!("nami_b1_fmt_{pid}.c"));
    let bin_path = test_tmp(&format!("nami_b1_fmt_{pid}"));
    std::fs::write(&c_path, &c).unwrap();
    let status = std::process::Command::new(test_cc())
        .args(if cfg!(windows) {
            vec![
                "-O2",
                "-std=c11",
                "-DNAMI_ARC_DEBUG",
                &c_path,
                "-o",
                &bin_path,
                "-lws2_32",
            ]
        } else {
            vec![
                "-O2",
                "-std=c11",
                "-DNAMI_ARC_DEBUG",
                &c_path,
                "-o",
                &bin_path,
            ]
        })
        .status()
        .unwrap();
    assert!(status.success(), "cc failed for format specs:\n{c}");
    let out = std::process::Command::new(&bin_path).output().unwrap();
    let _ = std::fs::remove_file(&c_path);
    let _ = std::fs::remove_file(&bin_path);

    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    let stderr = String::from_utf8_lossy(&out.stderr).replace("\r\n", "\n");
    assert_eq!(
        stdout,
        "pi=3.14 z=0003.50\nid=0007 w=   7 neg=-007\nhex=ff HEX=00FF oct=10 bin=00000101\ntwos u8=ff i32=ffffffff i64=ffffffffffffffff\nmin=-9223372036854775808 minx=8000000000000000 mino=1000000000000000000000\nhugelen=104\nnz=-0.00\n"
    );
    assert!(stderr.contains("ARC_LIVE=0"), "leak detected: {stderr}");
}

#[test]
fn primitive_and_default_switch_run_with_zero_leaks() {
    let src = r#"
import { println } from "std/io"
type Res =
  | { ok: true, value: string }
  | { ok: false, error: string }

function classifyCode(code: int): string {
  return switch (code) {
    case 200 => "ok"
    case -1 => "err"
    case -9223372036854775808 => "min"
    default => "other"
  }
}

function classifyWord(s: string): string {
  return switch (s) {
    case "halo\n" => "newline"
    case "日本語" => "utf8"
    default => `other:${s}`
  }
}

function onlyDefault(x: int): int {
  return switch (x) {
    default => 99
  }
}

function handlePartial(r: Res): string {
  return switch (r) {
    case { ok: true, value } => `ok:${value}`
    default => "fallback"
  }
}

function makeWord(prefix: string): string {
  return `${prefix}日本語`
}

function main(): void {
  println(classifyCode(200))
  println(classifyCode(-1))
  println(classifyCode(-9223372036854775808))
  println(classifyCode(404))
  println(classifyWord("halo\n"))
  const w1 = makeWord("")
  println(classifyWord(w1))
  const w2 = makeWord("x")
  println(classifyWord(w2))
  println(onlyDefault(123))
  const r: Res = { ok: false, error: "boom" }
  println(handlePartial(r))
}
"#;
    let program = parse(src).unwrap();
    check(&program).unwrap();
    let c = emit_c(&program).unwrap();

    let pid = std::process::id();
    let c_path = test_tmp(&format!("nami_b1_sw_{pid}.c"));
    let bin_path = test_tmp(&format!("nami_b1_sw_{pid}"));
    std::fs::write(&c_path, &c).unwrap();
    let status = std::process::Command::new(test_cc())
        .args(if cfg!(windows) {
            vec![
                "-O2",
                "-std=c11",
                "-DNAMI_ARC_DEBUG",
                &c_path,
                "-o",
                &bin_path,
                "-lws2_32",
            ]
        } else {
            vec![
                "-O2",
                "-std=c11",
                "-DNAMI_ARC_DEBUG",
                &c_path,
                "-o",
                &bin_path,
            ]
        })
        .status()
        .unwrap();
    assert!(status.success(), "cc failed for switch:\n{c}");
    let out = std::process::Command::new(&bin_path).output().unwrap();
    let _ = std::fs::remove_file(&c_path);
    let _ = std::fs::remove_file(&bin_path);

    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    let stderr = String::from_utf8_lossy(&out.stderr).replace("\r\n", "\n");
    assert_eq!(
        stdout,
        "ok\nerr\nmin\nother\nnewline\nutf8\nother:x日本語\n99\nfallback\n"
    );
    assert!(stderr.contains("ARC_LIVE=0"), "leak detected: {stderr}");
}

#[test]
fn extern_c_links_libm_and_runs_cleanly() {
    let src = r#"
import { println } from "std/io"
extern "C" {
  header: "math.h"
  link: "m"
  function sqrt(x: float): float
  function hypot(x: float, y: float): float
}

function main(): void {
  println(`${sqrt(16.0):.2f} ${hypot(3.0, 4.0):.2f}`)
}
"#;
    let program = parse(src).unwrap();
    check(&program).unwrap();
    assert_eq!(collect_link_libs(&program), vec!["m".to_string()]);
    let c = emit_c(&program).unwrap();

    let pid = std::process::id();
    let c_path = test_tmp(&format!("nami_ext_math_{pid}.c"));
    let bin_path = test_tmp(&format!("nami_ext_math_{pid}"));
    std::fs::write(&c_path, &c).unwrap();
    let status = std::process::Command::new(test_cc())
        .args([
            "-O2",
            "-std=c11",
            "-DNAMI_ARC_DEBUG",
            &c_path,
            "-o",
            &bin_path,
            "-lm",
        ])
        .status()
        .unwrap();
    assert!(status.success(), "cc failed for extern math:\n{c}");
    let out = std::process::Command::new(&bin_path).output().unwrap();
    let _ = std::fs::remove_file(&c_path);
    let _ = std::fs::remove_file(&bin_path);

    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    let stderr = String::from_utf8_lossy(&out.stderr).replace("\r\n", "\n");
    assert_eq!(stdout, "4.00 5.00\n");
    assert!(stderr.contains("ARC_LIVE=0"), "leak detected: {stderr}");
}

#[test]
fn extern_c_string_and_ptr_bridge_has_zero_leaks() {
    let pid = std::process::id();
    let helper_h = test_tmp(&format!("nami_ext_helper_{pid}.h"));
    let helper_c = test_tmp(&format!("nami_ext_helper_{pid}.c"));
    let main_c = test_tmp(&format!("nami_ext_bridge_{pid}.c"));
    let bin_path = test_tmp(&format!("nami_ext_bridge_{pid}"));

    std::fs::write(
        &helper_h,
        r#"
#include <stdint.h>
const char* greet_c(const char* who);
const char* maybe_msg(int flag);
void* make_box(int64_t v);
int64_t read_box(void* p);
void free_box(void* p);
"#,
    )
    .unwrap();
    std::fs::write(
        &helper_c,
        r#"
#include <stdlib.h>
#include <stdint.h>
const char* greet_c(const char* who) { return who ? who : "anon"; }
const char* maybe_msg(int flag) { return flag ? "hello" : NULL; }
void* make_box(int64_t v) {
    int64_t* p = (int64_t*)malloc(sizeof(int64_t));
    if (p) *p = v;
    return p;
}
int64_t read_box(void* p) { return p ? *(int64_t*)p : -1; }
void free_box(void* p) { free(p); }
"#,
    )
    .unwrap();

    let src = r#"
import { println } from "std/io"
extern "C" {
  function greet_c(who: string): string
  function maybe_msg(flag: i32): string?
  function make_box(v: int): ptr?
  function read_box(p: ptr): int
  function free_box(p: ptr): void
}

function main(): void {
  const g = greet_c("Nami")
  println(g)
  const m0 = maybe_msg(toI32(0))
  if (m0 == null) {
    println("m0=null")
  }
  const m1 = maybe_msg(toI32(1))
  if (m1 != null) {
    println(`m1=${m1}`)
  }
  const b = make_box(42)
  if (b != null) {
    println(`box=${read_box(b)}`)
    free_box(b)
  }
}
"#;
    let program = parse(src).unwrap();
    check(&program).unwrap();
    let mut c = emit_c(&program).unwrap();
    c = format!("#include \"{helper_h}\"\n{c}");
    std::fs::write(&main_c, &c).unwrap();

    let status = std::process::Command::new(test_cc())
        .args([
            "-O2",
            "-std=c11",
            "-DNAMI_ARC_DEBUG",
            &main_c,
            &helper_c,
            "-o",
            &bin_path,
        ])
        .status()
        .unwrap();
    assert!(status.success(), "cc failed for extern bridge:\n{c}");
    let out = std::process::Command::new(&bin_path).output().unwrap();
    let _ = std::fs::remove_file(&helper_h);
    let _ = std::fs::remove_file(&helper_c);
    let _ = std::fs::remove_file(&main_c);
    let _ = std::fs::remove_file(&bin_path);

    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    let stderr = String::from_utf8_lossy(&out.stderr).replace("\r\n", "\n");
    assert_eq!(stdout, "Nami\nm0=null\nm1=hello\nbox=42\n");
    assert!(stderr.contains("ARC_LIVE=0"), "leak detected: {stderr}");
}

#[test]
fn async_await_concurrent_worker_pool_has_zero_leaks() {
    let pid = std::process::id();
    let f1 = test_tmp(&format!("nami_async_f1_{pid}.txt"));
    let f2 = test_tmp(&format!("nami_async_f2_{pid}.txt"));
    std::fs::write(&f1, "hello-1").unwrap();
    std::fs::write(&f2, "hello-2").unwrap();

    let src = format!(
        r#"
import {{ println }} from "std/io"
import {{ readAsync }} from "std/fs"
import {{ sleepAsync }} from "std/time"
async function addAsync(a: int, b: int): Promise<int> {{
  return a + b
}}

async function main(): Promise<void> {{
  const sum = await addAsync(20, 22)
  println(sum)
  const s = sleepAsync(5)
  const p1 = readAsync("{f1}")
  const p2 = readAsync("{f2}")
  const _unawaited = sleepAsync(1)
  await s
  await s
  const [c1, e1] = await p1
  if (e1 != null) {{
    println("err1")
    return
  }}
  const [c1b, e1b] = await p1
  if (e1b != null) {{
    println("err1b")
    return
  }}
  const [c2, e2] = await p2
  if (e2 != null) {{
    println("err2")
    return
  }}
  println(`${{c1}}|${{c1b}}|${{c2}}`)
}}
"#
    );
    let program = parse(&src).unwrap();
    check(&program).unwrap();
    assert!(program_uses_async(&program));
    let c = emit_c(&program).unwrap();

    let c_path = test_tmp(&format!("nami_async_test_{pid}.c"));
    let bin_path = test_tmp(&format!("nami_async_test_{pid}"));
    std::fs::write(&c_path, &c).unwrap();
    let status = std::process::Command::new(test_cc())
        .args([
            "-O2",
            "-std=c11",
            "-DNAMI_ARC_DEBUG",
            &c_path,
            "-o",
            &bin_path,
            "-lpthread",
        ])
        .status()
        .unwrap();
    assert!(status.success(), "cc failed for async:\n{c}");
    let out = std::process::Command::new(&bin_path).output().unwrap();
    let _ = std::fs::remove_file(&f1);
    let _ = std::fs::remove_file(&f2);
    let _ = std::fs::remove_file(&c_path);
    let _ = std::fs::remove_file(&bin_path);

    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    let stderr = String::from_utf8_lossy(&out.stderr).replace("\r\n", "\n");
    assert_eq!(stdout, "42\nhello-1|hello-1|hello-2\n");
    assert!(stderr.contains("ARC_LIVE=0"), "leak detected: {stderr}");
}

#[test]
fn arc_last_use_move_elides_redundant_retain_and_release() {
    let src = r#"
import { println } from "std/io"
function movedOnly(name: string): void {
  const a = `hello ${name}`
  const b = a
  println(b)
}

function stillUsed(name: string): void {
  const x = `hi ${name}`
  const y = x
  println(x)
  println(y)
}

function main(): void {
  movedOnly("Nami")
  stillUsed("World")
}
"#;
    let program = parse(src).unwrap();
    check(&program).unwrap();
    let c = emit_c(&program).unwrap();

    // `movedOnly` should move `a` into `b` without retaining/releasing `a`.
    let moved_fn = c
        .split("void nami_fn_movedOnly(nami_str_t name) {")
        .nth(1)
        .and_then(|s| s.split("\n}\n").next())
        .expect("movedOnly body");
    assert!(
        !moved_fn.contains("nami_str_retain(a)"),
        "expected retain elision in movedOnly:\n{moved_fn}"
    );
    assert!(
        !moved_fn.contains("nami_str_release(a)"),
        "expected release elision in movedOnly:\n{moved_fn}"
    );
    assert!(
        moved_fn.contains("nami_str_release(b)"),
        "expected release(b) in movedOnly:\n{moved_fn}"
    );

    // `stillUsed` MUST retain `x` because `x` is printed after `const y = x`.
    let used_fn = c
        .split("void nami_fn_stillUsed(nami_str_t name) {")
        .nth(1)
        .and_then(|s| s.split("\n}\n").next())
        .expect("stillUsed body");
    assert!(
        used_fn.contains("nami_str_retain(x)"),
        "expected retain preserved in stillUsed:\n{used_fn}"
    );

    let pid = std::process::id();
    let c_path = test_tmp(&format!("nami_move_elide_{pid}.c"));
    let bin_path = test_tmp(&format!("nami_move_elide_{pid}"));
    std::fs::write(&c_path, &c).unwrap();
    let status = std::process::Command::new(test_cc())
        .args(if cfg!(windows) {
            vec![
                "-O2",
                "-std=c11",
                "-DNAMI_ARC_DEBUG",
                &c_path,
                "-o",
                &bin_path,
            ]
        } else {
            vec![
                "-O2",
                "-std=c11",
                "-DNAMI_ARC_DEBUG",
                "-fsanitize=address,undefined",
                &c_path,
                "-o",
                &bin_path,
            ]
        })
        .status()
        .unwrap();
    assert!(status.success(), "cc failed for move elision:\n{c}");
    let out = std::process::Command::new(&bin_path).output().unwrap();
    let _ = std::fs::remove_file(&c_path);
    let _ = std::fs::remove_file(&bin_path);

    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    let stderr = String::from_utf8_lossy(&out.stderr).replace("\r\n", "\n");
    assert_eq!(stdout, "hello Nami\nhi World\nhi World\n");
    assert!(stderr.contains("ARC_LIVE=0"), "leak detected: {stderr}");
}

fn run_with_arc_debug_stdin(
    test_name: &str,
    src: &str,
    stdin_bytes: &[u8],
) -> (String, String, bool) {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let program = parse(src).unwrap();
    check(&program).unwrap();
    let c = emit_c(&program).unwrap();

    let tmp_dir = std::env::temp_dir();
    let stamp = std::process::id();
    let c_path = tmp_dir.join(format!("nami_{test_name}_{stamp}.c"));
    let bin_path = tmp_dir.join(format!("nami_{test_name}_{stamp}"));
    std::fs::write(&c_path, &c).unwrap();

    let status = Command::new(test_cc())
        .args(["-O2", "-std=c11", "-DNAMI_ARC_DEBUG", "-o"])
        .arg(&bin_path)
        .arg(&c_path)
        .args(if cfg!(windows) {
            &["-lws2_32", "-lm"][..]
        } else {
            &["-lm"][..]
        })
        .status()
        .expect("cc should compile generated C");
    assert!(status.success(), "cc failed for {test_name}:\n{c}");

    let mut child = Command::new(&bin_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn binary");
    if let Some(mut si) = child.stdin.take() {
        si.write_all(stdin_bytes).unwrap();
    }
    let output = child.wait_with_output().expect("wait binary");
    let _ = std::fs::remove_file(&c_path);
    let _ = std::fs::remove_file(&bin_path);

    (
        String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n"),
        String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n"),
        output.status.success(),
    )
}

#[test]
fn std_io_print_stderr_and_stdin() {
    let src = r#"
import { print, println, eprint, eprintln, readLine, readAllStdin } from "std/io"
function main(): void {
  print("a")
  println("b")
  eprint("err")
  eprintln("!")
  const line = readLine()
  if (line != null) { println(`line=${line}`) }
  const rest = readAllStdin()
  println(`rest=${rest}`)
}
"#;
    let (stdout, stderr, ok) = run_with_arc_debug_stdin("std_io_basic", src, b"hello\r\nworld\n");
    assert!(ok, "stderr: {stderr}");
    assert_eq!(stdout, "ab\nline=hello\nrest=world\n\n");
    assert!(stderr.starts_with("err!\n"), "stderr: {stderr}");
    assert!(stderr.contains("ARC_LIVE=0"), "leak: {stderr}");
}

#[test]
fn std_io_readline_long_line_and_eof() {
    let src = r#"
import { println, readLine } from "std/io"
function main(): void {
  const line = readLine()
  if (line != null) {
    println(line.length)
  } else {
    println(-1)
  }
  const eof = readLine()
  if (eof == null) {
    println("eof")
  } else {
    println("not-eof")
  }
}
"#;
    let mut input = vec![b'x'; 5000];
    input[2000] = b'\r'; // mid-line CR must be preserved
    input.extend_from_slice(b"\r\n");
    let (stdout, stderr, ok) = run_with_arc_debug_stdin("std_io_long", src, &input);
    assert!(ok, "stderr: {stderr}");
    assert_eq!(stdout, "5000\neof\n");
    assert!(stderr.contains("ARC_LIVE=0"), "leak: {stderr}");
}

#[test]
fn user_functions_named_join_clamp_abs_not_hijacked_in_codegen() {
    let src = r#"
function join(a: string, b: string): string { return a + ":" + b }
function clamp(x: int): int { return x + 1 }
function abs(x: int): int { return x * 2 }
function main(): void {
  const s = join("a", "b")
  const n = clamp(abs(5))
}
"#;
    let program = parse(src).unwrap();
    check(&program).unwrap();
    let c = emit_c(&program).unwrap();
    assert!(
        c.contains("nami_fn_join("),
        "expected user nami_fn_join:\n{c}"
    );
    assert!(
        c.contains("nami_fn_clamp("),
        "expected user nami_fn_clamp:\n{c}"
    );
    assert!(
        c.contains("nami_fn_abs("),
        "expected user nami_fn_abs:\n{c}"
    );
}

#[test]
fn std_fs_dir_and_file_ops() {
    let base = test_tmp(&format!("nami_fs_test_{}", std::process::id()));
    let src = format!(
        r#"
import {{ println }} from "std/io"
import {{ mkdir, write, append, read, list, rename, isDir, isFile, remove }} from "std/fs"
import {{ join }} from "std/path"
function main(): void {{
  const dir = "{base}"
  const [mok, merr] = mkdir(dir)
  if (merr == null) {{ println(mok) }}
  const [dup, derr] = mkdir(dir)
  if (derr != null) {{
    println("eexist")
  }} else {{
    println(dup)
  }}
  println(isDir(dir))
  const f1 = join(dir, "a.txt")
  const [w1, werr1] = write(f1, "hello")
  const [a1, aerr1] = append(f1, " world")
  println(isFile(f1))
  const [content, rerr] = read(f1)
  if (rerr == null) {{ println(content) }}
  const [entries, derr2] = list(dir)
  if (derr2 == null) {{
    println(entries.length)
    println(entries[0])
  }}
  const f2 = join(dir, "b.txt")
  const [rn, rnerr] = rename(f1, f2)
  if (rnerr == null) {{ println(rn) }}
  println(isFile(f2))
  const [rm, rmerr] = remove(f2)
  if (rmerr == null) {{ println(rm) }}
}}
"#
    );
    let _ = std::fs::remove_dir_all(&base);
    let (stdout, stderr, ok) = run_with_arc_debug("std_fs_ops", &src);
    let _ = std::fs::remove_dir_all(&base);
    assert!(ok, "stderr: {stderr}");
    assert_eq!(
        stdout,
        "true\neexist\ntrue\ntrue\nhello world\n1\na.txt\ntrue\ntrue\ntrue"
    );
    assert_eq!(stderr, "ARC_LIVE=0", "leak: {stderr}");
}

#[test]
fn std_path_helpers() {
    let src = r#"
import { println } from "std/io"
import { join, dirname, basename, extname, normalize, isAbsolute } from "std/path"
function main(): void {
  println(join("/a/", "b"))
  println(join("/a", "/b"))
  println(dirname("/a/b/c.nm"))
  println(basename("/a/b/c.nm"))
  println(extname("foo.tar.gz"))
  println(`ext_dot=[${extname(".gitignore")}]`)
  println(`ext_dir=[${extname("a.b/c")}]`)
  println(normalize("/a/b/../c/./d"))
  println(normalize("/../a"))
  println(normalize("../../a"))
  println(normalize(""))
  println(normalize("/"))
  println(normalize("a/b/"))
  println(isAbsolute("/x"))
  println(isAbsolute("x"))
}
"#;
    let (stdout, stderr, ok) = run_with_arc_debug("std_path", src);
    assert!(ok, "stderr: {stderr}");
    assert_eq!(
        stdout.replace('\\', "/"),
        "/a/b\n/b\n/a/b\nc.nm\n.gz\next_dot=[]\next_dir=[]\n/a/c/d\n/a\n../../a\n.\n/\na/b\ntrue\nfalse"
    );
    assert_eq!(stderr, "ARC_LIVE=0", "leak: {stderr}");
}

#[test]
fn std_strings_utf8_methods_and_from_code_point() {
    let src = r#"
import { println } from "std/io"
import { fromCodePoint } from "std/strings"
function main(): void {
  const s = "hi🦀!"
  println(s.charCount())
  const cs = s.chars()
  println(cs.length)
  println(cs[2])
  const cp = s.codePointAt(2)
  if (cp != null) { println(cp) } else { println(-1) }
  println(s.codePointAt(99) == null)
  println(s.slice(1, 3))
  println(s.slice(-2, 2))
  println(`empty=[${s.slice(3, 1)}]`)
  println(s.indexOf("🦀"))
  println(s.indexOf(""))
  println(s.indexOf("z"))
  println(fromCodePoint(129408))
  println(`surr=[${fromCodePoint(55296)}]`)
}
"#;
    let (stdout, stderr, ok) = run_with_arc_debug("std_strings_utf8", src);
    assert!(ok, "stderr: {stderr}");
    assert_eq!(
        stdout,
        "4\n4\n🦀\n129408\ntrue\ni🦀\nhi\nempty=[]\n2\n0\n-1\n🦀\nsurr=[]"
    );
    assert_eq!(stderr, "ARC_LIVE=0", "leak: {stderr}");
}

#[test]
fn std_math_functions() {
    let src = r#"
import { println } from "std/io"
import { abs, floor, ceil, round, sqrt, pow, min, max, clamp, sin, cos, PI, E } from "std/math"
function main(): void {
  println(abs(-3.5))
  println(abs(-7))
  println(abs(-9223372036854775807 - 1))
  println(floor(2.9))
  println(ceil(2.1))
  println(round(2.5))
  println(sqrt(9.0))
  println(pow(2.0, 10.0))
  println(min(3.0, 1.5))
  println(max(3.0, 1.5))
  println(min(3, -1))
  println(max(3, -1))
  println(clamp(5.0, 10.0, 2.0))
  println(sin(0.0))
  println(cos(0.0))
  println(PI() > 3.14 && PI() < 3.15)
  println(E() > 2.71 && E() < 2.72)
}
"#;
    let program = parse(src).unwrap();
    check(&program).unwrap();
    let c = emit_c(&program).unwrap();
    let tmp = std::env::temp_dir();
    let stamp = std::process::id();
    let c_path = tmp.join(format!("nami_std_math_{stamp}.c"));
    let bin_path = tmp.join(format!("nami_std_math_{stamp}"));
    std::fs::write(&c_path, &c).unwrap();
    let status = std::process::Command::new(test_cc())
        .args(if cfg!(windows) {
            vec!["-O1", "-g", "-std=c11", "-DNAMI_ARC_DEBUG", "-o"]
        } else {
            vec![
                "-O1",
                "-g",
                "-std=c11",
                "-DNAMI_ARC_DEBUG",
                "-fsanitize=undefined",
                "-o",
            ]
        })
        .arg(&bin_path)
        .arg(&c_path)
        .arg("-lm")
        .status()
        .unwrap();
    assert!(status.success(), "cc failed:\n{c}");
    let out = std::process::Command::new(&bin_path).output().unwrap();
    let _ = std::fs::remove_file(&c_path);
    let _ = std::fs::remove_file(&bin_path);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    let stderr = String::from_utf8_lossy(&out.stderr).replace("\r\n", "\n");
    assert_eq!(
        stdout,
        "3.5\n7\n-9223372036854775808\n2\n3\n3\n3\n1024\n1.5\n3\n-1\n3\n10\n0\n1\ntrue\ntrue\n"
    );
    assert!(stderr.contains("ARC_LIVE=0"), "stderr: {stderr}");
}

#[test]
fn std_time_helpers() {
    let src = r#"
import { println } from "std/io"
import { now, nowSec, monotonic, sleep, iso, format } from "std/time"
function main(): void {
  println(iso(0))
  println(iso(1700000000123))
  println(iso(-1))
  println(format(0, "%Y/%m/%d"))
  println(`empty=[${format(0, "")}]`)
  println(now() > 0)
  println(nowSec() > 0)
  const t0 = monotonic()
  sleep(20)
  const t1 = monotonic()
  println(t1 >= t0)
}
"#;
    let (stdout, stderr, ok) = run_with_arc_debug("std_time", src);
    assert!(ok, "stderr: {stderr}");
    assert_eq!(
        stdout,
        "1970-01-01T00:00:00.000Z\n2023-11-14T22:13:20.123Z\n1969-12-31T23:59:59.999Z\n1970/01/01\nempty=[]\ntrue\ntrue\ntrue"
    );
    assert_eq!(stderr, "ARC_LIVE=0", "leak: {stderr}");
}

#[test]
fn std_http_server_roundtrip() {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::process::{Child, Command};
    use std::time::{Duration, Instant};

    struct ChildGuard(Child);
    impl Drop for ChildGuard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);

    let src = format!(
        r#"
import {{ serveOn, text, json, status, HttpRequest, HttpResponse }} from "std/http"
import {{ exit }} from "std/os"
function main(): void {{
  const [ok, err] = serveOn("localhost", {port}, (req: HttpRequest) => {{
    if (req.path == "/hello") {{
      const resp = text(200, `hi:${{req.query}}`)
      return resp
    }}
    if (req.path == "/echo") {{
      return json(200, req.body)
    }}
    if (req.path == "/crlf") {{
      let hdrs: Map<string, string> = {{}}
      hdrs.set("X-Bad", "ok\r\nX-Injected: evil")
      hdrs.set("X-Good", "safe")
      const r: HttpResponse = {{ status: 200, headers: hdrs, body: "clean" }}
      return r
    }}
    return status(404)
  }})
  if (err != null) {{ exit(1) }}
}}
"#
    );

    let program = parse(&src).unwrap();
    check(&program).unwrap();
    let c = emit_c(&program).unwrap();
    let tmp = std::env::temp_dir();
    let stamp = std::process::id();
    let c_path = tmp.join(format!("nami_http_srv_{stamp}.c"));
    let bin_path = tmp.join(format!("nami_http_srv_{stamp}"));
    std::fs::write(&c_path, &c).unwrap();
    let status = Command::new(test_cc())
        .args(["-O2", "-std=c11", "-o"])
        .arg(&bin_path)
        .arg(&c_path)
        .args(if cfg!(windows) {
            &["-lws2_32", "-lm"][..]
        } else {
            &["-lm"][..]
        })
        .status()
        .unwrap();
    assert!(status.success(), "cc failed for http server:\n{c}");

    let child = Command::new(&bin_path).spawn().unwrap();
    let _guard = ChildGuard(child);

    // Wait for server socket to listen
    let addr = format!("127.0.0.1:{port}");
    let start = Instant::now();
    loop {
        if TcpStream::connect(&addr).is_ok() {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "server did not start"
        );
        std::thread::sleep(Duration::from_millis(20));
    }

    let send_raw = |raw: &[u8]| -> String {
        let mut s = TcpStream::connect(&addr).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        s.write_all(raw).unwrap();
        let mut buf = String::new();
        s.read_to_string(&mut buf).unwrap();
        buf
    };

    // 1. GET with query
    let r1 = send_raw(b"GET /hello?name=nami HTTP/1.1\r\nHost: localhost\r\n\r\n");
    assert!(r1.starts_with("HTTP/1.1 200 OK\r\n"), "r1={r1}");
    assert!(r1.ends_with("hi:name=nami"), "r1={r1}");

    // 2. Single-packet POST with headers + body together (C3)
    let body = "{\"ok\":true}";
    let req2 = format!(
        "POST /echo HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    let r2 = send_raw(req2.as_bytes());
    assert!(r2.starts_with("HTTP/1.1 200 OK\r\n"), "r2={r2}");
    assert!(r2.ends_with(body), "r2={r2}");

    // 3. Malformed request line -> 400
    let r3 = send_raw(b"BAD\r\n\r\n");
    assert!(r3.starts_with("HTTP/1.1 400 Bad Request\r\n"), "r3={r3}");

    // 4. Oversized Content-Length (>10 MiB) -> 413 (C3)
    let r4 =
        send_raw(b"POST /echo HTTP/1.1\r\nHost: localhost\r\nContent-Length: 10485761\r\n\r\n");
    assert!(
        r4.starts_with("HTTP/1.1 413 Payload Too Large\r\n"),
        "r4={r4}"
    );

    // 5. Response header with CRLF is dropped (H3)
    let r5 = send_raw(b"GET /crlf HTTP/1.1\r\nHost: localhost\r\n\r\n");
    assert!(r5.starts_with("HTTP/1.1 200 OK\r\n"), "r5={r5}");
    assert!(!r5.contains("X-Injected"), "CRLF injection leaked: {r5}");
    assert!(r5.contains("X-Good: safe\r\n"), "good header missing: {r5}");

    drop(_guard);
    let _ = std::fs::remove_file(&c_path);
    let _ = std::fs::remove_file(&bin_path);
}

#[test]
fn string_eq_releases_temporaries_zero_leaks() {
    let src = r#"
import { println } from "std/io"
function main(): void {
  const s = "  ok  "
  println(s.trim() == "ok")
  println(("a" + "b") != "cd")
  println(("x" + "y") == ("x" + "y"))
}
"#;
    let (stdout, stderr, ok) = run_with_arc_debug("str_eq_tmp", src);
    assert!(ok, "stderr: {stderr}");
    assert_eq!(stdout, "true\ntrue\ntrue");
    assert_eq!(stderr, "ARC_LIVE=0", "leak: {stderr}");
}

#[test]
fn filter_map_fusion_guards_reused_and_call_expr() {
    let src = r#"
import { println } from "std/io"
function makeNums(): int[] {
  let res: int[] = []
  res.push(1)
  res.push(2)
  res.push(3)
  res.push(4)
  return res
}
function main(): void {
  const a: int[] = [1, 2, 3, 4]
  const evens = a.filter(x => x % 2 == 0)
  const doubled = evens.map(x => x * 2)
  println(evens.length)
  println(doubled[0])
  const f = makeNums().filter(x => x > 1)
  const m = f.map(x => x + 10)
  println(m.length)
  println(m[0])
}
"#;
    let (stdout, stderr, ok) = run_with_arc_debug("hof_fusion_guard", src);
    assert!(ok, "stderr: {stderr}");
    assert_eq!(stdout, "2\n4\n3\n12");
    assert_eq!(stderr, "ARC_LIVE=0", "leak: {stderr}");
}

#[test]
fn std_crypto_zero_leaks() {
    let src = r#"
import { println } from "std/io"
import { sha256, hmacSha256, toHex, fromHex, toBase64, fromBase64 } from "std/crypto"

function main(): void {
  println(sha256("hello"))
  println(hmacSha256("key", "The quick brown fox jumps over the lazy dog"))
  const h = toHex("nami")
  println(h)
  const [hd, herr] = fromHex(h)
  if (herr == null) {
    println(hd)
  }
  const [badH, badHErr] = fromHex("abc")
  println(badHErr != null)
  const b = toBase64("nami-lang")
  println(b)
  const [bd, berr] = fromBase64(b)
  if (berr == null) {
    println(bd)
  }
}
"#;
    let (stdout, stderr, ok) = run_with_arc_debug("std_crypto", src);
    assert!(ok, "stderr: {stderr}");
    assert_eq!(
        stdout,
        "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824\nf7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8\n6e616d69\nnami\ntrue\nbmFtaS1sYW5n\nnami-lang"
    );
    assert_eq!(stderr, "ARC_LIVE=0", "leak: {stderr}");
}

#[test]
fn std_regex_zero_leaks() {
    let src = r##"
import { println } from "std/io"
import { match, find, findAll, replace, replaceAll, split } from "std/regex"

function main(): void {
  const [m, merr] = match("^[a-z]+-[0-9]+$", "nami-42")
  if (merr == null) {
    println(m)
  }
  const [f, ferr] = find("[0-9]+", "abc 123 def 456")
  if (ferr != null) {
    println("ERR")
  } else {
    if (f != null) {
      println(f)
    }
  }
  const [all, aerr] = findAll("[0-9]+", "a1 b22 c333")
  if (aerr == null) {
    println(all.length)
    println(all[1])
  }
  const [r1, r1err] = replace("[0-9]+", "id=10 next=20", "#")
  if (r1err == null) {
    println(r1)
  }
  const [r2, r2err] = replaceAll("[0-9]+", "id=10 next=20", "#")
  if (r2err == null) {
    println(r2)
  }
  const [parts, serr] = split(",[ ]*", "a, b,c,  d")
  if (serr == null) {
    println(parts.length)
    println(parts[3])
  }
  const [bad, badErr] = match("[unclosed", "abc")
  println(badErr != null)
}
"##;
    let (stdout, stderr, ok) = run_with_arc_debug("std_regex", src);
    assert!(ok, "stderr: {stderr}");
    assert_eq!(
        stdout,
        "true\n123\n3\n22\nid=# next=20\nid=# next=#\n4\nd\ntrue"
    );
    assert_eq!(stderr, "ARC_LIVE=0", "leak: {stderr}");
}

#[test]
fn std_cli_zero_leaks() {
    let src = r#"
import { println } from "std/io"
import { parseFlags, flag, has, positionals } from "std/cli"

function main(): void {
  const flags = parseFlags()
  println(flags.length)
  println(has("missing"))
  const v = flag("missing")
  println(v == null)
  const pos = positionals()
  println(pos.length)
}
"#;
    let (stdout, stderr, ok) = run_with_arc_debug("std_cli", src);
    assert!(ok, "stderr: {stderr}");
    assert_eq!(stdout, "0\nfalse\ntrue\n0");
    assert_eq!(stderr, "ARC_LIVE=0", "leak: {stderr}");
}

#[test]
fn std_http_request_error_zero_leaks() {
    let src = r#"
import { println } from "std/io"
import { request, HttpClientRequest } from "std/http"

function main(): void {
  let hdrs: Map<string, string> = {}
  hdrs.set("X-Test", "1")
  const req: HttpClientRequest = {
    method: "GET",
    url: "ftp://invalid.example.com",
    headers: hdrs,
    body: "",
    timeoutMs: 500
  }
  const [resp, err] = request(req)
  if (err != null) {
    println(true)
  } else {
    println(resp.status)
  }
}
"#;
    let (stdout, stderr, ok) = run_with_arc_debug("std_http_req", src);
    assert!(ok, "stderr: {stderr}");
    assert_eq!(stdout, "true");
    assert_eq!(stderr, "ARC_LIVE=0", "leak: {stderr}");
}

#[test]
fn std_json_direct_decode_encode_zero_leaks() {
    let src = r#"
import { println } from "std/io"
import { decode, encode } from "std/json"

type User = {
  id: int
  name: string
  active: bool
  note?: string
}

function main(): void {
  const raw = "{\"id\":7,\"name\":\"Nami\",\"active\":true,\"extra\":99}"
  const [u, err] = decode<User>(raw)
  if (err != null) {
    println("ERR")
    return
  }
  println(u.id)
  println(u.name)
  println(u.active)
  println(u.note == null)
  const enc = encode(u)
  println(enc)
  const [bad, badErr] = decode<User>("{\"id\":7}")
  println(badErr != null)
}
"#;
    let (stdout, stderr, ok) = run_with_arc_debug("std_json_serde", src);
    assert!(ok, "stderr: {stderr}");
    assert_eq!(
        stdout,
        "7\nNami\ntrue\ntrue\n{\"id\":7,\"name\":\"Nami\",\"active\":true,\"note\":null}\ntrue"
    );
    assert_eq!(stderr, "ARC_LIVE=0", "leak: {stderr}");
}

#[test]
fn tuple_return_of_owned_locals_retains_elements_zero_leaks() {
    let src = r#"
import { println } from "std/io"

type User = {
  id!: int
  name: string
}

function mkS(n: int): [string, Error?] {
  const s = "user-" + toString(n)
  return [s, null]
}

function mkA(n: int): [int[], Error?] {
  let a: int[] = []
  a.push(n)
  a.push(n + 1)
  return [a, null]
}

function mkU(n: int): [User, Error?] {
  const u: User = { id: n, name: "user-" + toString(n) }
  return [u, null]
}

function main(): void {
  const [s, e1] = mkS(7)
  if (e1 != null) { return }
  println(s)
  const [a, e2] = mkA(5)
  if (e2 != null) { return }
  println(a.length)
  const [u, e3] = mkU(9)
  if (e3 != null) { return }
  println(`${u.id:04d} ${u.name}`)
}
"#;
    let (stdout, stderr, ok) = run_with_arc_debug("tuple_ret_owned", src);
    assert!(ok, "stderr: {stderr}");
    assert_eq!(stdout, "user-7\n2\n0009 user-9");
    assert_eq!(stderr, "ARC_LIVE=0", "leak: {stderr}");
}

#[test]
fn std_regex_pike_vm_semantics_and_guardrails_zero_leaks() {
    let src = r#"
import { println } from "std/io"
import { match, find, findAll, replaceAll, split } from "std/regex"

function expectErr(pattern: string, text: string): bool {
  const [m, err] = match(pattern, text)
  if (err != null) {
    return true
  }
  return false
}

function main(): void {
  // Leftmost-first alternation (a|ab on "ab" -> "a")
  const [mAlt, eAlt] = find("a|ab", "ab")
  if (eAlt != null) { println("ERR"); return }
  println((mAlt ?? "") == "a")

  // Lazy quantifier
  const [mLazy, eLazy] = find("<.*?>", "<a><b>")
  if (eLazy != null) { println("ERR"); return }
  println((mLazy ?? "") == "<a>")

  // Non-capturing group + ASCII shorthands + POSIX class
  const [mAll, eAll] = findAll("(?:\\d+|[[:upper:]]+)", "id=42 OK 99")
  if (eAll != null) { println("ERR"); return }
  println(mAll.length == 3 && mAll[0] == "42" && mAll[1] == "OK" && mAll[2] == "99")

  // UTF-8 multi-byte / emoji matching
  const [mEmoji, eEmoji] = find("a.b", "a🚀b")
  if (eEmoji != null) { println("ERR"); return }
  println((mEmoji ?? "") == "a🚀b")

  // Non-ASCII character class range
  const [mGreek, eGreek] = find("[α-ω]+", "123αβγ456")
  if (eGreek != null) { println("ERR"); return }
  println((mGreek ?? "") == "αβγ")

  // Anti-infinite loop & last_match_end rule on nullable repeat
  const [mZero, eZero] = replaceAll("a*", "ab", "X")
  if (eZero != null) { println("ERR"); return }
  println(mZero == "XbX")

  const [mEvil, eEvil] = match("(a*)*", "aaaaaaaaaa")
  if (eEvil != null) { println("ERR"); return }
  println(mEvil)

  // Anchor ^ must not match at middle offset during findAll
  const [mBol, eBol] = findAll("^a", "a_a_a")
  if (eBol != null) { println("ERR"); return }
  println(mBol.length == 1 && mBol[0] == "a")

  // Split with empty matches & UTF-8
  const [parts, eSplit] = split(",", "α,β,γ")
  if (eSplit != null) { println("ERR"); return }
  println(parts.length == 3 && parts[1] == "β")

  // Explicit rejections (backreference, lookaround, named group, inline flag, overflow)
  println(
    expectErr("(a)\\1", "aa") &&
    expectErr("(?=a)", "a") &&
    expectErr("(?<=a)b", "ab") &&
    expectErr("(?<name>a)", "a") &&
    expectErr("(?i)a", "A") &&
    expectErr("a{99999999999999999999}", "a") &&
    expectErr("((a{100}){100}){100}", "a")
  )

  // {0} / {0,0} quantifier
  const [mZ0, eZ0] = match("^a{0}b$", "b")
  if (eZ0 != null) { println("ERR"); return }
  println(mZ0)
}
"#;
    let (stdout, stderr, ok) = run_with_arc_debug("std_regex_pike_vm", src);
    assert!(ok, "stderr: {stderr}");
    assert_eq!(
        stdout,
        "true\ntrue\ntrue\ntrue\ntrue\ntrue\ntrue\ntrue\ntrue\ntrue\ntrue"
    );
    assert_eq!(stderr, "ARC_LIVE=0", "leak: {stderr}");
}

#[test]
fn std_path_windows_and_posix_edge_cases_zero_leaks() {
    let src = r#"
import { println } from "std/io"
import { isAbsolute, dirname, join, normalize } from "std/path"

function main(): void {
  println(isAbsolute("C:\\foo"))
  println(isAbsolute("C:/foo"))
  println(isAbsolute("\\\\server\\share\\file"))
  println(!isAbsolute("C:foo"))
  println(dirname("C:\\") == "C:\\" || dirname("C:\\") == "C:/")
  const j = join("a", "b")
  const n = normalize("a/b\\..\\c")
  println(j.length == 3)
  println(n.length == 3)
}
"#;
    let (stdout, stderr, ok) = run_with_arc_debug("std_path_win_posix", src);
    assert!(ok, "stderr: {stderr}");
    assert_eq!(stdout, "true\ntrue\ntrue\ntrue\ntrue\ntrue\ntrue");
    assert_eq!(stderr, "ARC_LIVE=0", "leak: {stderr}");
}

#[test]
fn http_emits_nami_net_abstraction_and_detects_usage() {
    let src = r#"
import { println } from "std/io"
import { request, HttpClientRequest } from "std/http"

function main(): void {
  let h: Map<string, string> = {}
  const req: HttpClientRequest = {
    method: "GET",
    url: "http://127.0.0.1:1/health",
    headers: h,
    body: "",
    timeoutMs: 100
  }
  const [_, err] = request(req)
  if (err != null) {
    println("ok")
  }
}
"#;
    let program = parse(src).unwrap();
    check(&program).unwrap();
    assert!(program_uses_http(&program));
    let c = emit_c(&program).unwrap();
    assert!(c.contains("NAMI_NET_H"));
    assert!(c.contains("nami_sock_valid("));
    assert!(c.contains("nami_set_nonblock("));
    assert!(c.contains("nami_net_init()"));
    assert!(c.contains("WSAPoll("));
    assert!(c.contains("nami_net_recv("));
    assert!(c.contains("nami_net_send("));
    assert!(c.contains("WIN32_LEAN_AND_MEAN"));
}

#[test]
fn branch_aware_arc_short_circuit_and_coalesce_zero_leaks() {
    let src = r#"
import { println } from "std/io"

type Profile = {
  name: string
}

function makeStr(tag: string): string {
  return "owned-" + tag
}

function maybeStr(present: bool): string? {
  if (present) {
    return "present-" + "val"
  }
  return null
}

function maybeProfile(present: bool): Profile? {
  if (present) {
    const p: Profile = { name: "Nami-" + "dev" }
    return p
  }
  return null
}

function pickResult(ok: bool): [string, Error?] {
  if (ok) {
    const s = makeStr("ok")
    return [s, null]
  }
  const e = "err-" + "msg"
  return ["", Error(e)]
}

function main(): void {
  // Short-circuit ?? with owned temporary on both sides
  const a = maybeStr(true) ?? makeStr("unused")
  const b = maybeStr(false) ?? makeStr("used")
  println(a)
  println(b)

  // Short-circuit && and || with owned temporaries inside RHS
  const c = false && (makeStr("skip1") == "skip1")
  const d = true || (makeStr("skip2") == "skip2")
  println(c)
  println(d)

  // Chained ?. + ?? on nullable struct returning owned temporary
  const n1 = maybeProfile(true)?.name ?? makeStr("fb1")
  const n2 = maybeProfile(false)?.name ?? makeStr("fb2")
  println(n1)
  println(n2)

  // Tuple-literal return in both branches
  const [r1, e1] = pickResult(true)
  if (e1 != null) { println("ERR"); return }
  println(r1)
  const [r2, e2] = pickResult(false)
  if (e2 != null) {
    println(e2.message)
  } else {
    println(r2)
  }
}
"#;
    let (stdout, stderr, ok) = run_with_arc_debug("branch_aware_arc", src);
    assert!(ok, "stderr: {stderr}");
    assert_eq!(
        stdout,
        "present-val\nowned-used\nfalse\ntrue\nNami-dev\nowned-fb2\nowned-ok\nerr-msg"
    );
    assert_eq!(stderr, "ARC_LIVE=0", "leak: {stderr}");
}

#[test]
fn serve_with_options_reuse_port_and_validation() {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::process::{Child, Command};
    use std::time::Duration;

    struct ChildGuard(Option<Child>);
    impl Drop for ChildGuard {
        fn drop(&mut self) {
            if let Some(mut c) = self.0.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
        }
    }

    // 1. Validate invalid port error handling
    let bad_src = r#"
import { println } from "std/io"
import { serveWithOptions, ServeOptions, HttpRequest, HttpResponse, text } from "std/http"

function main(): void {
  const opts: ServeOptions = { host: "127.0.0.1", port: 70000, reusePort: true, backlog: 0 }
  const [ok, err] = serveWithOptions(opts, (req: HttpRequest): HttpResponse => text(200, req.path))
  if (err != null) {
    println(err.message)
    return
  }
  println(ok)
}
"#;
    let (stdout, stderr, ok) = run_with_arc_debug("serve_opts_invalid_port", bad_src);
    assert!(ok, "stderr: {stderr}");
    assert_eq!(stdout, "invalid port");
    assert_eq!(stderr, "ARC_LIVE=0", "leak: {stderr}");

    // 2. Two-process SO_REUSEPORT test on POSIX (ephemeral port + Drop cleanup guard)
    #[cfg(unix)]
    {
        let probe = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let port = probe.local_addr().unwrap().port();
        drop(probe);

        let srv_src = format!(
            r#"
import {{ eprintln }} from "std/io"
import {{ serveWithOptions, ServeOptions, HttpRequest, HttpResponse, text }} from "std/http"

function main(): void {{
  const opts: ServeOptions = {{ host: "127.0.0.1", port: {port}, reusePort: true, backlog: 64 }}
  const [ok, err] = serveWithOptions(opts, (req: HttpRequest): HttpResponse => text(200, "ok"))
  if (err != null) {{
    eprintln(err.message)
    return
  }}
  if (!ok) {{
    eprintln("serveWithOptions returned false")
    return
  }}
}}
"#
        );
        let program = parse(&srv_src).unwrap();
        check(&program).unwrap();
        let c = emit_c(&program).unwrap();
        let tmp_dir = std::env::temp_dir();
        let stamp = std::process::id();
        let c_path = tmp_dir.join(format!("nami_reuseport_{stamp}.c"));
        let bin_path = tmp_dir.join(format!("nami_reuseport_{stamp}"));
        std::fs::write(&c_path, &c).unwrap();
        let status = Command::new(test_cc())
            .args(["-O2", "-std=c11", "-o"])
            .arg(&bin_path)
            .arg(&c_path)
            .arg("-lm")
            .status()
            .expect("cc reuseport server");
        let _ = std::fs::remove_file(&c_path);
        assert!(status.success(), "cc failed for reuseport server");

        let _p1 = ChildGuard(Some(Command::new(&bin_path).spawn().expect("spawn srv1")));
        let _p2 = ChildGuard(Some(Command::new(&bin_path).spawn().expect("spawn srv2")));

        let addr = format!("127.0.0.1:{port}");
        let mut ready = false;
        for _ in 0..30 {
            if TcpStream::connect(&addr).is_ok() {
                ready = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(ready, "reusePort servers did not become ready on {addr}");

        // Send parallel requests across multiple threads
        let handles: Vec<_> = (0..8)
            .map(|_| {
                let a = addr.clone();
                std::thread::spawn(move || {
                    let mut s = TcpStream::connect(&a).expect("connect");
                    s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
                    s.write_all(b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
                        .unwrap();
                    let mut resp = String::new();
                    s.read_to_string(&mut resp).unwrap();
                    assert!(resp.contains("200 OK"), "bad resp: {resp}");
                    assert!(resp.ends_with("ok"), "bad body: {resp}");
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        drop(_p1);
        drop(_p2);
        let _ = std::fs::remove_file(&bin_path);
    }
}

#[test]
fn arc_debug_return_temp_json_response_no_leak() {
    let src = r#"
import { println } from "std/io"
import { json, text, status, HttpResponse } from "std/http"
import { parse, stringify } from "std/json"

function handleJson(body: string): HttpResponse {
  const [doc, err] = parse(body)
  if (err != null) {
    return json(400, "{\"error\":\"invalid JSON\"}")
  }
  return json(200, stringify(doc))
}

function handleText(body: string): HttpResponse {
  const [doc, err] = parse(body)
  if (err != null) {
    return status(400)
  }
  return text(200, stringify(doc))
}

function main(): void {
  const payload = "{\"name\":\"Nami\",\"version\":2,\"fast\":true,\"tags\":[\"typed\",\"arc\",\"native\"],\"nested\":{\"a\":10,\"b\":20,\"c\":30}}"
  let total = 0
  for (let i = 0; i < 1000; i = i + 1) {
    const r1 = handleJson(payload)
    total = total + r1.body.length
    const r2 = handleText(payload)
    total = total + r2.body.length
  }
  println(total)
}
"#;
    let (stdout, stderr, ok) = run_with_arc_debug("return_temp_json_response", src);
    assert!(
        ok,
        "return_temp_json_response failed:\nstdout={stdout}\nstderr={stderr}"
    );
    assert_eq!(stdout.trim(), "206000", "unexpected stdout: {stdout}");
    assert!(
        stderr.contains("ARC_LIVE=0"),
        "expected ARC_LIVE=0, got stderr:\n{stderr}"
    );
}

#[test]
fn std_crypto_hardening_primitives_zero_leaks() {
    let src = r#"
import { println } from "std/io"
import { randomBytes, randomHex, timingSafeEqual, timingSafeEqualBytes, sha256Bytes, hmacSha256Bytes, toBase64Url, fromBase64Url } from "std/crypto"

function main(): void {
  const [rb, rerr] = randomBytes(32)
  if (rerr != null) { println("rb_err"); return }
  println(`rb_len=${rb.length}`)
  println(`rb_eq=${timingSafeEqualBytes(rb, rb)}`)

  const [_, badErr] = randomBytes(-1)
  println(`bad_err=${badErr != null}`)

  const [hx, herr] = randomHex(16)
  if (herr != null) { println("hx_err"); return }
  println(`hx_len=${hx.length}`)
  println(`ct_eq=${timingSafeEqual("abc", "abc")}`)
  println(`ct_neq=${timingSafeEqual("abc", "abd")}`)
  println(`ct_len=${timingSafeEqual("abc", "abcd")}`)

  const data: u8[] = [104, 105, 0, 33]
  const key: u8[] = [107, 101, 121]
  const sh = sha256Bytes(data)
  const hm = hmacSha256Bytes(key, data)
  println(`sha_len=${sh.length}`)
  println(`hmac_len=${hm.length}`)

  const enc = toBase64Url("session:alice+bob/1==")
  const [dec, derr] = fromBase64Url(enc)
  if (derr != null) { println("b64url_err"); return }
  println(`b64url_ok=${dec == "session:alice+bob/1=="}`)
}
"#;
    let (stdout, stderr, ok) = run_with_arc_debug("crypto_hardening_primitives", src);
    assert!(
        ok,
        "crypto_hardening_primitives failed:\nstdout={stdout}\nstderr={stderr}"
    );
    assert!(stdout.contains("rb_len=32"), "stdout={stdout}");
    assert!(stdout.contains("rb_eq=true"), "stdout={stdout}");
    assert!(stdout.contains("bad_err=true"), "stdout={stdout}");
    assert!(stdout.contains("hx_len=32"), "stdout={stdout}");
    assert!(stdout.contains("ct_eq=true"), "stdout={stdout}");
    assert!(stdout.contains("ct_neq=false"), "stdout={stdout}");
    assert!(stdout.contains("ct_len=false"), "stdout={stdout}");
    assert!(stdout.contains("sha_len=64"), "stdout={stdout}");
    assert!(stdout.contains("hmac_len=64"), "stdout={stdout}");
    assert!(stdout.contains("b64url_ok=true"), "stdout={stdout}");
    assert!(
        stderr.contains("ARC_LIVE=0"),
        "expected ARC_LIVE=0, got stderr:\n{stderr}"
    );
}

#[test]
fn std_http_web_helpers_and_signed_cookies_zero_leaks() {
    // Intentionally imports ONLY std/http to verify crypto_runtime.rs auto-emission.
    let src = r#"
import { println } from "std/io"
import { decodeURI, parseQuery, parseForm, safePath, parseCookies, formatCookie, signCookie, verifyCookie, parseMultipart, CookieOptions, FormPart } from "std/http"

function main(): void {
  const [pd, pderr] = decodeURI("hello%20world%21")
  if (pderr != null) { println("pd_err"); return }
  println(`pd=true:${pd}`)

  const q = parseQuery("a=1&b=hello+world")
  println(`q=${q.get("a") ?? ""}|${q.get("b") ?? ""}`)

  const f = parseForm("user=nuku&role=admin%2Bdev")
  println(`f=${f.get("user") ?? ""}|${f.get("role") ?? ""}`)

  const [sp, sperr] = safePath("/assets/./css/../app.css")
  if (sperr != null) { println("sp_err"); return }
  println(`sp=true:${sp}`)
  const [_t, travErr] = safePath("/%2e%2e/etc/passwd")
  println(`trav=${travErr != null}`)
  const [_n, nulErr] = safePath("/img%00.png")
  println(`nul=${nulErr != null}`)

  const ck = parseCookies("sid=abc123; theme=dark")
  println(`ck=${ck.get("sid") ?? ""}|${ck.get("theme") ?? ""}`)

  const opts: CookieOptions = { sameSite: "Lax", secure: true, maxAge: 3600 }
  const sc = formatCookie("sid", "xyz", opts)
  println(`sc=${sc}`)

  const tok = signCookie("user:42", "my-secret")
  const [val, verr] = verifyCookie(tok, "my-secret")
  if (verr != null) { println("v_err"); return }
  println(`v_ok=true:${val}`)
  const [_bv, badV] = verifyCookie(tok, "wrong-secret")
  println(`v_bad=${badV != null}`)

  const mpBody: u8[] = [
    45,45,98,13,10,
    67,111,110,116,101,110,116,45,68,105,115,112,111,115,105,116,105,111,110,58,32,
    102,111,114,109,45,100,97,116,97,59,32,110,97,109,101,61,34,102,34,13,10,13,10,
    65,0,66,13,10,
    45,45,98,45,45,13,10
  ]
  const [parts, mperr] = parseMultipart("multipart/form-data; boundary=b", mpBody)
  if (mperr != null) { println("mp_err"); return }
  println(`mp=${parts.length}:${parts[0].name}:${parts[0].data.length}`)
}
"#;
    let (stdout, stderr, ok) = run_with_arc_debug("http_web_helpers", src);
    assert!(
        ok,
        "http_web_helpers failed:\nstdout={stdout}\nstderr={stderr}"
    );
    assert!(stdout.contains("pd=true:hello world!"), "stdout={stdout}");
    assert!(stdout.contains("q=1|hello world"), "stdout={stdout}");
    assert!(stdout.contains("f=nuku|admin+dev"), "stdout={stdout}");
    assert!(
        stdout.contains("sp=true:/assets/app.css"),
        "stdout={stdout}"
    );
    assert!(stdout.contains("trav=true"), "stdout={stdout}");
    assert!(stdout.contains("nul=true"), "stdout={stdout}");
    assert!(stdout.contains("ck=abc123|dark"), "stdout={stdout}");
    assert!(
        stdout.contains("sc=sid=xyz; Path=/; Max-Age=3600; HttpOnly; Secure; SameSite=Lax"),
        "stdout={stdout}"
    );
    assert!(stdout.contains("v_ok=true:user:42"), "stdout={stdout}");
    assert!(stdout.contains("v_bad=true"), "stdout={stdout}");
    assert!(stdout.contains("mp=1:f:3"), "stdout={stdout}");
    assert!(
        stderr.contains("ARC_LIVE=0"),
        "expected ARC_LIVE=0, got stderr:\n{stderr}"
    );
}

#[test]
#[cfg(unix)]
fn std_http_server_hardening_wire_level() {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::process::{Command, Stdio};
    use std::time::Duration;

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
    let port = listener.local_addr().unwrap().port();
    drop(listener);

    let src = format!(
        r#"
import {{ exit }} from "std/os"
import {{ serveOn, text, bytes, redirect, status, HttpRequest, HttpResponse, HttpHeader }} from "std/http"

function main(): void {{
  const [ok, err] = serveOn("127.0.0.1", {port}, (req: HttpRequest): HttpResponse => {{
    if (req.path == "/bytes") {{
      const png: u8[] = [137, 80, 78, 71, 0, 10, 26, 10]
      return bytes(200, "image/png", png)
    }}
    if (req.path == "/cookies") {{
      const cks: string[] = ["sid=1; Path=/; HttpOnly", "XSRF-TOKEN=abc; Path=/"]
      const h1: HttpHeader = {{ name: "Vary", value: "Origin" }}
      const h2: HttpHeader = {{ name: "Vary", value: "Accept" }}
      const rh: HttpHeader[] = [h1, h2]
      const r: HttpResponse = {{
        status: 200,
        headers: {{}},
        body: "ok",
        setCookies: cks,
        rawHeaders: rh
      }}
      return r
    }}
    if (req.path == "/204") {{
      return status(204)
    }}
    if (req.path == "/304") {{
      return status(304)
    }}
    if (req.path == "/redir") {{
      return redirect(303, "/dashboard")
    }}
    if (req.path == "/hdrs") {{
      const ck = req.headers.get("cookie") ?? ""
      const xh = req.headers.get("x-trim") ?? ""
      return text(200, `${{ck}}|${{xh}}|${{req.body}}`)
    }}
    if (req.path == "/headtest") {{
      return text(200, "abcdef")
    }}
    return text(404, "missing")
  }})
  if (err != null) {{
    exit(1)
  }}
}}
"#
    );

    let program = nami_parser::parse(&src).expect("parse");
    nami_types::check(&program).expect("typecheck");
    let c = emit_c(&program).expect("emit_c");
    let c_path = std::env::temp_dir().join(format!("nami_http_harden_{}.c", std::process::id()));
    let bin_path = std::env::temp_dir().join(format!("nami_http_harden_{}", std::process::id()));
    std::fs::write(&c_path, c).expect("write c");
    let cc = Command::new("cc")
        .args([
            "-std=c11",
            "-O2",
            "-DNAMI_ARC_DEBUG",
            c_path.to_str().unwrap(),
            "-o",
            bin_path.to_str().unwrap(),
        ])
        .output()
        .expect("cc");
    let _ = std::fs::remove_file(&c_path);
    assert!(
        cc.status.success(),
        "cc failed:\n{}",
        String::from_utf8_lossy(&cc.stderr)
    );

    let child = Command::new(&bin_path)
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn server");

    let addr = format!("127.0.0.1:{port}");
    let mut ready = false;
    for _ in 0..50 {
        if TcpStream::connect(&addr).is_ok() {
            ready = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(ready, "server did not start");

    let send_raw = |payload: &[u8]| -> Vec<u8> {
        let mut s = TcpStream::connect(&addr).expect("connect");
        s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        s.write_all(payload).unwrap();
        let mut buf = Vec::new();
        s.read_to_end(&mut buf).unwrap();
        buf
    };

    // 1. Binary bytes with embedded \0
    let r = send_raw(b"GET /bytes HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
    let split = r.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let hdr = String::from_utf8_lossy(&r[..split]);
    assert!(hdr.contains("200 OK"), "hdr={hdr}");
    assert!(hdr.contains("Date: "), "missing Date header: {hdr}");
    assert_eq!(&r[split + 4..], &[137u8, 80, 78, 71, 0, 10, 26, 10]);

    // 2. Repeated Set-Cookie and rawHeaders
    let r = String::from_utf8_lossy(&send_raw(
        b"GET /cookies HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
    ))
    .into_owned();
    assert_eq!(r.matches("Set-Cookie:").count(), 2, "resp={r}");
    assert_eq!(r.matches("Vary:").count(), 2, "resp={r}");

    // 3. RFC 9110: 204 and 304 omit Content-Length
    let r204 = String::from_utf8_lossy(&send_raw(
        b"GET /204 HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
    ))
    .into_owned();
    assert!(r204.contains("204 No Content"), "resp={r204}");
    assert!(
        !r204.contains("Content-Length:"),
        "204 must omit Content-Length: {r204}"
    );

    let r304 = String::from_utf8_lossy(&send_raw(
        b"GET /304 HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
    ))
    .into_owned();
    assert!(r304.contains("304 Not Modified"), "resp={r304}");
    assert!(
        !r304.contains("Content-Length:"),
        "304 must omit Content-Length: {r304}"
    );

    // 4. HEAD keeps Content-Length without body
    let rhead = String::from_utf8_lossy(&send_raw(
        b"HEAD /headtest HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
    ))
    .into_owned();
    assert!(rhead.contains("Content-Length: 6"), "HEAD resp={rhead}");
    assert!(
        rhead.ends_with("\r\n\r\n"),
        "HEAD must have empty body: {rhead}"
    );

    // 5. 303 redirect
    let rred = String::from_utf8_lossy(&send_raw(
        b"GET /redir HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
    ))
    .into_owned();
    assert!(rred.contains("303 See Other"), "resp={rred}");
    assert!(rred.contains("Location: /dashboard"), "resp={rred}");

    // 6. Header spoofing (14-byte header name with "content-length" in value) + repeated Cookie + trailing OWS
    let rspoof = String::from_utf8_lossy(&send_raw(
        b"GET /hdrs HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Fake-Header1: content-length: 999\r\nCookie: a=1  \t\r\nCookie: b=2\r\nX-Trim:   val  \t\r\nConnection: close\r\n\r\n",
    ))
    .into_owned();
    assert!(rspoof.contains("200 OK"), "spoof resp={rspoof}");
    assert!(
        rspoof.ends_with("a=1; b=2|val|"),
        "joined/trimmed resp={rspoof}"
    );

    // 7. Transfer-Encoding: chunked valid request
    let rchunk = String::from_utf8_lossy(&send_raw(
        b"POST /hdrs HTTP/1.1\r\nHost: 127.0.0.1\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n",
    ))
    .into_owned();
    assert!(rchunk.contains("200 OK"), "chunk resp={rchunk}");
    assert!(
        rchunk.ends_with("||hello world"),
        "chunk body resp={rchunk}"
    );

    // 8. TE + CL smuggling rejected with 400
    let rsmug = String::from_utf8_lossy(&send_raw(
        b"POST /hdrs HTTP/1.1\r\nHost: 127.0.0.1\r\nTransfer-Encoding: chunked\r\nContent-Length: 5\r\nConnection: close\r\n\r\n0\r\n\r\n",
    ))
    .into_owned();
    assert!(rsmug.contains("400 Bad Request"), "smug resp={rsmug}");

    // 9. Missing Host in HTTP/1.1 rejected with 400
    let rnohost =
        String::from_utf8_lossy(&send_raw(b"GET /204 HTTP/1.1\r\nConnection: close\r\n\r\n"))
            .into_owned();
    assert!(rnohost.contains("400 Bad Request"), "nohost resp={rnohost}");

    // 10. Embedded NUL byte inside header block immediately rejected with 400
    let rnul = String::from_utf8_lossy(&send_raw(
        b"GET /204 HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Bad: a\0b\r\nConnection: close\r\n\r\n",
    ))
    .into_owned();
    assert!(rnul.contains("400 Bad Request"), "nul header resp={rnul}");

    // 11. Graceful shutdown via SIGINT
    let sig_ok = Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status()
        .expect("send SIGINT");
    assert!(sig_ok.success());
    let output = child.wait_with_output().expect("wait server");
    let _ = std::fs::remove_file(&bin_path);
    assert!(
        output.status.success(),
        "expected clean SIGINT exit, got {:?}, stderr={}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("ARC_LIVE=0"),
        "expected ARC_LIVE=0 on graceful shutdown, got stderr={stderr}"
    );
}

#[test]
#[cfg(unix)]
fn std_http_limits_multipart_cap_and_curl_crlf() {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::process::{Command, Stdio};
    use std::time::Duration;

    // A) parseMultipart > 64 parts rejected + curl CRLF header rejected (ARC_LIVE=0)
    let src_a = r#"
import { println } from "std/io"
import { parseMultipart, request, HttpClientRequest, FormPart } from "std/http"

function main(): void {
  let raw: u8[] = []
  for (let i = 0; i < 65; i = i + 1) {
    // "--b\r\nX:1\r\n\r\nx\r\n"
    raw.push(45); raw.push(45); raw.push(98); raw.push(13); raw.push(10)
    raw.push(88); raw.push(58); raw.push(49); raw.push(13); raw.push(10)
    raw.push(13); raw.push(10); raw.push(120); raw.push(13); raw.push(10)
  }
  raw.push(45); raw.push(45); raw.push(98); raw.push(45); raw.push(45); raw.push(13); raw.push(10)
  const [_mp, mperr] = parseMultipart("multipart/form-data; boundary=b", raw)
  println(`mp_too_many=${mperr != null}`)

  let hdrs: Map<string, string> = {}
  hdrs.set("X-Bad", "ok\r\nX-Injected: evil")
  const req: HttpClientRequest = {
    method: "GET",
    url: "https://example.com/",
    headers: hdrs,
    body: "",
    timeoutMs: 1000
  }
  const [_hr, hre] = request(req)
  println(`curl_crlf_rejected=${hre != null}`)
}
"#;
    let (stdout, stderr, ok) = run_with_arc_debug("http_limits_and_curl_crlf", src_a);
    assert!(ok, "failed:\nstdout={stdout}\nstderr={stderr}");
    assert!(stdout.contains("mp_too_many=true"), "stdout={stdout}");
    assert!(
        stdout.contains("curl_crlf_rejected=true"),
        "stdout={stdout}"
    );
    assert!(
        stderr.contains("ARC_LIVE=0"),
        "expected ARC_LIVE=0, got stderr:\n{stderr}"
    );

    // B) ServeOptions custom maxHeaderBytes (431) and maxBodyBytes (413)
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
    let port = listener.local_addr().unwrap().port();
    drop(listener);

    let src_b = format!(
        r#"
import {{ exit }} from "std/os"
import {{ serveWithOptions, text, ServeOptions, HttpRequest, HttpResponse }} from "std/http"

function main(): void {{
  const opts: ServeOptions = {{
    host: "127.0.0.1",
    port: {port},
    maxHeaderBytes: 64,
    maxBodyBytes: 4
  }}
  const [_ok, err] = serveWithOptions(opts, (req: HttpRequest): HttpResponse => {{
    return text(200, req.body)
  }})
  if (err != null) {{ exit(1) }}
}}
"#
    );
    let program = nami_parser::parse(&src_b).expect("parse");
    nami_types::check(&program).expect("typecheck");
    let c = emit_c(&program).expect("emit_c");
    let c_path = std::env::temp_dir().join(format!("nami_http_limits_{}.c", std::process::id()));
    let bin_path = std::env::temp_dir().join(format!("nami_http_limits_{}", std::process::id()));
    std::fs::write(&c_path, c).expect("write c");
    let cc = Command::new("cc")
        .args([
            "-std=c11",
            "-O2",
            "-DNAMI_ARC_DEBUG",
            c_path.to_str().unwrap(),
            "-o",
            bin_path.to_str().unwrap(),
        ])
        .output()
        .expect("cc");
    let _ = std::fs::remove_file(&c_path);
    assert!(
        cc.status.success(),
        "cc failed:\n{}",
        String::from_utf8_lossy(&cc.stderr)
    );

    let child = Command::new(&bin_path)
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn server");

    let addr = format!("127.0.0.1:{port}");
    let mut ready = false;
    for _ in 0..50 {
        if TcpStream::connect(&addr).is_ok() {
            ready = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(ready, "limits server did not start");

    let send_raw = |payload: &[u8]| -> String {
        let mut s = TcpStream::connect(&addr).expect("connect");
        s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        s.write_all(payload).unwrap();
        let mut buf = Vec::new();
        s.read_to_end(&mut buf).unwrap();
        String::from_utf8_lossy(&buf).into_owned()
    };

    let r431 = send_raw(
        b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Very-Long-Header: 0123456789012345678901234567890123456789\r\n\r\n",
    );
    assert!(
        r431.contains("431 Request Header Fields Too Large"),
        "r431={r431}"
    );

    let r413 =
        send_raw(b"POST / HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 10\r\n\r\n0123456789");
    assert!(r413.contains("413 Payload Too Large"), "r413={r413}");

    let _ = Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status();
    let output = child.wait_with_output().expect("wait server");
    let _ = std::fs::remove_file(&bin_path);
    assert!(output.status.success(), "clean SIGINT exit expected");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("ARC_LIVE=0"),
        "expected ARC_LIVE=0, stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn namespace_import_and_qualified_types_zero_leaks() {
    let src = r#"
import { println } from "std/io"
import * as http from "std/http"
import * as crypto from "std/crypto"

function makeResp(msg: string): http.Response {
  return http.text(200, msg)
}

function main(): void {
  const [tok, err] = crypto.randomHex(16)
  if (err != null) { println("err"); return }
  const r: http.Response = makeResp(tok)
  println(`ok=${crypto.timingSafeEqual(r.body, tok)}:${r.status}`)
}
"#;
    let (stdout, stderr, ok) = run_with_arc_debug("ns_import_qualified_types", src);
    assert!(ok, "failed:\nstdout={stdout}\nstderr={stderr}");
    assert!(stdout.contains("ok=true:200"), "stdout={stdout}");
    assert!(
        stderr.contains("ARC_LIVE=0"),
        "expected ARC_LIVE=0, stderr:\n{stderr}"
    );
}

#[test]
fn numeric_u32_u64_bitwise_and_ub_free_semantics() {
    let src = r#"
import * as io from "std/io"
import * as math from "std/math"

function main(): void {
  // 1. Nested generic with >> closing token
  let nested: Map<string, Map<string, int>> = {}
  io.println(`nested=${nested.length}`)

  // 2. u64 literals > INT64_MAX + unsigned format (no sign-extension)
  const maxU64: u64 = 0xffffffffffffffff
  const fnv: u64 = 14695981039346656037
  io.println(`u64_max=${maxU64}`)
  io.println(`fnv=${fnv}`)
  io.println(`u64_hex=${maxU64:x}`)

  // 3. u8 integer promotion safety
  const b: u8 = toU8(255) + toU8(1)
  io.println(`u8_wrap=${b}`)

  // 4. IEEE-754 >= 2^63 / >= 2^64 clamp boundaries & NaN -> 0
  const maxI64 = toInt(9223372036854775808.0)
  const clampedU64 = toU64(18446744073709551616.0)
  const nanToI = toInt(0.0 / 0.0)
  io.println(`clamp_i64=${maxI64}`)
  io.println(`clamp_u64=${clampedU64}`)
  io.println(`nan_i=${nanToI}`)

  // 5. Wrapping signed overflow & INT64_MIN / -1, % -1
  const wrapI = 9223372036854775807 + 1
  const divMin = (-9223372036854775807 - 1) / -1
  const modMin = (-9223372036854775807 - 1) % -1
  io.println(`wrap_i=${wrapI}`)
  io.println(`div_min=${divMin}`)
  io.println(`mod_min=${modMin}`)

  // 6. Bitwise & shifts (arithmetic signed >>, logical unsigned <<)
  const flags: u32 = toU32(0x0f)
  const masked: u32 = flags & toU32(0x0a)
  const xored: u32 = toU32(0x05) ^ toU32(0x03)
  const ored: u32 = toU32(0x01) | toU32(0x04)
  const notB: u8 = ~toU8(0)
  const arithShr = -1 >> 64
  const logShl = toU64(1) << 64
  io.println(`bit=${masked}|${xored}|${ored}|${notB}|${arithShr}|${logShl}|${(flags & toU32(0x10)) == toU32(0)}`)

  // 7. std/math exact-match overloads on u32/u64
  io.println(`m_u32=${math.min(toU32(9), toU32(4))}|${math.max(toU32(9), toU32(4))}`)
  io.println(`m_u64=${math.clamp(toU64(20), toU64(5), toU64(10))}`)

  // 8. Narrowing wrap for integers
  io.println(`narrow=${toU8(300)}|${toU8(-1)}|${toU32(-1)}`)
}
"#;
    let program = parse(src).expect("parse");
    check(&program).expect("typecheck");
    let c = emit_c(&program).expect("emit_c");
    let tmp = std::env::temp_dir();
    let stamp = std::process::id();
    let c_path = tmp.join(format!("nami_num_ub_{stamp}.c"));
    let bin_ext = if cfg!(windows) { ".exe" } else { "" };
    let bin_path = tmp.join(format!("nami_num_ub_{stamp}{bin_ext}"));
    std::fs::write(&c_path, &c).unwrap();
    let mut cmd = std::process::Command::new(test_cc());
    cmd.args(["-std=c11", "-O2", "-DNAMI_ARC_DEBUG"]);
    if !cfg!(windows) {
        cmd.arg("-fsanitize=address,undefined");
    }
    cmd.arg(c_path.to_str().unwrap())
        .arg("-o")
        .arg(bin_path.to_str().unwrap());
    let cc = cmd.output().expect("cc");
    let _ = std::fs::remove_file(&c_path);
    assert!(
        cc.status.success(),
        "cc failed:\n{}",
        String::from_utf8_lossy(&cc.stderr)
    );
    let out = std::process::Command::new(&bin_path).output().expect("run");
    let _ = std::fs::remove_file(&bin_path);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "runtime failed:\nstdout={stdout}\nstderr={stderr}"
    );
    assert!(stdout.contains("nested=0"), "stdout={stdout}");
    assert!(
        stdout.contains("u64_max=18446744073709551615"),
        "stdout={stdout}"
    );
    assert!(
        stdout.contains("fnv=14695981039346656037"),
        "stdout={stdout}"
    );
    assert!(
        stdout.contains("u64_hex=ffffffffffffffff"),
        "stdout={stdout}"
    );
    assert!(stdout.contains("u8_wrap=0"), "stdout={stdout}");
    assert!(
        stdout.contains("clamp_i64=9223372036854775807"),
        "stdout={stdout}"
    );
    assert!(
        stdout.contains("clamp_u64=18446744073709551615"),
        "stdout={stdout}"
    );
    assert!(stdout.contains("nan_i=0"), "stdout={stdout}");
    assert!(
        stdout.contains("wrap_i=-9223372036854775808"),
        "stdout={stdout}"
    );
    assert!(
        stdout.contains("div_min=-9223372036854775808"),
        "stdout={stdout}"
    );
    assert!(stdout.contains("mod_min=0"), "stdout={stdout}");
    assert!(
        stdout.contains("bit=10|6|5|255|-1|0|true"),
        "stdout={stdout}"
    );
    assert!(stdout.contains("m_u32=4|9"), "stdout={stdout}");
    assert!(stdout.contains("m_u64=10"), "stdout={stdout}");
    assert!(
        stdout.contains("narrow=44|255|4294967295"),
        "stdout={stdout}"
    );
    assert!(
        stderr.contains("ARC_LIVE=0"),
        "expected ARC_LIVE=0, stderr:\n{stderr}"
    );
}

#[test]
fn async_coroutine_state_machine_zero_leaks() {
    let src = r#"
import { println } from "std/io"
import { sleepAsync } from "std/time"

async function stepWork(x: int): Promise<int> {
  const tag = `item-${x}`
  await sleepAsync(0)
  const extra = tag.length
  await sleepAsync(0)
  return ((x * 3 + 1) % 97) + extra
}

async function main(): Promise<void> {
  let sum = 0
  for (let i = 0; i < 1000; i = i + 1) {
    sum = sum + await stepWork(i)
  }
  println(`coro_sum=${sum}`)
}
"#;
    let program = parse(src).expect("parse");
    check(&program).expect("typecheck");
    let c = emit_c(&program).expect("emit_c");
    assert!(
        c.contains("nami_coro_stepWork_poll") && c.contains("switch (_f->state)"),
        "expected stackless coroutine state machine in emitted C:\n{c}"
    );
    let (stdout, stderr, ok) = run_with_arc_debug("coro_sm_zero_leaks", src);
    assert!(ok, "failed:\nstdout={stdout}\nstderr={stderr}");
    assert!(stdout.contains("coro_sum="), "stdout={stdout}");
    assert!(
        stderr.contains("ARC_LIVE=0"),
        "expected ARC_LIVE=0, stderr:\n{stderr}"
    );
}
