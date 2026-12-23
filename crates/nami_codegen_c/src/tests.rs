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
    assert!(c.contains("((int64_t)(3.9))"));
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
        .arg("-lm")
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
import { parseJSON, toJSON } from "std/json"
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
import { println } from "std/io"
import { writeFile, fileExists, removeFile } from "std/fs"
import { env, cwd, exit } from "std/os"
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
import { println } from "std/io"
import { exit } from "std/os"
import { parseJSON, toJSON } from "std/json"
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
import { println } from "std/io"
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
import { println } from "std/io"
import { removeFile } from "std/fs"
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
import { httpGet, httpPost } from "std/http"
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
    let c_path = format!("/tmp/nami_b1_fmt_{pid}.c");
    let bin_path = format!("/tmp/nami_b1_fmt_{pid}");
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
    assert!(status.success(), "cc failed for format specs:\n{c}");
    let out = std::process::Command::new(&bin_path).output().unwrap();
    let _ = std::fs::remove_file(&c_path);
    let _ = std::fs::remove_file(&bin_path);

    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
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
    let c_path = format!("/tmp/nami_b1_sw_{pid}.c");
    let bin_path = format!("/tmp/nami_b1_sw_{pid}");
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
    assert!(status.success(), "cc failed for switch:\n{c}");
    let out = std::process::Command::new(&bin_path).output().unwrap();
    let _ = std::fs::remove_file(&c_path);
    let _ = std::fs::remove_file(&bin_path);

    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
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
    let c_path = format!("/tmp/nami_ext_math_{pid}.c");
    let bin_path = format!("/tmp/nami_ext_math_{pid}");
    std::fs::write(&c_path, &c).unwrap();
    let status = std::process::Command::new("cc")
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
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(stdout, "4.00 5.00\n");
    assert!(stderr.contains("ARC_LIVE=0"), "leak detected: {stderr}");
}

#[test]
fn extern_c_string_and_ptr_bridge_has_zero_leaks() {
    let pid = std::process::id();
    let helper_h = format!("/tmp/nami_ext_helper_{pid}.h");
    let helper_c = format!("/tmp/nami_ext_helper_{pid}.c");
    let main_c = format!("/tmp/nami_ext_bridge_{pid}.c");
    let bin_path = format!("/tmp/nami_ext_bridge_{pid}");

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

    let status = std::process::Command::new("cc")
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
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(stdout, "Nami\nm0=null\nm1=hello\nbox=42\n");
    assert!(stderr.contains("ARC_LIVE=0"), "leak detected: {stderr}");
}

#[test]
fn async_await_concurrent_worker_pool_has_zero_leaks() {
    let pid = std::process::id();
    let f1 = format!("/tmp/nami_async_f1_{pid}.txt");
    let f2 = format!("/tmp/nami_async_f2_{pid}.txt");
    std::fs::write(&f1, "hello-1").unwrap();
    std::fs::write(&f2, "hello-2").unwrap();

    let src = format!(
        r#"
import {{ println }} from "std/io"
import {{ readFileAsync }} from "std/fs"
import {{ sleepAsync }} from "std/time"
async function addAsync(a: int, b: int): Promise<int> {{
  return a + b
}}

async function main(): Promise<void> {{
  const sum = await addAsync(20, 22)
  println(sum)
  const s = sleepAsync(5)
  const p1 = readFileAsync("{f1}")
  const p2 = readFileAsync("{f2}")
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

    let c_path = format!("/tmp/nami_async_test_{pid}.c");
    let bin_path = format!("/tmp/nami_async_test_{pid}");
    std::fs::write(&c_path, &c).unwrap();
    let status = std::process::Command::new("cc")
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
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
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
    let c_path = format!("/tmp/nami_move_elide_{pid}.c");
    let bin_path = format!("/tmp/nami_move_elide_{pid}");
    std::fs::write(&c_path, &c).unwrap();
    let status = std::process::Command::new("cc")
        .args([
            "-O2",
            "-std=c11",
            "-DNAMI_ARC_DEBUG",
            "-fsanitize=address,undefined",
            &c_path,
            "-o",
            &bin_path,
        ])
        .status()
        .unwrap();
    assert!(status.success(), "cc failed for move elision:\n{c}");
    let out = std::process::Command::new(&bin_path).output().unwrap();
    let _ = std::fs::remove_file(&c_path);
    let _ = std::fs::remove_file(&bin_path);

    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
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

    let status = Command::new("cc")
        .args(["-O2", "-std=c11", "-DNAMI_ARC_DEBUG", "-o"])
        .arg(&bin_path)
        .arg(&c_path)
        .arg("-lm")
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
        String::from_utf8_lossy(&output.stdout).to_string(),
        String::from_utf8_lossy(&output.stderr).to_string(),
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
    let base = format!("/tmp/nami_fs_test_{}", std::process::id());
    let src = format!(
        r#"
import {{ println }} from "std/io"
import {{ mkdir, writeFile, appendFile, readFile, readDir, rename, isDir, isFile, removeFile }} from "std/fs"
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
  const [w1, werr1] = writeFile(f1, "hello")
  const [a1, aerr1] = appendFile(f1, " world")
  println(isFile(f1))
  const [content, rerr] = readFile(f1)
  if (rerr == null) {{ println(content) }}
  const [entries, derr2] = readDir(dir)
  if (derr2 == null) {{
    println(entries.length)
    println(entries[0])
  }}
  const f2 = join(dir, "b.txt")
  const [rn, rnerr] = rename(f1, f2)
  if (rnerr == null) {{ println(rn) }}
  println(isFile(f2))
  const [rm, rmerr] = removeFile(f2)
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
        stdout,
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
import { abs, absInt, floor, ceil, round, sqrt, pow, min, max, minInt, maxInt, clamp, sin, cos, pi, e } from "std/math"
function main(): void {
  println(abs(-3.5))
  println(absInt(-7))
  println(absInt(-9223372036854775807 - 1))
  println(floor(2.9))
  println(ceil(2.1))
  println(round(2.5))
  println(sqrt(9.0))
  println(pow(2.0, 10.0))
  println(min(3.0, 1.5))
  println(max(3.0, 1.5))
  println(minInt(3, -1))
  println(maxInt(3, -1))
  println(clamp(5.0, 10.0, 2.0))
  println(sin(0.0))
  println(cos(0.0))
  println(pi() > 3.14 && pi() < 3.15)
  println(e() > 2.71 && e() < 2.72)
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
    let status = std::process::Command::new("cc")
        .args([
            "-O1",
            "-g",
            "-std=c11",
            "-DNAMI_ARC_DEBUG",
            "-fsanitize=undefined",
            "-o",
        ])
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
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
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
import { nowMs, nowSec, monotonicMs, sleepMs, formatISO, formatTime } from "std/time"
function main(): void {
  println(formatISO(0))
  println(formatISO(1700000000123))
  println(formatISO(-1))
  println(formatTime(0, "%Y/%m/%d"))
  println(`empty=[${formatTime(0, "")}]`)
  println(nowMs() > 0)
  println(nowSec() > 0)
  const t0 = monotonicMs()
  sleepMs(20)
  const t1 = monotonicMs()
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
import {{ serveOn, textResponse, jsonResponse, statusResponse, HttpRequest, HttpResponse }} from "std/http"
import {{ exit }} from "std/os"
function main(): void {{
  const [ok, err] = serveOn("localhost", {port}, (req: HttpRequest) => {{
    if (req.path == "/hello") {{
      const resp = textResponse(200, `hi:${{req.query}}`)
      return resp
    }}
    if (req.path == "/echo") {{
      return jsonResponse(200, req.body)
    }}
    if (req.path == "/crlf") {{
      let hdrs: Map<string, string> = {{}}
      hdrs.set("X-Bad", "ok\r\nX-Injected: evil")
      hdrs.set("X-Good", "safe")
      const r: HttpResponse = {{ status: 200, headers: hdrs, body: "clean" }}
      return r
    }}
    return statusResponse(404)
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
    let status = Command::new("cc")
        .args(["-O2", "-std=c11", "-o"])
        .arg(&bin_path)
        .arg(&c_path)
        .arg("-lm")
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
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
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
import { sha256, hmacSha256, hexEncode, hexDecode, base64Encode, base64Decode } from "std/crypto"

function main(): void {
  println(sha256("hello"))
  println(hmacSha256("key", "The quick brown fox jumps over the lazy dog"))
  const h = hexEncode("nami")
  println(h)
  const [hd, herr] = hexDecode(h)
  if (herr == null) {
    println(hd)
  }
  const [badH, badHErr] = hexDecode("abc")
  println(badHErr != null)
  const b = base64Encode("nami-lang")
  println(b)
  const [bd, berr] = base64Decode(b)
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
import { regexMatch, regexFind, regexFindAll, regexReplace, regexReplaceAll, regexSplit } from "std/regex"

function main(): void {
  const [m, merr] = regexMatch("^[a-z]+-[0-9]+$", "nami-42")
  if (merr == null) {
    println(m)
  }
  const [f, ferr] = regexFind("[0-9]+", "abc 123 def 456")
  if (ferr != null) {
    println("ERR")
  } else {
    if (f != null) {
      println(f)
    }
  }
  const [all, aerr] = regexFindAll("[0-9]+", "a1 b22 c333")
  if (aerr == null) {
    println(all.length)
    println(all[1])
  }
  const [r1, r1err] = regexReplace("[0-9]+", "id=10 next=20", "#")
  if (r1err == null) {
    println(r1)
  }
  const [r2, r2err] = regexReplaceAll("[0-9]+", "id=10 next=20", "#")
  if (r2err == null) {
    println(r2)
  }
  const [parts, serr] = regexSplit(",[ ]*", "a, b,c,  d")
  if (serr == null) {
    println(parts.length)
    println(parts[3])
  }
  const [bad, badErr] = regexMatch("[unclosed", "abc")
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
import { parseFlags, getFlag, hasFlag, positionalArgs } from "std/cli"

function main(): void {
  const flags = parseFlags()
  println(flags.length)
  println(hasFlag("missing"))
  const v = getFlag("missing")
  println(v == null)
  const pos = positionalArgs()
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
import { httpRequest, HttpClientRequest } from "std/http"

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
  const [resp, err] = httpRequest(req)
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
import { decodeJSON, encodeJSON } from "std/json"

type User = {
  id: int
  name: string
  active: bool
  note?: string
}

function main(): void {
  const raw = "{\"id\":7,\"name\":\"Nami\",\"active\":true,\"extra\":99}"
  const [u, err] = decodeJSON<User>(raw)
  if (err != null) {
    println("ERR")
    return
  }
  println(u.id)
  println(u.name)
  println(u.active)
  println(u.note == null)
  const enc = encodeJSON(u)
  println(enc)
  const [bad, badErr] = decodeJSON<User>("{\"id\":7}")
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
