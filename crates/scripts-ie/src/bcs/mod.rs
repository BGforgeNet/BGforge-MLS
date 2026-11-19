//! BCS: the compiled script tree, read from and written to its text form, decompiled to BAF and compiled from it,
//! as `compilers/bcs/src` does each. Numbers are kept as `f64` where the TypeScript codec keeps a raw JavaScript
//! number, so a value round-trips as that codec prints it.

#[cfg(feature = "baf")]
pub mod compile;
pub mod decompile;
pub mod ids;
pub mod read;
pub mod signature;

use std::io::Write as _;

#[cfg(feature = "baf")]
pub use compile::{BafCompiler, Diagnostic, compile_baf};
pub use decompile::decompile;
pub use ids::Symbols;
pub use read::read;
pub use signature::Engine;

/// The target of a trigger or action: `OB` ... `OB`.
#[derive(Debug, Clone, PartialEq)]
pub struct BcsObject {
    /// Every plain number stored ahead of the name: the enumerated fields, then the five identifier slots.
    pub ints: Vec<f64>,
    /// The rectangle stored between the numbers and the name; absent on BG.
    pub region: Option<[i32; 4]>,
    /// The one quoted field.
    pub string: Vec<u8>,
    /// Numbers stored after the name (IWD2).
    pub trailing: Option<Vec<f64>>,
}

/// `TR` ... `TR`, inside a condition.
#[derive(Debug, Clone, PartialEq)]
pub struct BcsTrigger {
    /// `[id, integer, flags, integer, integer]` as stored; an older writer stores fewer.
    pub ints: Vec<f64>,
    /// A Torment trigger's coordinate.
    pub point: Option<[i32; 2]>,
    /// Both quoted fields, or none.
    pub strings: Vec<Vec<u8>>,
    /// The trigger's object.
    pub object: BcsObject,
}

/// `AC` ... `AC`, inside a response.
#[derive(Debug, Clone, PartialEq)]
pub struct BcsAction {
    /// The action id.
    pub id: f64,
    /// The acting object, then the action's two object slots.
    pub objects: Vec<BcsObject>,
    /// `[integer, pointX, pointY, integer, integer]` as stored.
    pub ints: Vec<f64>,
    /// Both quoted fields, or none.
    pub strings: Vec<Vec<u8>>,
}

/// `RE` ... `RE`, inside a response set.
#[derive(Debug, Clone, PartialEq)]
pub struct BcsResponse {
    /// The response's weight.
    pub weight: f64,
    /// Its actions.
    pub actions: Vec<BcsAction>,
}

/// `CR` ... `CR`: one condition and one response set.
#[derive(Debug, Clone, PartialEq)]
pub struct BcsBlock {
    /// The condition.
    pub triggers: Vec<BcsTrigger>,
    /// The responses.
    pub responses: Vec<BcsResponse>,
}

/// `SC` ... `SC`, the whole file.
#[derive(Debug, Clone, PartialEq)]
pub struct BcsScript {
    /// The blocks in file order.
    pub blocks: Vec<BcsBlock>,
}

/// JavaScript `String(number)` for the integral values a record holds, written straight into the output.
fn num(out: &mut Vec<u8>, v: f64) {
    if v.fract() == 0.0 && v.abs() < 1e21 {
        let _ = write!(out, "{}", v as i128);
    } else {
        let _ = write!(out, "{v}");
    }
}

fn nums(out: &mut Vec<u8>, vs: &[f64]) {
    for (i, v) in vs.iter().enumerate() {
        if i > 0 {
            out.push(b' ');
        }
        num(out, *v);
    }
}

fn quote(out: &mut Vec<u8>, s: &[u8]) {
    out.push(b'"');
    out.extend_from_slice(s);
    out.push(b'"');
}

/// `"a" "b" `: a trigger writes a space on both sides of its pair, an action only after.
fn quoted_pair(out: &mut Vec<u8>, strings: &[Vec<u8>], leading_space: bool) {
    if strings.is_empty() {
        return;
    }
    if leading_space {
        out.push(b' ');
    }
    for (i, s) in strings.iter().enumerate() {
        if i > 0 {
            out.push(b' ');
        }
        quote(out, s);
    }
    out.push(b' ');
}

fn marker(out: &mut Vec<u8>, m: &[u8]) {
    out.extend_from_slice(m);
    out.push(b'\n');
}

/// `<ints> [<rect>] "<string>" <ints> ` then the marker, only the parts the record carries.
fn write_object(out: &mut Vec<u8>, o: &BcsObject) {
    marker(out, b"OB");
    nums(out, &o.ints);
    if let Some(r) = o.region {
        let _ = write!(out, " [{}.{}.{}.{}]", r[0], r[1], r[2], r[3]);
    }
    out.push(b' ');
    quote(out, &o.string);
    if let Some(t) = o.trailing.as_ref().filter(|t| !t.is_empty()) {
        out.push(b' ');
        nums(out, t);
        out.push(b' ');
    }
    marker(out, b"OB");
}

/// Writes a script as `compilers/bcs/src/write.ts` does: each record's fields ride on the marker after them.
#[must_use]
pub fn write(script: &BcsScript) -> Vec<u8> {
    let mut out = Vec::with_capacity(4096);
    marker(&mut out, b"SC");
    for block in &script.blocks {
        marker(&mut out, b"CR");
        marker(&mut out, b"CO");
        for t in &block.triggers {
            marker(&mut out, b"TR");
            nums(&mut out, &t.ints);
            if let Some(p) = t.point {
                let _ = write!(out, " [{},{}]", p[0], p[1]);
            }
            quoted_pair(&mut out, &t.strings, true);
            write_object(&mut out, &t.object);
            marker(&mut out, b"TR");
        }
        marker(&mut out, b"CO");
        marker(&mut out, b"RS");
        for r in &block.responses {
            marker(&mut out, b"RE");
            num(&mut out, r.weight);
            for a in &r.actions {
                marker(&mut out, b"AC");
                num(&mut out, a.id);
                for o in &a.objects {
                    write_object(&mut out, o);
                }
                nums(&mut out, &a.ints);
                quoted_pair(&mut out, &a.strings, false);
                marker(&mut out, b"AC");
            }
            marker(&mut out, b"RE");
        }
        marker(&mut out, b"RS");
        marker(&mut out, b"CR");
    }
    marker(&mut out, b"SC");
    out
}
