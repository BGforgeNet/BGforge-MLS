//! What an embedded engine loads: the mod's TypeScript modules with their types stripped, the native modules as
//! JavaScript forwarding to the binding's global host object (`globalThis.__fg`), a prelude for the few Node globals
//! the API and the mods use, and the bootstrap that builds `Game` and calls the mod.

use std::fmt::Write as _;
use std::path::{Component, Path, PathBuf};

use oxc_allocator::Allocator;
use oxc_codegen::Codegen;
use oxc_parser::Parser;
use oxc_semantic::SemanticBuilder;
use oxc_span::SourceType;
use oxc_transformer::{TransformOptions, Transformer};

use crate::ops::{OPS, Owner, Result};

/// The name of the bootstrap module, which no file path can take.
pub const BOOTSTRAP: &str = "<bootstrap>";

/// The globals the binding's host object backs: `Buffer.from(text, "utf8")`, `performance.now()` and `console`.
pub const PRELUDE: &str = r#"
globalThis.Buffer = {
    from(text, encoding) {
        if (encoding !== "utf8") throw new Error(`Buffer.from: only utf8 is provided, not ${encoding}`);
        return globalThis.__fg.utf8(text);
    },
};
globalThis.performance = { now: () => globalThis.__fg.now() };
globalThis.console = {
    error: (...parts) => globalThis.__fg.eprint(parts.map(String).join(" ")),
    log: (...parts) => globalThis.__fg.eprint(parts.map(String).join(" ")),
};
"#;

/// Strips a TypeScript module's types; the module syntax and everything else stay as written.
///
/// # Errors
/// A parse error, rendered with its position.
pub fn transpile(path: &Path, source: &str) -> Result<String> {
    let allocator = Allocator::default();
    let source_type = SourceType::from_path(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let parsed = Parser::new(&allocator, source, source_type).parse();
    if let Some(first) = parsed.diagnostics.first() {
        return Err(format!(
            "{}: {}",
            path.display(),
            first.clone().with_source_code(source.to_owned())
        ));
    }
    let mut program = parsed.program;
    let scoping = SemanticBuilder::new().build(&program).semantic.into_scoping();
    let transformed =
        Transformer::new(&allocator, path, &TransformOptions::default()).build_with_scoping(scoping, &mut program);
    if let Some(first) = transformed.diagnostics.first() {
        return Err(format!(
            "{}: {}",
            path.display(),
            first.clone().with_source_code(source.to_owned())
        ));
    }
    Ok(Codegen::new().build(&program).code)
}

/// `a/b/../c` as `a/c`, without touching the file system.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            Component::Prefix(_) | Component::RootDir | Component::Normal(_) => out.push(part),
        }
    }
    out
}

/// The modules of one mod: its entry, the repository it sits in, and the native modules by path.
#[derive(Debug)]
pub struct Modules {
    entry: PathBuf,
    /// The repository the mod sits in.
    pub root: PathBuf,
    api: PathBuf,
    natives: Vec<(PathBuf, String)>,
}

impl Modules {
    /// The modules a mod at `entry` loads, against the repository that holds it.
    ///
    /// # Errors
    /// The entry does not exist, or no enclosing directory holds the generated API.
    pub fn new(entry: &Path) -> Result<Self> {
        let entry = entry.canonicalize().map_err(|e| format!("{}: {e}", entry.display()))?;
        let root = entry
            .ancestors()
            .find(|dir| dir.join("crates/core-node/ts/generated.ts").is_file())
            .ok_or_else(|| {
                format!(
                    "{}: no enclosing directory holds crates/core-node/ts/generated.ts",
                    entry.display()
                )
            })?
            .to_path_buf();
        let mut natives = vec![(
            root.join("crates/core-node/ts/addon.ts"),
            "export function loadAddon() {\n    throw new Error(\"the installer builds Game over its own core\");\n}\n"
                .to_owned(),
        )];
        for module in ["weidu-regex", "weidu-text", "weidu-game"] {
            let mut js = String::from("const host = globalThis.__fg;\n");
            for (owner, name, _) in OPS {
                if *owner == Owner::Module(module) {
                    // Writing to a String cannot fail.
                    let _ = writeln!(js, "export function {name}(...args) {{ return host.{name}(...args); }}");
                }
            }
            natives.push((root.join(format!("mods/lib/{module}.ts")), js));
        }
        Ok(Self {
            api: root.join("crates/core-node/ts/generated.ts"),
            entry,
            root,
            natives,
        })
    }

    /// The module name `specifier` names from the module `base`: an absolute, normalized path.
    ///
    /// # Errors
    /// A bare specifier (a package or `node:` module): the installer has none.
    pub fn resolve(&self, base: &str, specifier: &str) -> Result<String> {
        if specifier.starts_with('/') {
            return Ok(normalize(Path::new(specifier)).to_string_lossy().into_owned());
        }
        if !specifier.starts_with("./") && !specifier.starts_with("../") {
            return Err(format!(
                "{base}: imports {specifier}, which is not a module of the mod or the API"
            ));
        }
        let dir = Path::new(base).parent().unwrap_or_else(|| Path::new("/"));
        Ok(normalize(&dir.join(specifier)).to_string_lossy().into_owned())
    }

    /// The JavaScript of module `name`.
    ///
    /// # Errors
    /// The file cannot be read or does not parse.
    pub fn source(&self, name: &str) -> Result<String> {
        if name == BOOTSTRAP {
            return Ok(self.bootstrap());
        }
        let path = Path::new(name);
        if let Some((_, js)) = self.natives.iter().find(|(p, _)| p == path) {
            return Ok(js.clone());
        }
        let text = std::fs::read_to_string(path).map_err(|e| format!("{name}: {e}"))?;
        transpile(path, &text)
    }

    /// Imports the mod and the API (loading and transpiling every module they reach) and keeps the mod's `main` and
    /// the API's `Game` for [`RUN`].
    fn bootstrap(&self) -> String {
        format!(
            "import main from {entry:?};\nimport {{ Game }} from {api:?};\n\
             globalThis.__fgMain = main;\nglobalThis.__fgGame = Game;\n",
            entry = self.entry.to_string_lossy(),
            api = self.api.to_string_lossy(),
        )
    }
}

/// After the bootstrap: builds `Game` over the native core, calls the mod and leaves its report as JSON in
/// `globalThis.__fgReport`.
pub const RUN: &str = "
const fg = globalThis.__fg;
const vars = new Map(Object.entries(JSON.parse(fg.varsJson)));
globalThis.__fgReport = JSON.stringify(globalThis.__fgMain(new globalThis.__fgGame(fg.core), vars, fg.host));
";
