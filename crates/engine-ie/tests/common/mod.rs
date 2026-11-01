//! Compiles a mod source written beside a copy of the API module, each in its own directory under Cargo's test
//! temp root, so a fixture imports the API by the relative path a mod uses.

use std::fs;
use std::path::{Path, PathBuf};

use engine_ie::front::{Diagnostic, HostModule, Inputs, compile};
use engine_ie::ir::Program;

fn api_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../core-node/ts")
}

/// The fixture `source` as `mod.ts` in `<temp>/<name>/`, importing the API as `./api/generated.ts`.
pub fn compile_mod(name: &str, source: &str) -> Result<Program, Vec<Diagnostic>> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("engine-front").join(name);
    let written = fs::create_dir_all(dir.join("api"))
        .and_then(|()| {
            ["generated.ts", "addon.ts"]
                .iter()
                .try_for_each(|file| fs::copy(api_dir().join(file), dir.join("api").join(file)).map(|_| ()))
        })
        .and_then(|()| fs::write(dir.join("mod.ts"), source));
    if let Err(e) = written {
        panic!("{}: {e}", dir.display());
    }
    compile(Inputs {
        entry: dir.join("mod.ts"),
        api: dir.join("api/generated.ts"),
        hosts: vec![HostModule {
            path: dir.join("api/addon.ts"),
            prefix: "addon".to_owned(),
        }],
    })
}
