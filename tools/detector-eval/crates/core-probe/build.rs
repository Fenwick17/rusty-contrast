//! Copies the source of `contrasty-core` without its unit tests and adds one line to two of
//! the copies, so that a probe can read what the core keeps private. The core
//! itself is not changed (`docs/SURE-VERDICT-COUNT.md`).

use std::path::{Path, PathBuf};
use std::{env, fs, io};

const PROBES: [(&str, &str); 2] = [
    ("text_finder.rs", "finder_probe.rs"),
    ("flat.rs", "flat_probe.rs"),
];

fn main() -> io::Result<()> {
    let here = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("set by cargo"));
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("set by cargo"));
    let core = here.join("../../../../crates/contrasty-core/src");
    println!("cargo:rerun-if-changed={}", core.display());
    println!("cargo:rerun-if-changed=build.rs");
    for file in fs::read_dir(&core)? {
        let path = file?.path();
        let name = path.file_name().expect("a file").to_string_lossy();
        let mut source = fs::read_to_string(&path)?;
        // The unit tests are the last thing in a file. They run in the root workspace.
        if let Some(tests) = source.find("\n#[cfg(test)]\nmod tests {") {
            source.truncate(tests + 1);
        }
        if name == "lib.rs" {
            source = with_full_paths(&source, &out);
        }
        for (_, probe) in PROBES.iter().filter(|(to, _)| *to == name) {
            let probe = here.join("src").join(probe);
            source += &format!("\n#[path = {:?}]\npub mod probe;\n", probe);
        }
        fs::write(out.join(&*name), source)?;
    }
    Ok(())
}

/// `lib.rs` is included, so its own comments go and its modules need a path.
fn with_full_paths(source: &str, out: &Path) -> String {
    let source = source.replace("#[cfg(test)]\nmod test_letters;\n", "");
    let mut lines = String::new();
    for line in source.lines().filter(|line| !line.starts_with("//!")) {
        let module = (line.trim_start_matches("pub "))
            .strip_prefix("mod ")
            .and_then(|rest| rest.strip_suffix(';'));
        if let Some(name) = module {
            lines += &format!("#[path = {:?}]\n", out.join(format!("{name}.rs")));
        }
        lines += line;
        lines.push('\n');
    }
    lines
}
