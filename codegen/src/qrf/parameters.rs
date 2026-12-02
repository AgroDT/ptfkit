use crate::model::Entry;
use anyhow::{Context, Result, ensure};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{BufWriter, Read, Write},
    path::Path,
};
pub(crate) fn prepare(root: &Path, entries: &[Entry]) -> Result<()> {
    let rs = root.join("targets/ptfkit-rs/src/model_data");
    let native = root.join("targets/ptfkit-native/model_data");
    let mut prepared = BTreeSet::new();
    let mut archives = BTreeMap::new();
    for entry in entries {
        for (index, _) in entry
            .spec
            .functions
            .iter()
            .enumerate()
            .filter(|(_, f)| super::enabled(f))
        {
            let model = super::computation::model(entry, index)?;
            let path = entry.path.parent().unwrap().join(&model.artifact);
            let stem = model.name.to_ascii_lowercase();
            let archive = match archives.entry(path.clone()) {
                std::collections::btree_map::Entry::Occupied(slot) => slot.into_mut(),
                std::collections::btree_map::Entry::Vacant(slot) => {
                    slot.insert(zip::ZipArchive::new(
                        fs::File::open(&path)
                            .with_context(|| format!("opening {}", path.display()))?,
                    )?)
                }
            };
            let member = format!("{stem}.npy");
            let mut array_file = archive
                .by_name(&member)
                .with_context(|| format!("reading {member} in {}", path.display()))?;
            let mut bytes = Vec::with_capacity(array_file.size() as usize);
            array_file.read_to_end(&mut bytes)?;
            let array = npyz::NpyFile::new(bytes.as_slice())?;
            ensure!(
                array.shape().len() == 1
                    && array.len() >= (model.trees * model.quantiles.len()) as u64,
                "invalid forest dimensions in {stem}"
            );
            ensure!(
                array.dtype()
                    == npyz::DType::parse(
                        "[('left','<u4'),('right','<u4'),('feature','<u4'),('value','<f8'),('sample','<f8')]"
                    )?,
                "unexpected node dtype in {stem}"
            );
            let length = array.len() as usize;
            let data = array.into_inner();
            ensure!(data.len() == 28 * length, "invalid node width in {stem}");
            fs::create_dir_all(&rs)?;
            fs::create_dir_all(&native)?;
            let binary = rs.join(format!("{stem}.bin"));
            let c_file = native.join(format!("qrf_{stem}.c"));
            fs::write(&binary, data)?;
            prepared.insert(binary);
            prepared.insert(c_file.clone());
            let symbol = crate::neural::parameters::model_symbol(&stem);
            let mut out = BufWriter::new(fs::File::create(c_file)?);
            writeln!(
                out,
                "/* Prepared from {stem}.npy. */\n#ifdef __cplusplus\nextern \"C\"\n#endif\nconst unsigned char ptfkit_qrf_{symbol}[][897] = {{"
            )?;
            // Each C string holds 32 nodes plus its terminating byte in both C and C++.
            for chunk in data.chunks(32 * 28) {
                out.write_all(b"\"")?;
                for b in chunk {
                    write!(out, "\\{b:03o}")?;
                }
                out.write_all(b"\",\n")?;
            }
            out.write_all(b"};\n")?;
            out.flush()?;
        }
    }
    for directory in [rs, native].iter().filter(|d| d.is_dir()) {
        for entry in fs::read_dir(directory)? {
            let path = entry?.path();
            let generated = path.extension().is_some_and(|ext| ext == "bin")
                || path.extension().is_some_and(|ext| ext == "c")
                    && path
                        .file_name()
                        .unwrap()
                        .to_string_lossy()
                        .starts_with("qrf_");
            if generated && !prepared.contains(&path) {
                fs::remove_file(path)?;
            }
        }
    }
    Ok(())
}
