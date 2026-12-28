use super::*;
use nami_parser::parse;

fn check_src(src: &str) -> Result<(), Vec<TypeError>> {
    let program = parse(src).expect("source should parse");
    check(&program)
}

#[test]
fn accepts_hello_nm() {
    let src = r#"
import { println } from "std/io"
function add(a: int, b: int): int {
  return a + b;
}

function main(): void {
  const sum = add(10, 32);
  println(sum);
}
"#;
    assert!(check_src(src).is_ok());
}

#[test]
fn rejects_implicit_int_float_coercion() {
    let src = r#"
function bad(): float {
  return 1 + 2.5;
}
"#;
    let errs = check_src(src).unwrap_err();
    assert!(errs[0].message.contains("implicit conversion"));
}

#[test]
fn enforces_const_vs_let() {
    let ok = r#"
import { println } from "std/io"
function main(): void {
  let count = 0;
  count = count + 1;
  println(count);
}
"#;
    assert!(check_src(ok).is_ok());

    let bad = r#"
function main(): void {
  const count = 0;
  count = 1;
}
"#;
    let errs = check_src(bad).unwrap_err();
    assert!(errs[0].message.contains("const"));
}

#[test]
fn enforces_go_style_error_narrowing() {
    let bad = r#"
import { println } from "std/io"
function parseAge(input: string): [int, Error?] {
  const n = toInt(input);
  if (n == null) {
    return [0, Error("angka tidak valid")];
  }
  return [n, null];
}

function main(): void {
  const [age, err] = parseAge("25");
  println(age);
}
"#;
    let errs = check_src(bad).unwrap_err();
    assert!(errs[0].message.contains("before checking error `err`"));

    let ok = r#"
import { println } from "std/io"
function parseAge(input: string): [int, Error?] {
  const n = toInt(input);
  if (n == null) {
    return [0, Error("angka tidak valid")];
  }
  return [n, null];
}

function main(): void {
  const [age, err] = parseAge("25");
  if (err != null) {
    println(err.message);
    return;
  }
  println(age);
}
"#;
    assert!(check_src(ok).is_ok());
}

#[test]
fn rejects_member_access_on_nullable_without_check() {
    let src = r#"
import { println } from "std/io"
function show(err: Error?): void {
  println(err.message);
}
"#;
    let errs = check_src(src).unwrap_err();
    assert!(errs[0].message.contains("nullable"));
}

#[test]
fn supports_null_coalesce_and_forward_calls() {
    let src = r#"
import { println } from "std/io"
function main(): void {
  const n = toInt("42") ?? 0;
  println(double(n));
}

function double(x: int): int {
  return x * 2;
}
"#;
    assert!(check_src(src).is_ok());
}

#[test]
fn checks_template_string_interpolation() {
    let ok = r#"
function greeting(name: string, age: int): string {
  return `Hello, ${name}! Age: ${age}, ok=${true}, pi=${3.14}`;
}
"#;
    assert!(check_src(ok).is_ok());

    let bad = r#"
function bad(n: int?): string {
  return `Value: ${n}`;
}
"#;
    let errs = check_src(bad).unwrap_err();
    assert!(errs[0].message.contains("cannot interpolate"));
}

#[test]
fn checks_type_conversion_builtins() {
    let ok = r#"
import { println } from "std/io"
function main(): void {
  const a = toInt("42") ?? 0
  const b = toInt(3.9)
  const c = toInt(true)
  const d = toFloat("3.14") ?? 0.0
  const e = toFloat(a)
  const f = toString(b)
  const g = toString(d)
  const h = toString(true)
  const i = toBool(0)
  const j = toBool(0.0)
  const k = toBool("")
  const l = toBool("nami")
  println(`${a} ${b} ${c} ${d} ${e} ${f} ${g} ${h} ${i} ${j} ${k} ${l}`)
}
"#;
    assert!(check_src(ok).is_ok());

    // Strict `!` rejects non-bool
    let bad_bang = r#"
import { println } from "std/io"
function main(): void {
  const x = !1
  println(x)
}
"#;
    assert!(check_src(bad_bang).is_err());

    // `toInt` rejects nullable without narrowing
    let bad_conv = r#"
function main(): void {
  const x = toInt(toInt("1"))
}
"#;
    assert!(check_src(bad_conv).is_err());
}

#[test]
fn checks_structs_optional_fields_and_deep_const() {
    let ok = r#"
import { println } from "std/io"
type User = {
  id: int
  name: string
  email?: string
}

function makeUser(): User {
  return { id: 1, name: "Nami" }
}

function main(): void {
  let u: User = makeUser()
  u.name = "Wave"
  println(`${u.id}: ${u.name}`)
}
"#;
    assert!(check_src(ok).is_ok());

    let bad_const = r#"
type User = {
  id: int
  name: string
}

function main(): void {
  const u: User = { id: 1, name: "Nami" }
  u.name = "Hack"
}
"#;
    let errs = check_src(bad_const).unwrap_err();
    assert!(errs[0].message.contains("deeply immutable"));
}

#[test]
fn checks_auto_inferred_methods_and_immutable_fields() {
    let ok = r#"
import { println } from "std/io"
type User = {
  id!: int
  name: string
  email?: string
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
  const alice: User = { id: 1, name: "Alice" }
  println(alice.greeting())

  let bob: User = { id: 2, name: "Bob" }
  bob.rename("Robert")
  println(bob.greeting())

  const n = 21
  println(n.double())
}
"#;
    assert!(check_src(ok).is_ok());

    // Calling mutating method on `const` must fail
    let bad_const_call = r#"
type User = {
  id!: int
  name: string
}

function User.rename(self, next: string): void {
  self.name = next
}

function main(): void {
  const alice: User = { id: 1, name: "Alice" }
  alice.rename("Eve")
}
"#;
    let errs = check_src(bad_const_call).unwrap_err();
    assert!(errs[0].message.contains("mutating method"));

    // Mutating `!` field inside method must fail
    let bad_imm_field = r#"
type User = {
  id!: int
  name: string
}

function User.resetId(self): void {
  self.id = 0
}
"#;
    let errs = check_src(bad_imm_field).unwrap_err();
    assert!(errs[0].message.contains("immutable field"));
}

#[test]
fn checks_discriminated_union_and_exhaustive_switch() {
    let ok = r#"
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
    assert!(check_src(ok).is_ok());

    // Missing `ok: false` arm must fail exhaustiveness check
    let non_exhaustive = r#"
type ApiResult =
  | { ok: true, value: string }
  | { ok: false, error: string }

function handle(res: ApiResult): string {
  return switch (res) {
    case { ok: true, value } => `OK: ${value}`,
  }
}
"#;
    let errs = check_src(non_exhaustive).unwrap_err();
    assert!(errs[0].message.contains("non-exhaustive"));
}

#[test]
fn checks_arrays_indexing_and_for_loops() {
    let ok = r#"
import { println } from "std/io"
function main(): void {
  let nums: int[] = [10, 20, 30]
  nums[0] = 99
  let sum = 0
  for (const n of nums) {
    sum = sum + n
  }
  for (let i = 0; i < nums.length; i = i + 1) {
    println(nums[i])
  }
  println(sum)
}
"#;
    assert!(check_src(ok).is_ok());

    let bad_const_idx = r#"
function main(): void {
  const nums: int[] = [1, 2, 3]
  nums[0] = 9
}
"#;
    let errs = check_src(bad_const_idx).unwrap_err();
    assert!(errs[0].message.contains("deeply immutable"));
}

#[test]
fn checks_dynamic_arrays_and_break_continue() {
    let ok = r#"
import { println } from "std/io"
function main(): void {
  let nums: int[] = [1, 2]
  nums.push(3)
  const last = nums.pop() ?? 0
  for (let i = 0; i < 10; i = i + 1) {
    if (i == 2) {
      continue
    }
    if (i == 5) {
      break
    }
    println(i)
  }
  println(last)
}
"#;
    assert!(check_src(ok).is_ok());

    let bad_push = r#"
function main(): void {
  const nums: int[] = [1, 2]
  nums.push(3)
}
"#;
    let errs = check_src(bad_push).unwrap_err();
    assert!(errs[0].message.contains("mutating method"));

    let bad_break = "function main(): void { break }";
    let errs = check_src(bad_break).unwrap_err();
    assert!(errs[0].message.contains("inside a loop"));
}

#[test]
fn checks_extended_array_methods() {
    let ok = r#"
import { println } from "std/io"
function main(): void {
  let nums: int[] = [1, 2, 3]
  const empty = nums.isEmpty()
  const f = nums.first() ?? 0
  const l = nums.last() ?? 0
  const has2 = nums.contains(2)
  const idx = nums.indexOf(3) ?? -1
  nums.unshift(0)
  const s = nums.shift() ?? -1
  nums.reverse()
  nums.clear()
  const tags: string[] = ["a", "b", "c"]
  const joined = tags.join(", ")
  println(`${empty} ${f} ${l} ${has2} ${idx} ${s} ${joined}`)
}
"#;
    assert!(check_src(ok).is_ok());

    // `clear` on `const` must fail
    let bad_clear = r#"
function main(): void {
  const nums: int[] = [1, 2]
  nums.clear()
}
"#;
    let errs = check_src(bad_clear).unwrap_err();
    assert!(errs[0].message.contains("mutating method"));
}

#[test]
fn checks_error_propagation_and_optional_chaining() {
    let ok = r#"
import { println } from "std/io"
type User = {
  id!: int
  name: string
  email?: string
}

function parseAge(raw: string): [int, Error?] {
  const n = toInt(raw)
  if (n == null) {
    return [0, Error("invalid")]
  }
  return [n, null]
}

function doubleAge(raw: string): [int, Error?] {
  const age = parseAge(raw)?
  return [age * 2, null]
}

function parsePlusOne(raw: string): int? {
  const n = toInt(raw)?
  return n + 1
}

function getEmail(user: User?): string {
  return user?.email ?? "none"
}

function getName(user: User?): string {
  return user?.name ?? "guest"
}

function main(): void {
  const [d, err] = doubleAge("21")
  if (err != null) {
    println(err.message)
    return
  }
  println(d)
  println(parsePlusOne("41") ?? 0)
  const u: User? = null
  println(getEmail(u))
  println(getName(u))
}
"#;
    assert!(check_src(ok).is_ok());

    // `?` in a `void` function must fail
    let bad_try = r#"
import { println } from "std/io"
function main(): void {
  const n = toInt("1")?
  println(n)
}
"#;
    assert!(check_src(bad_try).is_err());

    // `?.` on non-nullable struct must fail
    let bad_opt = r#"
type User = { name: string }
function get(u: User): string {
  return u?.name ?? "x"
}
"#;
    assert!(check_src(bad_opt).is_err());
}

#[test]
fn checks_structural_interfaces() {
    let ok = r#"
import { println } from "std/io"
interface Named {
  name: string
  greet(self): string
}

type User = {
  id!: int
  name: string
}

function User.greet(self): string {
  return `Hi, ${self.name}`
}

function show(x: Named): void {
  println(`${x.name}: ${x.greet()}`)
}

function main(): void {
  const alice: User = { id: 1, name: "Alice" }
  show(alice)
}
"#;
    assert!(check_src(ok).is_ok());

    let missing_method = r#"
import { println } from "std/io"
interface Named {
  name: string
  greet(self): string
}

type Bot = {
  name: string
}

function show(x: Named): void {
  println(x.name)
}

function main(): void {
  const b: Bot = { name: "R2" }
  show(b)
}
"#;
    let errs = check_src(missing_method).unwrap_err();
    assert!(errs[0].message.contains("missing method `greet`"));
}

#[test]
fn checks_higher_order_array_methods_with_arrow_functions() {
    let ok = r#"
import { println } from "std/io"
function main(): void {
  const nums: int[] = [1, 2, 3, 4]
  const factor = 10
  const scaled = nums.map(x => x * factor)
  const big = scaled.filter(n => n > 20)
  const first = big.find(n => n == 30) ?? -1
  const labels = big.map(n => `#${n}`)
  labels.forEach(s => println(s))
  println(first)
}
"#;
    assert!(check_src(ok).is_ok());

    let bad_filter = r#"
import { println } from "std/io"
function main(): void {
  const nums: int[] = [1, 2, 3]
  const bad = nums.filter(x => x + 1)
  println(bad.length)
}
"#;
    let errs = check_src(bad_filter).unwrap_err();
    assert!(errs[0].message.contains("must return `bool`"));
}

#[test]
fn checks_string_methods() {
    let ok = r#"
import { println } from "std/io"
function main(): void {
  const s = "  Hello, Nami!  "
  const t = s.trim()
  const u = t.toUpper()
  const l = t.toLower()
  const has = t.includes("Nami")
  const sw = t.startsWith("Hello")
  const ew = t.endsWith("!")
  const rep = t.replace("Nami", "World")
  const parts = t.split(", ")
  println(`${u} ${l} ${has} ${sw} ${ew} ${rep} ${parts.length}`)
}
"#;
    assert!(check_src(ok).is_ok());

    let bad = r#"
import { println } from "std/io"
function main(): void {
  const s = "hi"
  const b = s.includes(123)
  println(b)
}
"#;
    assert!(check_src(bad).is_err());
}

#[test]
fn checks_maps_and_nested_maps() {
    let ok = r#"
import { println } from "std/io"
function main(): void {
  let scores: Map<string, int> = {}
  scores.set("alice", 95)
  scores.set("bob", 88)
  const a = scores.get("alice") ?? 0
  const hasBob = scores.has("bob")
  const ks = scores.keys()
  const vs = scores.values()
  println(`${a} ${hasBob} ${ks.length} ${vs.length} ${scores.length}`)
  scores.delete("bob")
  scores.clear()

  let byId: Map<int, string> = {}
  byId.set(1, "one")

  let flags: Map<bool, string> = {}
  flags.set(true, "yes")

  let nested: Map<string, Map<string, int>> = {}
  let inner: Map<string, int> = {}
  inner.set("x", 42)
  nested.set("grp", inner)
}
"#;
    assert!(check_src(ok).is_ok());

    let bad_const = r#"
function main(): void {
  const m: Map<string, int> = {}
  m.set("a", 1)
}
"#;
    assert!(check_src(bad_const).is_err());

    let bad_key = r#"
function main(): void {
  let m: Map<float, int> = {}
  m.set(1.5, 1)
}
"#;
    assert!(check_src(bad_key).is_err());
}

#[test]
fn monomorphizes_generics_and_checks_bounds() {
    let ok = r#"
import { println } from "std/io"
interface Named {
  name: string
}

type User = {
  name: string
  age: int
}

type Box<T> = {
  value: T
}

function identity<T>(x: T): T {
  return x
}

function greet<T: Named>(item: T): string {
  return `Hi, ${item.name}!`
}

function main(): void {
  const n = identity(42)
  const s = identity("nami")
  const b: Box<int> = { value: n }
  const u: User = { name: "Nami", age: 1 }
  println(`${s} ${b.value} ${greet(u)}`)
}
"#;
    let parsed = nami_parser::parse(ok).expect("parse ok");
    let mono = monomorphize(&parsed).expect("monomorphize ok");
    assert!(check(&mono).is_ok());

    let bad_bound = r#"
import { println } from "std/io"
interface Named {
  name: string
}

type Point = {
  x: int
  y: int
}

function greet<T: Named>(item: T): string {
  return item.name
}

function main(): void {
  const p: Point = { x: 1, y: 2 }
  println(greet(p))
}
"#;
    let parsed_bad = nami_parser::parse(bad_bound).expect("parse bad");
    let err = monomorphize(&parsed_bad).expect_err("should fail bound check");
    assert!(err[0].message.contains("does not satisfy bound `Named`"));
}

#[test]
fn checks_ref_type_and_weak_references() {
    let ok_src = r#"
import { println } from "std/io"
ref type Node = {
  name: string,
  child?: Node,
  parent?: weak Node
}

function main(): void {
  let parent: Node = { name: "root" }
  let child: Node = { name: "leaf", parent: parent }
  parent.child = child
  const pName = child.parent?.name ?? "gone"
  println(pName)
  const up: Node? = child.parent
  if (up != null) {
    println(up.name)
  }
}
"#;
    let program = parse(ok_src).unwrap();
    assert!(check(&program).is_ok(), "{:?}", check(&program));

    let bad_val_weak = r#"
type Point = { x: int, y: int }
function main(): void {
  const p: weak Point? = null
}
"#;
    let program = parse(bad_val_weak).unwrap();
    let errs = check(&program).unwrap_err();
    assert!(
        errs.iter().any(|e| e
            .message
            .contains("`weak` references are only supported for `ref type`")),
        "unexpected errors: {errs:?}"
    );

    let bad_prim_weak = r#"
function main(): void {
  const w: weak int? = null
}
"#;
    let program = parse(bad_prim_weak).unwrap();
    let errs = check(&program).unwrap_err();
    assert!(
        errs.iter().any(|e| e
            .message
            .contains("`weak` references are only supported for `ref type`")),
        "unexpected errors: {errs:?}"
    );
}

#[test]
fn checks_json_builtins() {
    let src = r#"
import { println } from "std/io"
import { exit } from "std/os"
import { parse, stringify } from "std/json"
function main(): void {
  const [doc, err] = parse("{\"name\":\"Nami\",\"ok\":true,\"scores\":[1,2,3]}")
  if (err != null) {
    println(err.message)
    exit(1)
  }
  const name = doc.get("name")
  if (name != null) {
    println(name.asString() ?? "unknown")
  }
  const scores = doc.get("scores")
  if (scores != null) {
    println(scores.length)
    const first = scores.at(0)
    if (first != null) {
      println(first.asInt() ?? -1)
    }
  }
  println(stringify(doc))
}
"#;
    let program = parse(src).unwrap();
    assert!(check(&program).is_ok(), "{:?}", check(&program));
}

#[test]
fn validates_template_format_specifiers() {
    let ok = r#"
import { println } from "std/io"
function main(): void {
  const pi: float = 3.14159
  const f: f32 = 1.5
  const n: int = 7
  const i: i32 = 42
  const b: u8 = 255
  println(`${pi:.2f} ${pi:8.2f} ${pi:08.2f} ${f:.0f}`)
  println(`${n:d} ${n:04d} ${n:4d} ${n:x} ${n:X} ${n:08x} ${n:b} ${n:08b} ${n:o}`)
  println(`${i:04x} ${b:08b}`)
}
"#;
    let program = parse(ok).unwrap();
    assert!(check(&program).is_ok(), "{:?}", check(&program));

    for bad_spec in [
        ".f", "0d", "00d", "-4d", "+d", "999f", "65d", ".2z", "foo", " 04d", "04d ",
    ] {
        assert!(
            parse_format_spec(bad_spec).is_err(),
            "expected spec `{bad_spec}` to fail"
        );
    }

    // Type mismatches
    let bad_float_on_int = "function f(n: int): string { return `${n:.2f}` }";
    assert!(check(&parse(bad_float_on_int).unwrap()).is_err());

    let bad_int_on_float = "function f(x: float): string { return `${x:x}` }";
    assert!(check(&parse(bad_int_on_float).unwrap()).is_err());

    let bad_on_string = "function f(s: string): string { return `${s:04d}` }";
    assert!(check(&parse(bad_on_string).unwrap()).is_err());
}

#[test]
fn validates_primitive_and_default_switch_rules() {
    // Valid int switch with default
    let ok_int = r#"
function f(x: int): string {
  return switch (x) {
    case 1 => "one"
    case -1 => "neg"
    default => "other"
  }
}
"#;
    assert!(check(&parse(ok_int).unwrap()).is_ok());

    // Default-only switch is allowed
    let ok_default_only = r#"
function f(x: int): int {
  return switch (x) {
    default => 42
  }
}
"#;
    assert!(check(&parse(ok_default_only).unwrap()).is_ok());

    // Missing default on int / string fails
    assert!(
        check(&parse("function f(x: int): int { return switch (x) { case 1 => 1 } }").unwrap())
            .is_err()
    );
    assert!(
        check(
            &parse("function f(s: string): int { return switch (s) { case \"a\" => 1 } }").unwrap()
        )
        .is_err()
    );

    // Bool switch rules
    let ok_bool =
        "function f(b: bool): int { return switch (b) { case true => 1; case false => 0 } }";
    assert!(check(&parse(ok_bool).unwrap()).is_ok());
    let ok_bool_def =
        "function f(b: bool): int { return switch (b) { case true => 1; default => 0 } }";
    assert!(check(&parse(ok_bool_def).unwrap()).is_ok());
    let bad_bool_missing = "function f(b: bool): int { return switch (b) { case true => 1 } }";
    assert!(check(&parse(bad_bool_missing).unwrap()).is_err());
    let bad_bool_unreachable = "function f(b: bool): int { return switch (b) { case true => 1; case false => 0; default => 2 } }";
    assert!(check(&parse(bad_bool_unreachable).unwrap()).is_err());

    // Union switch with unreachable default fails
    let bad_union_unreachable = r#"
type Res =
  | { ok: true, value: int }
  | { ok: false, error: string }
function f(r: Res): int {
  return switch (r) {
    case { ok: true, value } => value
    case { ok: false, error } => 0
    default => -1
  }
}
"#;
    assert!(check(&parse(bad_union_unreachable).unwrap()).is_err());

    // Union switch with subset + default passes
    let ok_union_def = r#"
type Res =
  | { ok: true, value: int }
  | { ok: false, error: string }
function f(r: Res): int {
  return switch (r) {
    case { ok: true, value } => value
    default => 0
  }
}
"#;
    assert!(check(&parse(ok_union_def).unwrap()).is_ok());

    // Duplicate after -0 normalization fails
    let bad_dup_zero =
        "function f(x: int): int { return switch (x) { case 0 => 0; case -0 => 1; default => 2 } }";
    assert!(check(&parse(bad_dup_zero).unwrap()).is_err());

    // u8 range checks
    let bad_u8_neg = "function f(x: u8): int { return switch (x) { case -1 => 0; default => 1 } }";
    assert!(check(&parse(bad_u8_neg).unwrap()).is_err());
    let bad_u8_high =
        "function f(x: u8): int { return switch (x) { case 256 => 0; default => 1 } }";
    assert!(check(&parse(bad_u8_high).unwrap()).is_err());
}

#[test]
fn validates_extern_c_signatures_and_ptr_narrowing() {
    let ok = r#"
import { println } from "std/io"
extern "C" {
  header: "math.h"
  link: "m"
  function sqrt(x: float): float
  function make_box(v: int): ptr?
  function read_box(p: ptr): int
  function greet_c(who: string): string
  function maybe_msg(flag: int): string?
}

function main(): void {
  const r = sqrt(16.0)
  println(r)
  const p = make_box(42)
  if (p != null) {
    println(read_box(p))
  }
  println(greet_c("Nami"))
  const m = maybe_msg(0)
  if (m != null) {
    println(m)
  }
}
"#;
    let program = parse(ok).unwrap();
    assert!(check(&program).is_ok(), "{:?}", check(&program));

    // Passing `ptr?` to `ptr` without null check fails
    let bad_ptr_uncheck = r#"
import { println } from "std/io"
extern "C" {
  function make_box(v: int): ptr?
  function read_box(p: ptr): int
}
function main(): void {
  const p = make_box(1)
  println(read_box(p))
}
"#;
    assert!(check(&parse(bad_ptr_uncheck).unwrap()).is_err());

    // Unsupported param type (`int[]`, `string?`) fails
    assert!(check(&parse("extern \"C\" function f(a: int[]): void").unwrap()).is_err());
    assert!(check(&parse("extern \"C\" function f(s: string?): void").unwrap()).is_err());

    // Duplicate extern function fails
    let dup = r#"
extern "C" function foo(): void
extern "C" function foo(): void
"#;
    assert!(check(&parse(dup).unwrap()).is_err());

    // Arithmetic on `ptr` fails
    let ptr_arith = r#"
extern "C" function make_box(v: int): ptr
function main(): void {
  const p = make_box(1)
  const q = p + 1
}
"#;
    assert!(check(&parse(ptr_arith).unwrap()).is_err());
}

#[test]
fn validates_async_await_and_promise_types() {
    let ok = r#"
import { println } from "std/io"
import { readAsync } from "std/fs"
import { sleepAsync } from "std/time"
async function fetchNum(): Promise<int> {
  return 42
}

async function main(): Promise<void> {
  const n = await fetchNum()
  println(n)
  await sleepAsync(1)
  const [data, err] = await readAsync("README.md")
  if (err != null) {
    println(err.message)
    return
  }
  println(data)
}
"#;
    let program = parse(ok).unwrap();
    assert!(check(&program).is_ok(), "{:?}", check(&program));

    // `await` outside async function fails
    let bad_sync = r#"
async function fetchNum(): Promise<int> { return 1 }
function main(): void {
  const x = await fetchNum()
}
"#;
    assert!(check(&parse(bad_sync).unwrap()).is_err());

    // `await` on non-Promise fails
    let bad_operand = "async function main(): Promise<void> { const x = await 42 }";
    assert!(check(&parse(bad_operand).unwrap()).is_err());

    // Passing Promise<int> where int expected fails
    let bad_unawaited = r#"
import { println } from "std/io"
async function fetchNum(): Promise<int> { return 1 }
function takeInt(n: int): void { println(n) }
async function main(): Promise<void> {
  takeInt(fetchNum())
}
"#;
    assert!(check(&parse(bad_unawaited).unwrap()).is_err());

    // async function without Promise<T> return annotation fails
    let bad_ret = "async function f(): int { return 1 }";
    assert!(check(&parse(bad_ret).unwrap()).is_err());
}

#[test]
fn rejects_unimported_println_with_std_io_hint() {
    let errs = check_src(r#"function main(): void { println("hi") }"#).unwrap_err();
    let msg = &errs[0].message;
    assert!(msg.contains("println"), "got: {msg}");
    assert!(msg.contains("std/io"), "expected std/io hint, got: {msg}");
}

#[test]
fn allows_duplicate_identical_std_imports_across_merged_items() {
    let src = r#"
import { println } from "std/io"
import { println } from "std/io"
function main(): void { println("ok") }
"#;
    assert!(check_src(src).is_ok(), "{:?}", check_src(src));
}

#[test]
fn allows_user_functions_named_join_clamp_abs_without_std_import() {
    let src = r#"
function join(a: string, b: string): string { return a + ":" + b }
function clamp(x: int): int { return x }
function abs(x: int): int { return x }
function main(): void {
  const s = join("a", "b")
  const n = clamp(abs(5))
}
"#;
    assert!(check_src(src).is_ok(), "{:?}", check_src(src));
}

#[test]
fn allows_imported_std_os_and_std_json_symbols() {
    let src = r#"
import { args, exit } from "std/os"
import { parse, stringify, JsonValue } from "std/json"
import { println } from "std/io"
function main(): void {
  const argv = args()
  const [doc, err] = parse("{}")
  if (err != null) { exit(1) }
  println(stringify(doc))
}
"#;
    assert!(check_src(src).is_ok(), "{:?}", check_src(src));
}

#[test]
fn rejects_unknown_symbol_from_std_module() {
    let errs =
        check_src("import { nonexistent } from \"std/os\"\nfunction main(): void {}").unwrap_err();
    let msg = &errs[0].message;
    assert!(
        msg.contains("std/os") && msg.contains("nonexistent"),
        "got: {msg}"
    );
}

#[test]
fn checks_arena_contextual_and_view_non_escaping() {
    // Contextual `arena` block + variable named `arena` remain valid.
    let ok = r#"
function startsWithHello(s: view string): bool {
  return s.startsWith("hello")
}
function compute(): int {
  arena {
    let arena = 42
    if (startsWithHello("hello world")) {
      return arena
    }
    return 0
  }
}
function main(): void {
  const _ = compute()
}
"#;
    assert!(check_src(ok).is_ok(), "{:?}", check_src(ok));

    // Returning a non-escaping `view` parameter must fail.
    let bad_escape = r#"
function leak(s: view string): string {
  return s
}
"#;
    let errs = check_src(bad_escape).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("non-escaping `view` parameter")),
        "unexpected errors: {errs:?}"
    );

    // `view` on unsupported types (`int`) must fail.
    let bad_type = r#"
function bad(x: view int): int {
  return x
}
"#;
    let errs = check_src(bad_type).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("only supported for `string` and `u8[]`")),
        "unexpected errors: {errs:?}"
    );
}
