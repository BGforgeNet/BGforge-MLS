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

/// The API a mod imports as `@bgforge/ie`, built into the installer.
const API: &str = include_str!("../../core-node/ts/generated.ts");
/// Where built-in modules live in the module namespace: no file path a mod can name starts with it.
const BUILT_IN: &str = "/@bgforge/ie/";
/// The bare names a mod imports, with the built-in module each one is.
const NAMES: &[(&str, &str)] = &[
    ("@bgforge/ie", "/@bgforge/ie/index.ts"),
    ("@bgforge/ie/weidu-regex", "/@bgforge/ie/weidu-regex.ts"),
    ("@bgforge/ie/weidu-text", "/@bgforge/ie/weidu-text.ts"),
    ("@bgforge/ie/weidu-game", "/@bgforge/ie/weidu-game.ts"),
    // Types only (`ModHost`, `ModReport`): an `import type` is erased, so nothing loads these.
    ("@bgforge/ie/host", "/@bgforge/ie/host.ts"),
    ("@bgforge/ie/run", "/@bgforge/ie/run.ts"),
];
/// The files of this repository that are the built-in modules, for the mods that import the API by its path here.
const REPOSITORY_FILES: &[(&str, &str)] = &[
    ("crates/core-node/ts/generated.ts", "/@bgforge/ie/index.ts"),
    ("crates/core-node/ts/addon.ts", "/@bgforge/ie/addon.ts"),
    ("mods/lib/weidu-regex.ts", "/@bgforge/ie/weidu-regex.ts"),
    ("mods/lib/weidu-text.ts", "/@bgforge/ie/weidu-text.ts"),
    ("mods/lib/weidu-game.ts", "/@bgforge/ie/weidu-game.ts"),
];

/// The JavaScript of a native module: each function the host exports under `module`, forwarding to the host object.
fn native_module(module: &str) -> String {
    let mut js = String::from("const host = globalThis.__fg;\n");
    for (owner, name, _) in OPS {
        if let Owner::Module(m) = owner
            && *m == module
        {
            // Writing to a String cannot fail.
            let _ = writeln!(js, "export function {name}(...args) {{ return host.{name}(...args); }}");
        }
    }
    js
}

/// The modules of one mod: its entry, and the repository it sits in when it is one of this repository's mods.
#[derive(Debug)]
pub struct Modules {
    entry: PathBuf,
    /// This repository, when the mod sits in it.
    pub root: Option<PathBuf>,
}

impl Modules {
    /// The modules a mod at `entry` loads.
    ///
    /// # Errors
    /// The entry does not exist.
    pub fn new(entry: &Path) -> Result<Self> {
        let entry = entry.canonicalize().map_err(|e| format!("{}: {e}", entry.display()))?;
        let root = entry
            .ancestors()
            .find(|dir| dir.join("crates/core-node/ts/generated.ts").is_file())
            .map(Path::to_path_buf);
        Ok(Self { entry, root })
    }

    /// The module name `specifier` names from the module `base`: a built-in module, or an absolute, normalized path.
    ///
    /// # Errors
    /// A bare specifier the installer has no module for (a package, a `node:` module).
    pub fn resolve(&self, base: &str, specifier: &str) -> Result<String> {
        if let Some((_, built_in)) = NAMES.iter().find(|(name, _)| *name == specifier) {
            return Ok((*built_in).to_owned());
        }
        let path = if specifier.starts_with('/') {
            normalize(Path::new(specifier))
        } else if specifier.starts_with("./") || specifier.starts_with("../") {
            normalize(
                &Path::new(base)
                    .parent()
                    .unwrap_or_else(|| Path::new("/"))
                    .join(specifier),
            )
        } else {
            return Err(format!(
                "{base}: imports {specifier}, which is neither a module of the mod nor one of the installer's"
            ));
        };
        if let Some(root) = &self.root
            && let Some((_, built_in)) = REPOSITORY_FILES.iter().find(|(file, _)| root.join(file) == path)
        {
            return Ok((*built_in).to_owned());
        }
        Ok(path.to_string_lossy().into_owned())
    }

    /// The JavaScript of module `name`.
    ///
    /// # Errors
    /// The file cannot be read or does not parse, or a type-only module is loaded.
    pub fn source(&self, name: &str) -> Result<String> {
        if name == BOOTSTRAP {
            return Ok(self.bootstrap());
        }
        if let Some(built_in) = name.strip_prefix(BUILT_IN) {
            return match built_in {
                "index.ts" => transpile(Path::new("generated.ts"), API),
                "addon.ts" => Ok("export function loadAddon() {\n    \
                                  throw new Error(\"the installer builds Game over its own core\");\n}\n"
                    .to_owned()),
                "weidu-regex.ts" | "weidu-text.ts" | "weidu-game.ts" => {
                    Ok(native_module(built_in.trim_end_matches(".ts")))
                }
                other => Err(format!(
                    "@bgforge/ie/{}: holds types only; import it with `import type`",
                    other.trim_end_matches(".ts")
                )),
            };
        }
        let path = Path::new(name);
        let text = std::fs::read_to_string(path).map_err(|e| format!("{name}: {e}"))?;
        transpile(path, &text)
    }

    /// Imports the mod and the API (loading and transpiling every module they reach) and keeps the mod's `main` and
    /// the API's `Game` for [`RUN`].
    fn bootstrap(&self) -> String {
        format!(
            "import main from {entry:?};\nimport {{ Game }} from \"@bgforge/ie\";\n\
             globalThis.__fgMain = main;\nglobalThis.__fgGame = Game;\n",
            entry = self.entry.to_string_lossy(),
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
