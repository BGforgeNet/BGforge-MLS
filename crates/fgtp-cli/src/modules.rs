use crate::Result;
use serde_json::Value;
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};
use transform_core::{Request, Resolution, Service, Snapshot, TransformResult, TranslationPolicy};

fn read(path: &Path) -> Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::NotFound | ErrorKind::NotADirectory | ErrorKind::IsADirectory
            ) =>
        {
            Ok(None)
        }
        Err(error) => Err(format!("{}: {error}", path.display()).into()),
    }
}
fn append_suffix(base: &Path, suffix: &str) -> PathBuf {
    let mut name = base.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}
fn probes_source_suffixes(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_none_or(|extension| {
            !matches!(
                extension.to_ascii_lowercase().as_str(),
                "ts" | "tsx" | "js" | "jsx" | "mts" | "cts" | "mjs" | "cjs" | "td" | "tbaf"
            )
        })
}
fn snapshot(base: &Path, extensionless: bool, relative: bool) -> Result<Option<Snapshot>> {
    let candidates = if extensionless {
        let mut candidates = if relative {
            vec![
                append_suffix(base, ".d.ts"),
                append_suffix(base, ".ts"),
                base.join("index.ts"),
            ]
        } else {
            Vec::new()
        };
        candidates.extend([
            base.to_path_buf(),
            append_suffix(base, ".tsx"),
            append_suffix(base, ".ts"),
            append_suffix(base, ".jsx"),
            append_suffix(base, ".js"),
            base.join("index.ts"),
            base.join("index.js"),
        ]);
        candidates
    } else {
        vec![base.to_path_buf()]
    };
    for candidate in candidates {
        if let Some(text) = read(&candidate)? {
            return Ok(Some(Snapshot {
                id: identity(&fs::canonicalize(candidate)?)?,
                revision: "disk".into(),
                text,
            }));
        }
    }
    Ok(None)
}
pub fn identity(path: &Path) -> Result<String> {
    Ok(path
        .to_str()
        .ok_or("Source path must be valid UTF-8")?
        .replace('\\', "/"))
}
fn export_target(value: &Value, subpath: &str) -> Option<String> {
    if let Some(text) = value.as_str() {
        return Some(text.into());
    }
    let entries = value.as_object()?;
    if entries.keys().any(|key| key.starts_with('.')) {
        if let Some(target) = entries.get(subpath) {
            return export_target(target, subpath);
        }
        let mut patterns = entries.iter().collect::<Vec<_>>();
        patterns.sort_by(|(a, _), (b, _)| b.find('*').cmp(&a.find('*')).then_with(|| b.len().cmp(&a.len())));
        for (key, target) in patterns {
            let Some((prefix, suffix)) = key.split_once('*') else {
                continue;
            };
            let Some(middle) = subpath.strip_prefix(prefix).and_then(|text| text.strip_suffix(suffix)) else {
                continue;
            };
            if let Some(target) = export_target(target, subpath) {
                return Some(target.replace('*', middle));
            }
        }
        None
    } else {
        entries
            .iter()
            .filter(|(condition, _)| matches!(condition.as_str(), "import" | "default"))
            .find_map(|(_, target)| export_target(target, subpath))
    }
}
fn load(importer: &str, specifier: &str) -> Result<Option<Snapshot>> {
    let importer = Path::new(importer);
    let canonical = fs::canonicalize(importer)?;
    let directory = canonical
        .parent()
        .ok_or("Import has no parent directory")?
        .to_path_buf();
    if specifier.starts_with('.') || Path::new(specifier).is_absolute() {
        return snapshot(
            &directory.join(specifier),
            probes_source_suffixes(Path::new(specifier)),
            true,
        );
    }
    let mut parts = specifier.split('/');
    let first = parts.next().ok_or("Empty import")?;
    let package = if first.starts_with('@') {
        format!("{first}/{}", parts.next().ok_or("Invalid scoped package import")?)
    } else {
        first.into()
    };
    let subpath = specifier.strip_prefix(&package).unwrap_or("");
    for directory in directory.ancestors() {
        let root = directory.join("node_modules").join(&package);
        if let Some(text) = read(&root.join("package.json"))? {
            let manifest: Value = serde_json::from_str(&text)?;
            let target = if let Some(exports) = manifest.get("exports") {
                let subpath_exports = exports
                    .as_object()
                    .is_some_and(|entries| entries.keys().any(|key| key.starts_with('.')));
                if !subpath.is_empty() && !subpath_exports {
                    None
                } else {
                    export_target(exports, &format!(".{subpath}"))
                }
            } else if !subpath.is_empty() {
                Some(subpath.trim_start_matches('/').into())
            } else {
                Some("index".into())
            };
            return match target {
                Some(target) => snapshot(&root.join(&target), probes_source_suffixes(Path::new(&target)), false),
                None => Ok(None),
            };
        }
    }
    Ok(None)
}

pub fn compile(service: &mut Service, path: &Path, text: String, td: bool) -> Result<TransformResult> {
    let mut request = Request {
        entry: Snapshot {
            id: identity(path)?,
            revision: "buffer".into(),
            text,
        },
        modules: Vec::new(),
        resolutions: Vec::new(),
        translation: TranslationPolicy::Source,
    };
    for _ in 0..1025 {
        let result = if td {
            service.transform_td(request.clone())
        } else {
            service.transform_tbaf(request.clone())
        };
        let TransformResult::Pending { imports } = result else {
            return Ok(result);
        };
        for import in imports {
            let source = load(&import.importer, &import.specifier)?;
            request.resolutions.push(Resolution {
                importer: import.importer,
                specifier: import.specifier,
                target: source.as_ref().map(|source| source.id.clone()),
            });
            if let Some(source) = source
                && source.id != request.entry.id
                && !request.modules.iter().any(|module| module.id == source.id)
            {
                request.modules.push(source);
            }
        }
    }
    Err("Module graph exceeds 1024 import rounds".into())
}
