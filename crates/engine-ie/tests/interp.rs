//! Programs without host calls run to the value JavaScript gives them: insertion-ordered maps, closures, classes,
//! exceptions and the 32-bit integer operators.

mod common;

use common::compile_mod;
use engine_ie::interp::{Host, Result, Runtime, error};
use engine_ie::value::Value;

struct NoHost;

impl Host for NoHost {
    fn call(&mut self, function: usize, _: Vec<Value>, _: &Runtime<'_>) -> Result<Value> {
        Err(error(format!("host call {function} in a program that has none")))
    }
}

fn run(name: &str, source: &str) -> std::result::Result<String, String> {
    let program = compile_mod(name, source).map_err(|ds| format!("{ds:?}"))?;
    let rt = Runtime::new(&program, &mut NoHost).map_err(|e| e.to_string())?;
    rt.run(Vec::new(), &mut NoHost)
        .map(|v| v.to_string())
        .map_err(|e| e.to_string())
}

#[test]
fn maps_iterate_in_insertion_order() {
    let source = r#"export default function main(): string {
    const m = new Map<string, number>();
    for (const k of ["b", "a", "c", "a"]) m.set(k, (m.get(k) ?? 0) + 1);
    const out: string[] = [];
    for (const [k, v] of m) out.push(`${k}${v}`);
    return out.join(" ");
}
"#;
    assert_eq!(run("map-order", source), Ok("b1 a2 c1".to_owned()));
}

#[test]
fn closures_and_class_fields_keep_their_state() {
    let source = r#"class Counter {
    private n = 0;
    next(): number {
        this.n++;
        return this.n;
    }
}
export default function main(): string {
    const c = new Counter();
    const add = (k: number) => (x: number) => x + k;
    return [c.next(), c.next(), add(10)(5)].join(",");
}
"#;
    assert_eq!(run("closures", source), Ok("1,2,15".to_owned()));
}

#[test]
fn a_caught_error_carries_its_message_and_an_uncaught_one_ends_the_run() {
    let caught = r#"function fail(x: string): number {
    throw new Error(`bad ${x}`);
}
export default function main(): string {
    try {
        fail("y");
        return "no";
    } catch (e) {
        return e instanceof Error ? e.message : "?";
    }
}
"#;
    assert_eq!(run("caught", caught), Ok("bad y".to_owned()));
    let uncaught = r#"export default function main(): string {
    throw new Error("stop");
}
"#;
    assert_eq!(run("uncaught", uncaught), Err("Error: stop".to_owned()));
}

#[test]
fn optional_chaining_gives_undefined_on_a_missing_object() {
    let source = r#"interface Outer { inner: number }
export default function main(): string {
    const m = new Map<string, Outer>();
    m.set("a", { inner: 7 });
    return [m.get("a")?.inner ?? -1, m.get("b")?.inner ?? -1].join(" ");
}
"#;
    assert_eq!(run("optional", source), Ok("7 -1".to_owned()));
}

#[test]
fn integer_operators_follow_the_32_bit_conversions() {
    // -1 >>> 0 is ToUint32(-1); 0xfffffffe | 0 is ToInt32; 1 << 31 wraps to the sign bit.
    let source = r#"export default function main(): string {
    return [-1 >>> 0, 0xffff_fffe | 0, 1 << 31, 0x1234 & 0xff].join(" ");
}
"#;
    assert_eq!(run("int32", source), Ok("4294967295 -2 -2147483648 52".to_owned()));
}
