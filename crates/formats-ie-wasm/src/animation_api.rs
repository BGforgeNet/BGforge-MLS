//! Byte-span transport for declarations. Engine interpretation stays in image-ie.

use formats_ie::store::Failure;
use image_ie::{animation_index, animation_ini};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case", deny_unknown_fields)]
enum Operation {
    IniRead,
    IniWrite {
        declaration: animation_ini::Declaration,
    },
    Table {
        flavour: String,
    },
    Index {
        resources: Vec<Resource>,
        table: Option<Vec<(i64, animation_index::TableAnimation)>>,
    },
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Resource {
    resref: String,
    extension: String,
    start: usize,
    length: usize,
    readable: Option<bool>,
}

pub(super) fn call(bytes: &[u8], options: &[u8]) -> Result<Vec<u8>, Failure> {
    let operation: Operation = super::parse(options, "animation options")?;
    match operation {
        Operation::IniRead => super::json(&animation_ini::read(bytes)),
        Operation::IniWrite { declaration } => super::json(&declaration.write()),
        Operation::Table { flavour } => super::json(
            &animation_index::table_for_flavour(&flavour)
                .map_err(|error| Failure::BadInput(format!("Invalid animation table: {error}")))?,
        ),
        Operation::Index { resources, table } => {
            let mut codes = &[][..];
            let mut names = &[][..];
            let mut declarations = Vec::new();
            for resource in &resources {
                let end = resource
                    .start
                    .checked_add(resource.length)
                    .ok_or_else(|| Failure::BadInput("Animation resource range overflow".into()))?;
                let data = bytes
                    .get(resource.start..end)
                    .ok_or_else(|| Failure::BadInput("Animation resource range outside input".into()))?;
                match resource.extension.as_str() {
                    "ids" if resource.resref.eq_ignore_ascii_case("ANISND") => codes = data,
                    "ids" if resource.resref.eq_ignore_ascii_case("ANIMATE") => names = data,
                    "ini" => declarations.push((
                        resource.resref.as_str(),
                        (resource.readable != Some(false)).then_some(data),
                    )),
                    _ => return Err(Failure::BadInput("Unknown animation resource".into())),
                }
            }
            let table = table.map(|rows| rows.into_iter().collect());
            super::json(&animation_index::build_index(
                codes,
                names,
                &declarations,
                table.as_ref(),
            ))
        }
    }
}
