//! Frozen set.json v1 fields. Filesystem paths and import policy belong to the caller.

use crate::Error;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Source {
    pub id: f64,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flavour: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Member {
    pub resref: String,
    pub armour: f64,
    pub directory: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub manifest_version: u32,
    pub kind: &'static str,
    pub source: Source,
    pub members: Vec<Member>,
}

#[must_use]
pub fn write(source: Source, members: Vec<Member>) -> Manifest {
    Manifest {
        manifest_version: 1,
        kind: "bgforge-animation-set",
        source,
        members,
    }
}

pub fn read(value: &Value) -> Result<Manifest, Error> {
    let object = value.as_object().ok_or_else(|| {
        Error::Invalid("readSetManifest: not an exported animation set (manifest is not an object)".into())
    })?;
    if object.get("kind").and_then(Value::as_str) != Some("bgforge-animation-set") {
        return Err(Error::Invalid("readSetManifest: not an exported animation set".into()));
    }
    if object.get("manifestVersion").and_then(Value::as_f64) != Some(1.0) {
        return Err(Error::Invalid(format!(
            "readSetManifest: unsupported manifest version {}",
            object
                .get("manifestVersion")
                .map_or("undefined".into(), Value::to_string)
        )));
    }
    let source = object
        .get("source")
        .ok_or_else(|| Error::Invalid("readSetManifest: the source names no id and title".into()))?;
    // Optional means absent, not null. Extra keys are intentionally ignored by the frozen v1 reader.
    if source.get("flavour").is_some_and(|v| !v.is_string()) {
        return Err(Error::Invalid(
            "readSetManifest: the source names no id and title".into(),
        ));
    }
    let source: Source = serde_json::from_value(source.clone())
        .map_err(|_| Error::Invalid("readSetManifest: the source names no id and title".into()))?;
    let members = object.get("members").ok_or_else(|| {
        Error::Invalid("readSetManifest: every member needs a resref, an armour level and a directory".into())
    })?;
    let members: Vec<Member> = serde_json::from_value(members.clone()).map_err(|_| {
        Error::Invalid("readSetManifest: every member needs a resref, an armour level and a directory".into())
    })?;
    Ok(write(source, members))
}
