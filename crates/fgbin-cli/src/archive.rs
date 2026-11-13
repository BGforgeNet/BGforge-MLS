//! `fgbin archive list <game> <out.tsv>`: one line per resolvable resource, sorted: resref, type, the winner's
//! origin (`override/<file>` or the KEY's BIF name), whether it can be read, and where it lives (`-`,
//! `file:<path>` or `bif:<path>:<entry>:<tileset>`, paths relative to the game directory).
//!
//! `fgbin archive hash <game> <ext> <out.tsv>`: the sha256 of every readable resource of that type, sorted.
//!
//! Both match the lines `binary/test/tools/namespace-compare.ts` builds from the TypeScript `openGame()`.

use std::{fs, path::Path};

use archive_ie::{Game, Location, Origin, resource_type};
use fs_std::StdFs;
use sha2::{Digest, Sha256};

fn open(dir: &Path) -> Result<Game<StdFs>, String> {
    Game::open(StdFs, dir).map_err(|e| e.to_string())
}

fn relative(game: &Path, path: &Path) -> String {
    path.strip_prefix(game).unwrap_or(path).to_string_lossy().into_owned()
}

fn write_sorted(out: &Path, mut lines: Vec<String>) -> Result<(), String> {
    lines.sort();
    let mut text = lines.join("\n");
    text.push('\n');
    fs::write(out, text).map_err(|e| format!("{}: {e}", out.display()))
}

pub(crate) fn list(dir: &Path, out: &Path) -> Result<(), String> {
    let game = open(dir)?;
    let lines = game
        .list()
        .into_iter()
        .map(|r| {
            let origin = match &r.origin {
                Origin::Override(name) => format!("override/{name}"),
                Origin::Bif(index) => game.key().bifs.get(*index).map(|b| b.name.clone()).unwrap_or_default(),
            };
            let location = match game.locate(&r.resref, r.ty) {
                None => "-".to_owned(),
                Some(Location::File(path)) => format!("file:{}", relative(dir, &path)),
                Some(Location::Bif {
                    archive,
                    entry,
                    tileset,
                }) => format!("bif:{}:{entry}:{tileset}", relative(dir, &archive)),
            };
            format!(
                "{}\t{}\t{origin}\t{}\t{location}",
                r.resref,
                r.ty,
                game.can_read(&r.resref, r.ty)
            )
        })
        .collect();
    write_sorted(out, lines)
}

/// Writes a KEY back in the packed layout, for comparing it with WeiDU's.
pub(crate) fn key_encode(input: &Path, out: &Path) -> Result<(), String> {
    let bytes = fs::read(input).map_err(|e| format!("{}: {e}", input.display()))?;
    let key = archive_ie::key::parse(&bytes).map_err(|e| e.to_string())?;
    fs::write(out, key.encode().map_err(|e| e.to_string())?).map_err(|e| format!("{}: {e}", out.display()))
}

/// Appends each text file's bytes to a TLK in order and writes the result, printing the strrefs.
pub(crate) fn tlk_append(input: &Path, out: &Path, texts: &[String]) -> Result<(), String> {
    let bytes = fs::read(input).map_err(|e| format!("{}: {e}", input.display()))?;
    let mut tlk = formats_ie::tlk::Tlk::parse(bytes).map_err(|e| e.to_string())?;
    for text in texts {
        let content = fs::read(text).map_err(|e| format!("{text}: {e}"))?;
        println!("{text}: strref {}", tlk.append(&content).map_err(|e| e.to_string())?);
    }
    fs::write(out, tlk.bytes()).map_err(|e| format!("{}: {e}", out.display()))
}

pub(crate) fn hash(dir: &Path, ext: &str, out: &Path) -> Result<(), String> {
    let ty = resource_type::type_of(ext).ok_or_else(|| format!("unknown resource extension {ext:?}"))?;
    let game = open(dir)?;
    let mut lines = Vec::new();
    for r in game
        .list()
        .into_iter()
        .filter(|r| r.ty == ty && game.can_read(&r.resref, ty))
    {
        let digest = match game.read(&r.resref, ty) {
            Ok(bytes) => Sha256::digest(&bytes)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect(),
            Err(e) => format!("error: {e}"),
        };
        lines.push(format!("{}\t{digest}", r.resref));
    }
    write_sorted(out, lines)
}
