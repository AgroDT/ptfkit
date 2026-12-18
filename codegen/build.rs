use std::{collections::BTreeMap, io, path::Path};

#[path = "src/cache/hash.rs"]
mod hash;

fn main() -> io::Result<()> {
    let mut files = BTreeMap::new();
    for path in ["build.rs", "Cargo.toml", "Cargo.lock", "src"] {
        println!("cargo::rerun-if-changed={path}");
        hash::collect(Path::new(""), Path::new(path), &mut files)?;
    }
    let digest = blake3::Hash::from(hash::digest(&files));
    println!("cargo::rustc-env=PTFKIT_CODEGEN_HASH={digest}");
    Ok(())
}
