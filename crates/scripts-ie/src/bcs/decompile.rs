//! BCS to BAF text, as `compilers/bcs/src/decompile.ts` prints it; the comments there carry each rule's evidence.
//!
//! An action's first stored object is the acting-object override and prints as `ActionOverride(<object>,<action>)`;
//! its own object arguments start at the second slot. A value the install's tables do not name prints as its
//! number. Text is one character per byte, as the TypeScript side reads a script.

use super::ids::Symbols;
use super::signature::{ANYONE, Engine, IDENTIFIER_SLOTS, is_area_tag, object_targets, parse_signature};
use super::{BcsAction, BcsObject, BcsScript, BcsTrigger};

/// An `Area` stored in front of its `Name` inside one string is always this long.
const AREA_LENGTH: usize = 6;

/// JavaScript `String(number)` for the integral values a record holds.
fn js_string(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e21 {
        format!("{}", v as i128)
    } else {
        format!("{v}")
    }
}

fn text(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| char::from(b)).collect()
}

/// The values for a signature's string parameters, in signature order; a pair whose tag is an `Area` may be
/// packed into one stored string, and the shortfall between parameters and filled slots counts how many are.
fn string_arguments(tags: &[&str], stored: &[Vec<u8>]) -> Vec<Vec<u8>> {
    let filled = stored.iter().filter(|s| !s.is_empty()).count();
    let mut packs_left = tags.len().saturating_sub(filled);
    let mut values = Vec::new();
    let mut slot = 0;
    let mut i = 0;
    while i < tags.len() {
        let next = tags.get(i + 1);
        let first = stored.get(slot).cloned().unwrap_or_default();
        let packs =
            packs_left > 0 && next.is_some_and(|n| is_area_tag(tags[i]) || is_area_tag(n)) && first.len() > AREA_LENGTH;
        if let (true, Some(next)) = (packs, next) {
            packs_left -= 1;
            let (area, name) = first.split_at(AREA_LENGTH);
            values.push(if is_area_tag(tags[i]) { area } else { name }.to_vec());
            values.push(if is_area_tag(next) { area } else { name }.to_vec());
            i += 2;
        } else {
            values.push(first);
            i += 1;
        }
        slot += 1;
    }
    values
}

/// Which of an id's rows the record was written against: the last of those taking as many strings as it
/// filled, else the last row.
fn select_signature<'a>(candidates: &'a [String], strings: &[Vec<u8>]) -> Option<&'a str> {
    if candidates.len() <= 1 {
        return candidates.first().map(String::as_str);
    }
    let filled = strings.iter().filter(|s| !s.is_empty()).count();
    let fitting: Vec<&String> = candidates
        .iter()
        .filter(|c| parse_signature(c).is_some_and(|p| p.parameters.iter().filter(|q| q.ty == b'S').count() == filled))
        .collect();
    fitting
        .last()
        .copied()
        .or_else(|| candidates.last())
        .map(String::as_str)
}

fn lookup<'s>(value: f64, table: Option<&str>, symbols: &'s Symbols) -> Option<&'s str> {
    let table = table?;
    // A record stores a signed dword where a table may write the same bits unsigned.
    let unsigned = if value < 0.0 { value + 4_294_967_296.0 } else { value };
    symbols
        .name(table, value as i64)
        .or_else(|| symbols.name(table, unsigned as i64))
}

fn named(value: f64, table: Option<&str>, symbols: &Symbols) -> String {
    lookup(value, table, symbols).map_or_else(|| js_string(value), str::to_owned)
}

fn is_empty_region(region: Option<[i32; 4]>) -> bool {
    region.is_none_or(|r| r.iter().all(|&side| side == -1))
}

fn is_empty_object(object: &BcsObject) -> bool {
    object.string.is_empty()
        && object.ints.iter().all(|&v| v == 0.0)
        && object.trailing.as_deref().unwrap_or(&[]).iter().all(|&v| v == 0.0)
        && is_empty_region(object.region)
}

/// One enumerated field's name. IWD2's SUBRACE is keyed by the race packed into the high half.
fn named_field(fields: &[f64], index: usize, tables: &[&str], symbols: &Symbols) -> String {
    let value = fields[index];
    let subrace = tables.iter().position(|&t| t == "SUBRACE");
    let key = match subrace {
        Some(s) if s == index => {
            let race = tables
                .iter()
                .position(|&t| t == "RACE")
                .and_then(|r| fields.get(r))
                .copied()
                .unwrap_or(0.0);
            f64::from((value as i64 as i32) | ((race as i64 as i32) << 16))
        }
        Some(_) | None => value,
    };
    lookup(key, tables.get(index).copied(), symbols).map_or_else(|| js_string(value), str::to_owned)
}

/// `[EA.GENERAL...]` for the enumerated fields, wrapped by each identifier slot in turn, trailing zeroes dropped.
fn render_object(object: &BcsObject, symbols: &Symbols, engine: Engine) -> String {
    let split = object.ints.len().saturating_sub(IDENTIFIER_SLOTS);
    let mut fields: Vec<f64> = object.ints[..split].to_vec();
    fields.extend(object.trailing.as_deref().unwrap_or(&[]));
    let mut last = fields.len();
    while last > 0 && fields[last - 1] == 0.0 {
        last -= 1;
    }
    let mut out = if last > 0 {
        let tables = object_targets(engine);
        let parts: Vec<String> = (0..last)
            .map(|i| {
                if fields[i] == 0.0 {
                    "0".to_owned()
                } else {
                    named_field(&fields, i, tables, symbols)
                }
            })
            .collect();
        format!("[{}]", parts.join("."))
    } else if !object.string.is_empty() {
        format!("\"{}\"", text(&object.string))
    } else {
        String::new()
    };
    for &slot in &object.ints[split..] {
        if slot == 0.0 {
            continue;
        }
        let name = named(slot, Some("OBJECT"), symbols);
        out = if out.is_empty() { name } else { format!("{name}({out})") };
    }
    let region = match object.region {
        Some(r) if !is_empty_region(object.region) => format!("[{}.{}.{}.{}]", r[0], r[1], r[2], r[3]),
        Some(_) | None => String::new(),
    };
    if out.is_empty() {
        format!("[{ANYONE}]{region}")
    } else {
        format!("{out}{region}")
    }
}

struct Pools<'a> {
    integers: [f64; 3],
    strings: &'a [Vec<u8>],
    objects: &'a [BcsObject],
    point: [f64; 2],
}

/// Draws each argument from the pool its type reads, in signature order; `None` when the signature does not
/// parse or takes an argument type this cannot render.
fn render_call(signature: &str, symbols: &Symbols, engine: Engine, pools: &Pools<'_>) -> Option<String> {
    let parsed = parse_signature(signature)?;
    let tags: Vec<&str> = parsed
        .parameters
        .iter()
        .filter(|p| p.ty == b'S')
        .map(|p| p.tag.as_str())
        .collect();
    let strings = string_arguments(&tags, pools.strings);
    let (mut integer, mut string, mut object) = (0, 0, 0);
    let empty = BcsObject {
        ints: Vec::new(),
        region: None,
        string: Vec::new(),
        trailing: None,
    };
    let mut args = Vec::with_capacity(parsed.parameters.len());
    for parameter in &parsed.parameters {
        args.push(match parameter.ty {
            b'I' => {
                let value = pools.integers.get(integer).copied().unwrap_or(0.0);
                integer += 1;
                named(value, parameter.table.as_deref(), symbols)
            }
            b'S' => {
                let value = strings.get(string).map_or_else(String::new, |s| text(s));
                string += 1;
                format!("\"{value}\"")
            }
            b'O' => {
                let value = pools.objects.get(object).unwrap_or(&empty);
                object += 1;
                render_object(value, symbols, engine)
            }
            b'P' => format!("[{}.{}]", js_string(pools.point[0]), js_string(pools.point[1])),
            // `A:` (an action argument) has no stored instance in the BG family to read a form off.
            _ => return None,
        });
    }
    Some(format!("{}({})", parsed.name, args.join(",")))
}

/// A BG1-era record that stores no string slots carries a string argument in an object's name.
fn scavenged_strings(objects: &[BcsObject]) -> Vec<Vec<u8>> {
    objects
        .iter()
        .map(|o| o.string.clone())
        .filter(|s| !s.is_empty())
        .collect()
}

fn at(values: &[f64], i: usize) -> f64 {
    values.get(i).copied().unwrap_or(0.0)
}

/// Stored trigger numbers are `[id, integer, flags, integer, integer]`; bit 0 of the flags negates it.
fn render_trigger(trigger: &BcsTrigger, symbols: &Symbols, engine: Engine, over: Option<&BcsTrigger>) -> String {
    let id = at(&trigger.ints, 0);
    let scavenged;
    let strings = if trigger.strings.is_empty() {
        scavenged = scavenged_strings(std::slice::from_ref(&trigger.object));
        &scavenged
    } else {
        &trigger.strings
    };
    let point = trigger.point.map_or([0.0, 0.0], |p| [f64::from(p[0]), f64::from(p[1])]);
    let call = select_signature(symbols.trigger_rows(id as i64), &trigger.strings).and_then(|signature| {
        render_call(
            signature,
            symbols,
            engine,
            &Pools {
                integers: [at(&trigger.ints, 1), at(&trigger.ints, 3), at(&trigger.ints, 4)],
                strings,
                objects: std::slice::from_ref(&trigger.object),
                point,
            },
        )
    });
    let negated = (at(&trigger.ints, 2) as i64) & 1 == 1;
    let body = call.unwrap_or_else(|| format!("UnknownTrigger{}()", js_string(id)));
    let retargeted = match over {
        None => body,
        Some(o) => format!("TriggerOverride({},{body})", render_object(&o.object, symbols, engine)),
    };
    format!("{}{retargeted}", if negated { "!" } else { "" })
}

/// Whether this record is the stored half of a `TriggerOverride`: a `NextTriggerObject` taking one object.
fn is_override_trigger(trigger: &BcsTrigger, symbols: &Symbols) -> bool {
    select_signature(symbols.trigger_rows(at(&trigger.ints, 0) as i64), &trigger.strings)
        .and_then(parse_signature)
        .is_some_and(|p| p.name == "NextTriggerObject" && p.parameters.len() == 1 && p.parameters[0].ty == b'O')
}

/// Stored action numbers are `[integer, pointX, pointY, integer, integer]`.
fn render_action(action: &BcsAction, symbols: &Symbols, engine: Engine) -> String {
    let arguments = action.objects.get(1..).unwrap_or(&[]);
    let scavenged;
    let strings = if action.strings.is_empty() {
        scavenged = scavenged_strings(arguments);
        &scavenged
    } else {
        &action.strings
    };
    let call = select_signature(symbols.action_rows(action.id as i64), &action.strings).and_then(|signature| {
        render_call(
            signature,
            symbols,
            engine,
            &Pools {
                integers: [at(&action.ints, 0), at(&action.ints, 3), at(&action.ints, 4)],
                strings,
                objects: arguments,
                point: [at(&action.ints, 1), at(&action.ints, 2)],
            },
        )
    });
    let body = call.unwrap_or_else(|| format!("UnknownAction{}()", js_string(action.id)));
    match action.objects.first() {
        Some(acting) if !is_empty_object(acting) => {
            format!("ActionOverride({},{body})", render_object(acting, symbols, engine))
        }
        Some(_) | None => body,
    }
}

/// How many following triggers an `OR` groups, or `None` for anything else.
fn or_count(trigger: &BcsTrigger, symbols: &Symbols) -> Option<usize> {
    let signature = select_signature(symbols.trigger_rows(at(&trigger.ints, 0) as i64), &trigger.strings)?;
    (parse_signature(signature)?.name == "OR").then(|| at(&trigger.ints, 1).max(0.0) as usize)
}

/// The whole script as BAF text.
#[must_use]
pub fn decompile(script: &BcsScript, symbols: &Symbols, engine: Engine) -> String {
    let mut out: Vec<String> = Vec::new();
    for block in &script.blocks {
        out.push("IF".to_owned());
        // `OR(n)` groups the next n lines, indented; a folded override pair spends one line.
        let mut grouped = 0usize;
        let mut over: Option<&BcsTrigger> = None;
        for trigger in &block.triggers {
            if over.is_none() && is_override_trigger(trigger, symbols) {
                over = Some(trigger);
                continue;
            }
            let indent = if grouped > 0 { "    " } else { "  " };
            grouped = grouped.saturating_sub(1);
            out.push(format!("{indent}{}", render_trigger(trigger, symbols, engine, over)));
            over = None;
            if let Some(count) = or_count(trigger, symbols) {
                grouped = count;
            }
        }
        // An override with nothing after it prints as the table names it.
        if let Some(o) = over {
            let indent = if grouped > 0 { "    " } else { "  " };
            out.push(format!("{indent}{}", render_trigger(o, symbols, engine, None)));
        }
        out.push("THEN".to_owned());
        for response in &block.responses {
            out.push(format!("  RESPONSE #{}", js_string(response.weight)));
            for action in &response.actions {
                out.push(format!("    {}", render_action(action, symbols, engine)));
            }
        }
        out.push("END".to_owned());
        out.push(String::new());
    }
    out.join("\n")
}
