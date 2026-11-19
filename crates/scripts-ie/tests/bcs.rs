//! The compiled-script codec and table-driven decompiler also work without BAF source compilation.

use scripts_ie::bcs::{self, Engine, Symbols};

const SCRIPT: &[u8] = b"SC\nCR\nCO\nTR\n16384 0 1 0 0 \"\" \"\" OB\n0 0 0 0 0 0 0 0 0 0 0 0 \"\"OB\nTR\nCO\nRS\nRE\n100AC\n30OB\n0 0 0 0 0 0 0 0 0 0 0 0 \"\"OB\nOB\n0 0 0 0 0 0 0 0 0 0 0 0 \"\"OB\nOB\n0 0 0 0 0 0 0 0 0 0 0 0 \"\"OB\n7 0 0 0 0\"GLOBALexample\" \"\" AC\nRE\nRS\nCR\nSC\n";

fn symbols() -> Symbols {
    Symbols::from_tables([
        ("TRIGGER".into(), b"0x4000 True()\n".to_vec()),
        ("ACTION".into(), b"30 SetGlobal(S:Name*,S:Area*,I:Value*)\n".to_vec()),
    ])
}

#[test]
fn compiled_script_read_write_and_decompile() -> Result<(), String> {
    let script = bcs::read(SCRIPT)?;
    assert_eq!(script.blocks.len(), 1);
    let block = &script.blocks[0];
    assert_eq!(block.triggers[0].ints, [16384.0, 0.0, 1.0, 0.0, 0.0]);
    assert_eq!(block.responses[0].actions[0].strings[0], b"GLOBALexample");
    assert_eq!(bcs::write(&script), SCRIPT);
    assert_eq!(
        bcs::decompile(&script, &symbols(), Engine::Bg),
        "IF\n  !True()\nTHEN\n  RESPONSE #100\n    SetGlobal(\"example\",\"GLOBAL\",7)\nEND\n"
    );
    Ok(())
}

#[cfg(feature = "baf")]
#[test]
fn source_compilation_matches_the_compiled_record() -> Result<(), String> {
    let mut compiler = bcs::BafCompiler::new(symbols(), Engine::Bg);
    assert_eq!(
        compiler.compile(b"IF !True() THEN RESPONSE #100 SetGlobal(\"example\",\"GLOBAL\",7) END")?,
        SCRIPT
    );
    Ok(())
}
