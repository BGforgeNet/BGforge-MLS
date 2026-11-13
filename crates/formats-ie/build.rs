//! Generates the field tables from the spec exports and their topology sidecars under `spec/`, so the built library
//! carries static tables and parses no JSON. Each export's stored hash and a hash recomputed here are both emitted;
//! a unit test compares them, so a file cannot vouch for itself.

use std::{collections::HashMap, env, error::Error, fs, path::Path};

use serde_json::Value;
use sha2::{Digest, Sha256};

type BuildResult<T> = Result<T, Box<dyn Error>>;

fn main() -> BuildResult<()> {
    let spec_dir = Path::new(&env::var("CARGO_MANIFEST_DIR")?).join("spec");
    let out_dir = env::var("OUT_DIR")?;
    let (eff_export, eff_topology, mut eff_tables) = load(&spec_dir, "eff")?;
    let sections = array(&eff_topology, "sections")?;
    if sections.len() != 1
        || sections[0] != serde_json::json!({"name":"effects", "struct":"body", "offset":8, "count":1})
    {
        return Err("eff.topology.json: expected one v2 effect at offset 8".into());
    }
    emit_struct(
        &mut eff_tables,
        "HEADER",
        &eff_export,
        "header",
        &["signature", "version"],
    )?;
    fs::write(Path::new(&out_dir).join("eff_tables.rs"), eff_tables)?;
    let (itm_export, _, _) = load(&spec_dir, "itm")?;
    let mut effects = String::new();
    emit_struct(&mut effects, "V1", &itm_export, "effect", &[])?;
    emit_struct(&mut effects, "V2", &eff_export, "body", &[])?;
    fs::write(Path::new(&out_dir).join("effect_tables.rs"), effects)?;
    for format in ["itm", "spl"] {
        fs::write(
            Path::new(&out_dir).join(format!("{format}_tables.rs")),
            ability_effects(&spec_dir, format)?,
        )?;
    }
    fs::write(Path::new(&out_dir).join("cre_tables.rs"), cre(&spec_dir)?)?;
    fs::write(Path::new(&out_dir).join("are_tables.rs"), are(&spec_dir)?)?;
    fs::write(Path::new(&out_dir).join("sto_tables.rs"), sto(&spec_dir)?)?;
    Ok(())
}

/// The record sections a format's topology names, checked against the expected names, as (offset, count) field
/// names in order.
fn record_sections<'a>(topology: &'a Value, format: &str, expected: &[&str]) -> BuildResult<Vec<(&'a str, &'a str)>> {
    let sections = array(topology, "sections")?;
    if sections.len() != expected.len() {
        return Err(format!("{format}.topology.json: expected the sections {expected:?}").into());
    }
    sections
        .iter()
        .zip(expected)
        .map(|(section, name)| {
            expect_eq(section, "name", name)?;
            Ok((text(section, "offsetField")?, text(section, "countField")?))
        })
        .collect()
}

fn are(spec_dir: &Path) -> BuildResult<String> {
    let (export, topology, mut out) = load(spec_dir, "are")?;
    let identity = [text(&topology, "signatureField")?, text(&topology, "versionField")?];
    let header = emit_struct(&mut out, "HEADER", &export, text(&topology, "header")?, &identity)?;
    let container = emit_struct(&mut out, "CONTAINER", &export, "container", &[])?;
    emit_struct(&mut out, "ITEM", &export, "item", &[])?;
    // Item removal reads containers and items by record and relinks each container's range of the item table.
    let [(containers_offset, containers_count), (items_offset, items_count)] =
        record_sections(&topology, "are", &["containers", "items"])?[..]
    else {
        return Err("are.topology.json: expected the containers and items sections".into());
    };
    let range = topology
        .get("containerItems")
        .ok_or("are.topology.json: no containerItems")?;
    let [signature_field, version_field] = identity;
    let bindings = [
        ("SIGNATURE_FIELD", &header, signature_field),
        ("VERSION_FIELD", &header, version_field),
        ("CONTAINERS_OFFSET", &header, containers_offset),
        ("CONTAINERS_COUNT", &header, containers_count),
        ("ITEMS_OFFSET", &header, items_offset),
        ("ITEMS_COUNT", &header, items_count),
        ("CONTAINER_FIRST_ITEM", &container, text(range, "indexField")?),
        ("CONTAINER_ITEM_COUNT", &container, text(range, "countField")?),
    ];
    emit_bindings(&mut out, &bindings, "are")?;
    Ok(out)
}

fn sto(spec_dir: &Path) -> BuildResult<String> {
    let (export, topology, mut out) = load(spec_dir, "sto")?;
    let identity = [text(&topology, "signatureField")?, text(&topology, "versionField")?];
    let header = emit_struct(&mut out, "HEADER", &export, text(&topology, "header")?, &identity)?;
    emit_struct(&mut out, "ITEM", &export, "item", &[])?;
    let [(items_offset, items_count)] = record_sections(&topology, "sto", &["items"])?[..] else {
        return Err("sto.topology.json: expected the items section".into());
    };
    let [signature_field, version_field] = identity;
    let bindings = [
        ("SIGNATURE_FIELD", &header, signature_field),
        ("VERSION_FIELD", &header, version_field),
        ("ITEMS_OFFSET", &header, items_offset),
        ("ITEMS_COUNT", &header, items_count),
    ];
    emit_bindings(&mut out, &bindings, "sto")?;
    Ok(out)
}

/// An export and its topology, read and watched, with the preamble every table file starts with: the two hashes,
/// the signature and the version.
fn load(spec_dir: &Path, format: &str) -> BuildResult<(Value, Value, String)> {
    let export_path = spec_dir.join(format!("{format}.json"));
    let topology_path = spec_dir.join(format!("{format}.topology.json"));
    println!("cargo::rerun-if-changed={}", export_path.display());
    println!("cargo::rerun-if-changed={}", topology_path.display());
    let export_text = fs::read_to_string(&export_path)?;
    let (stored_hash, body_hash) = hashes(&export_text, format)?;
    let export: Value = serde_json::from_str(&export_text)?;
    let topology: Value = serde_json::from_str(&fs::read_to_string(&topology_path)?)?;
    let mut out = format!("// Generated by build.rs from spec/{format}.json and spec/{format}.topology.json.\n\n");
    out += &format!("pub(crate) const EXPORT_HASH: &str = {stored_hash:?};\n");
    out += &format!("#[cfg(test)]\npub(crate) const EXPORT_BODY_SHA256: &str = {body_hash:?};\n");
    out += &format!(
        "pub(crate) const SIGNATURE: &[u8] = {:?}.as_bytes();\n",
        text(&export, "signature")?
    );
    out += &format!(
        "pub(crate) const VERSION: &[u8] = {:?}.as_bytes();\n\n",
        text(&export, "version")?
    );
    Ok((export, topology, out))
}

fn ability_effects(spec_dir: &Path, format: &str) -> BuildResult<String> {
    let (export, topology, mut out) = load(spec_dir, format)?;
    let header_name = text(&topology, "header")?;
    let identity = [text(&topology, "signatureField")?, text(&topology, "versionField")?];
    let header = emit_struct(&mut out, "HEADER", &export, header_name, &identity)?;
    let ability = emit_struct(&mut out, "ABILITY", &export, "ability", &[])?;
    out += "use crate::ie_common::effects::V1 as EFFECT;\n";

    // Abilities are counted by a header field, effects run from their offset to the end
    // of the file, and effect ranges owned by the header and by each ability. Anything else fails the build.
    let sections = array(&topology, "sections")?;
    let [abilities, effects] = sections.as_slice() else {
        return Err(format!("{format}.topology.json: expected exactly the abilities and effects sections").into());
    };
    expect_eq(abilities, "name", "abilities")?;
    expect_eq(abilities, "struct", "ability")?;
    expect_eq(effects, "name", "effects")?;
    expect_eq(effects, "struct", "effect")?;
    expect_eq(effects, "extent", "to-eof")?;
    let ranges = array(&topology, "effectRanges")?;
    let [header_range, ability_range] = ranges.as_slice() else {
        return Err(
            format!("{format}.topology.json: expected effect ranges owned by the header and by the ability").into(),
        );
    };
    expect_eq(header_range, "owner", header_name)?;
    expect_eq(ability_range, "owner", "ability")?;

    let [signature_field, version_field] = identity;
    let bindings = [
        ("SIGNATURE_FIELD", &header, signature_field),
        ("VERSION_FIELD", &header, version_field),
        ("ABILITIES_OFFSET", &header, text(abilities, "offsetField")?),
        ("ABILITIES_COUNT", &header, text(abilities, "countField")?),
        ("EFFECTS_OFFSET", &header, text(effects, "offsetField")?),
        ("HEADER_EFFECTS_INDEX", &header, text(header_range, "indexField")?),
        ("HEADER_EFFECTS_COUNT", &header, text(header_range, "countField")?),
        ("ABILITY_EFFECTS_INDEX", &ability, text(ability_range, "indexField")?),
        ("ABILITY_EFFECTS_COUNT", &ability, text(ability_range, "countField")?),
    ];
    emit_bindings(&mut out, &bindings, format)?;
    out += &format!(
        "pub(crate) static TABLES: crate::ie_common::Tables = crate::ie_common::Tables {{ id: {format:?}, label: {:?}, header: &HEADER, ability: &ABILITY, effect: &EFFECT, signature: SIGNATURE, version: VERSION,\n",
        format.to_ascii_uppercase()
    );
    for (ident, _, _) in &bindings {
        out += &format!("{}: {ident},\n", ident.to_ascii_lowercase());
    }
    out += "};\n";
    Ok(out)
}

/// The CRE sections, in the order the canonical layout writes them after the header.
const CRE_SECTIONS: [(&str, &str); 5] = [
    ("knownSpells", "KNOWN_SPELLS"),
    ("spellMemInfo", "SPELL_MEM_INFO"),
    ("memorizedSpells", "MEMORIZED_SPELLS"),
    ("effects", "EFFECTS"),
    ("items", "ITEMS"),
];

fn cre(spec_dir: &Path) -> BuildResult<String> {
    let (export, topology, mut out) = load(spec_dir, "cre")?;
    let header_name = text(&topology, "header")?;
    let identity = [text(&topology, "signatureField")?, text(&topology, "versionField")?];
    let header = emit_struct(&mut out, "HEADER", &export, header_name, &identity)?;
    for (name, ident) in [
        ("knownSpell", "KNOWN_SPELL"),
        ("spellMemInfo", "SPELL_MEM_INFO"),
        ("memorizedSpell", "MEMORIZED_SPELL"),
        ("item", "ITEM"),
    ] {
        emit_struct(&mut out, ident, &export, name, &[])?;
    }
    let ranges = topology
        .get("memorizationRanges")
        .ok_or("cre: no memorization ranges")?;
    expect_eq(ranges, "owner", "spellMemInfo")?;
    out += &format!(
        "pub(crate) const MEM_START: &str = {:?};\n",
        text(ranges, "startField")?
    );
    out += &format!(
        "pub(crate) const MEM_COUNT: &str = {:?};\n",
        text(ranges, "countField")?
    );

    // The decoder reads the CRE shape: five counted sections in this order, the effect record chosen by a header
    // byte, and the fixed item-slot block. Anything else fails the build.
    let sections = array(&topology, "sections")?;
    if sections.len() != CRE_SECTIONS.len() {
        return Err("cre.topology.json: expected the five counted sections".into());
    }
    let [signature_field, version_field] = identity;
    let mut bindings = vec![
        ("SIGNATURE_FIELD".to_owned(), signature_field),
        ("VERSION_FIELD".to_owned(), version_field),
    ];
    for (section, (name, ident)) in sections.iter().zip(CRE_SECTIONS) {
        expect_eq(section, "name", name)?;
        bindings.push((format!("{ident}_OFFSET"), text(section, "offsetField")?));
        bindings.push((format!("{ident}_COUNT"), text(section, "countField")?));
    }
    let effects = &sections[3];
    let by_version = effects
        .get("structByVersion")
        .ok_or("cre.topology.json: effects without structByVersion")?;
    expect_eq(by_version, "0", "effectV1")?;
    expect_eq(by_version, "1", "effectV2")?;
    bindings.push(("EFFECT_VERSION".to_owned(), text(effects, "versionField")?));
    let slots = topology.get("itemSlots").ok_or("cre.topology.json: no itemSlots")?;
    bindings.push(("ITEM_SLOTS_OFFSET".to_owned(), text(slots, "offsetField")?));
    let borrowed: Vec<(&str, &HashMap<String, String>, &str)> = bindings
        .iter()
        .map(|(ident, name)| (ident.as_str(), &header, *name))
        .collect();
    emit_bindings(&mut out, &borrowed, "cre")?;

    let item_slots = export.get("itemSlots").ok_or("cre.json: no itemSlots")?;
    let labels: Vec<&str> = array(item_slots, "labels")?
        .iter()
        .map(|l| l.as_str().ok_or("cre.json: an item-slot label is not a string"))
        .collect::<Result<_, _>>()?;
    let count = number(item_slots, "count")?;
    if labels.len() as u64 != count {
        return Err(format!("cre.json: {} item-slot labels for {count} slots", labels.len()).into());
    }
    out += &format!("pub(crate) const ITEM_SLOT_COUNT: usize = {count};\n");
    out += &format!(
        "pub(crate) const ITEM_REF_SLOT_COUNT: usize = {};\n",
        number(item_slots, "refCount")?
    );
    out += &format!("pub(crate) static ITEM_SLOT_LABELS: [&str; {count}] = {labels:?};\n");
    Ok(out)
}

fn emit_bindings(
    out: &mut String,
    bindings: &[(&str, &HashMap<String, String>, &str)],
    format: &str,
) -> BuildResult<()> {
    for (ident, fields, name) in bindings {
        let literal = fields
            .get(*name)
            .ok_or_else(|| format!("{format}.topology.json names {name}, not in the export"))?;
        *out += &format!("pub(crate) const {ident}: Field = {literal};\n");
    }
    Ok(())
}

fn expect_eq(value: &Value, key: &str, expected: &str) -> BuildResult<()> {
    let found = text(value, key)?;
    if found == expected {
        Ok(())
    } else {
        Err(format!("topology {key}: expected {expected}, found {found}").into())
    }
}

/// The stored hash, and the sha256 of the file without its second line, which holds the hash member alone.
fn hashes(file: &str, format: &str) -> BuildResult<(String, String)> {
    let mut lines = file.split_inclusive('\n');
    let first = lines.next().ok_or_else(|| format!("{format}.json is empty"))?;
    let second = lines
        .next()
        .ok_or_else(|| format!("{format}.json has no second line"))?;
    let stored = second
        .trim()
        .strip_prefix("\"hash\": \"")
        .and_then(|rest| rest.strip_suffix("\","))
        .ok_or_else(|| format!("the second line of {format}.json is not the hash member"))?;
    let body: String = std::iter::once(first).chain(lines).collect();
    let digest = Sha256::digest(body.as_bytes());
    Ok((
        stored.to_owned(),
        digest.iter().map(|byte| format!("{byte:02x}")).collect(),
    ))
}

/// Emits `static <IDENT>: Struct` and returns each field's Rust literal by name.
fn emit_struct(
    out: &mut String,
    ident: &str,
    export: &Value,
    name: &str,
    identity: &[&str],
) -> BuildResult<HashMap<String, String>> {
    let spec = export
        .get("structs")
        .and_then(|structs| structs.get(name))
        .ok_or_else(|| format!("the export has no struct {name}"))?;
    let size = number(spec, "size")?;
    let mut literals = HashMap::new();
    let mut fields = String::new();
    let mut next = 0;
    for field in array(spec, "fields")? {
        let field_name = text(field, "name")?;
        let offset = number(field, "offset")?;
        if offset != next {
            return Err(format!("{name}.{field_name}: offset {offset}, but the previous field ends at {next}").into());
        }
        next = offset + number(field, "size")?;
        let packed_mask = match packed_mask(field, &format!("{name}.{field_name}"))? {
            Some(mask) => format!("Some({mask:#x})"),
            None => "None".to_owned(),
        };
        let role = if identity.contains(&field_name) {
            "Identity"
        } else {
            role(field)?
        };
        let (closed_enum, domain) = value_checks(field, &format!("{name}.{field_name}"))?;
        let literal = format!(
            "Field {{ name: {field_name:?}, offset: {offset}, kind: {}, role: Role::{role}, closed_enum: {closed_enum}, domain: {domain}, packed_mask: {packed_mask}, bit_range: None }}",
            kind(field)?
        );
        fields += &format!("        {literal},\n");
        literals.insert(field_name.to_owned(), literal);
        if let Some(parts) = field.get("parts").and_then(Value::as_array) {
            for part in parts {
                let part_name = text(part, "name")?;
                let range = array(part, "bitRange")?;
                let start = range[0].as_u64().ok_or("invalid packed offset")?;
                let width = range[1].as_u64().ok_or("invalid packed width")?;
                let literal = format!(
                    "Field {{ name: {part_name:?}, offset: {offset}, kind: {}, role: Role::{role}, closed_enum: None, domain: None, packed_mask: None, bit_range: Some(({start}, {width})) }}",
                    kind(field)?
                );
                fields += &format!("        {literal},\n");
                literals.insert(part_name.to_owned(), literal);
            }
        }
    }
    if next != size {
        return Err(format!("{name}: fields end at {next}, but the struct size is {size}").into());
    }
    *out += &format!(
        "pub(crate) static {ident}: Struct = Struct {{\n    name: {name:?},\n    size: {size},\n    fields: &[\n{fields}    ],\n}};\n\n"
    );
    Ok(literals)
}

/// For a slot holding packed parts, the bits the parts cover (the canonical encoding zeroes the rest). The parts
/// carry no check the tables would drop: a part's domain must admit every value its bits can hold, and no part has
/// an enum; a part with a narrower check fails the build.
fn packed_mask(field: &Value, at: &str) -> BuildResult<Option<u64>> {
    let Some(parts) = field.get("parts").and_then(Value::as_array) else {
        return Ok(None);
    };
    let mut mask = 0_u64;
    for part in parts {
        let part_name = text(part, "name")?;
        if part.get("enum").is_some() {
            return Err(format!("{at}.{part_name}: an enum on a packed part is not implemented").into());
        }
        let range = part.get("bitRange").and_then(Value::as_array);
        let bit = |i: usize| range.and_then(|r| r.get(i)).and_then(Value::as_u64);
        let (Some(start), Some(bits)) = (bit(0), bit(1)) else {
            return Err(format!("{at}.{part_name}: no bit range").into());
        };
        if let Some(domain) = part.get("domain") {
            let (lo, hi) = (signed(domain, "min")?, signed(domain, "max")?);
            if lo > 0 || hi < (1_i64 << bits) - 1 {
                return Err(
                    format!("{at}.{part_name}: a domain narrower than its {bits} bits is not implemented").into(),
                );
            }
        }
        mask |= ((1_u64 << bits) - 1) << start;
    }
    Ok(Some(mask))
}

/// The value checks the spec declares on a field, as Rust literals: the keys of a closed enum (an open one is
/// advisory and checks nothing), and the domain bounds.
fn value_checks(field: &Value, at: &str) -> BuildResult<(String, String)> {
    if text(field, "kind")? == "array" {
        let element = field.get("element").into_iter();
        let slots = field
            .get("slotElements")
            .and_then(Value::as_array)
            .into_iter()
            .flatten();
        if element
            .chain(slots)
            .any(|e| closed_enum_keys(e).is_some() || e.get("domain").is_some())
        {
            return Err(format!("{at}: value checks on array elements are not implemented").into());
        }
        return Ok(("None".to_owned(), "None".to_owned()));
    }
    let closed_enum = match closed_enum_keys(field) {
        Some(keys) => {
            let keys = keys?;
            format!("Some(&{keys:?})")
        }
        None => "None".to_owned(),
    };
    let domain = match field.get("domain") {
        Some(domain) => format!("Some(({}, {}))", signed(domain, "min")?, signed(domain, "max")?),
        None => "None".to_owned(),
    };
    Ok((closed_enum, domain))
}

/// The sorted keys of a closed enum table, `None` when the field has none or it is open.
fn closed_enum_keys(field: &Value) -> Option<BuildResult<Vec<i64>>> {
    let table = field.get("enum")?.as_object()?;
    if field.get("enumOpen").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let keys: Result<Vec<i64>, _> = table.keys().map(|key| key.parse::<i64>()).collect();
    Some(
        keys.map(|mut keys| {
            keys.sort_unstable();
            keys
        })
        .map_err(|error| format!("enum key is not an integer: {error}").into()),
    )
}

fn signed(value: &Value, key: &str) -> BuildResult<i64> {
    value
        .get(key)
        .and_then(Value::as_i64)
        .ok_or_else(|| format!("missing integer {key}").into())
}

fn kind(field: &Value) -> BuildResult<String> {
    Ok(match text(field, "kind")? {
        "scalar" => format!("Kind::Int({})", int(field)?),
        "chars" => format!("Kind::Chars({})", number(field, "count")?),
        "array" => {
            let element = field.get("element").ok_or("array field without an element")?;
            format!(
                "Kind::Array {{ element: {}, count: {} }}",
                int(element)?,
                number(field, "count")?
            )
        }
        other => return Err(format!("unknown field kind {other}").into()),
    })
}

fn int(field: &Value) -> BuildResult<&'static str> {
    Ok(match text(field, "codec")? {
        "uint8" => "Int::U8",
        "uint16" => "Int::U16",
        "uint32" => "Int::U32",
        "int8" => "Int::I8",
        "int16" => "Int::I16",
        "int32" => "Int::I32",
        other => return Err(format!("codec {other} has no little-endian Infinity Engine reading").into()),
    })
}

fn role(field: &Value) -> BuildResult<&'static str> {
    Ok(match field.get("role").and_then(Value::as_str).unwrap_or("data") {
        "data" => "Data",
        "derivedCount" => "DerivedCount",
        "derivedOffset" => "DerivedOffset",
        "derivedIndex" => "DerivedIndex",
        "reserved" => "Reserved",
        other => return Err(format!("unknown field role {other}").into()),
    })
}

fn text<'a>(value: &'a Value, key: &str) -> BuildResult<&'a str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing string {key}").into())
}

fn number(value: &Value, key: &str) -> BuildResult<u64> {
    value
        .get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("missing number {key}").into())
}

fn array<'a>(value: &'a Value, key: &str) -> BuildResult<&'a Vec<Value>> {
    value
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| format!("missing array {key}").into())
}
