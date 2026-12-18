use std::{collections::BTreeMap, fs, io, path::Path};

pub(super) type Hash = [u8; 32];

pub(super) fn digest<'a>(files: impl IntoIterator<Item = (&'a String, &'a Hash)>) -> Hash {
    let mut hasher = blake3::Hasher::new();
    for (name, hash) in files {
        hasher.update(name.as_bytes()).update(&[0]).update(hash);
    }
    hasher.finalize().into()
}

pub(super) fn collect(
    root: &Path,
    path: &Path,
    files: &mut BTreeMap<String, Hash>,
) -> io::Result<()> {
    if path.is_dir() {
        for entry in fs::read_dir(path)? {
            collect(root, &entry?.path(), files)?;
        }
    } else {
        let name = path
            .strip_prefix(root)
            .map_err(io::Error::other)?
            .to_str()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "non-UTF-8 input"))?;
        files.insert(name.to_owned(), blake3::hash(&fs::read(path)?).into());
    }
    Ok(())
}
