use super::*;
use crate::test_support;

fn fixture() -> PathBuf {
    let root = test_support::fixture_root("incremental")
        .canonicalize()
        .unwrap();
    test_support::copy_shared_definition_fixture(&root);
    test_support::write_cases(
        &root,
        "example2026",
        include_str!("../fixtures/verification/source.yaml"),
    );
    fs::write(
        root.join("specs/functions/example2026.yaml"),
        include_str!("../fixtures/source.yaml"),
    )
    .unwrap();
    fs::create_dir_all(root.join("targets/ptfkit-py")).unwrap();
    let project_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for path in [".clang-format", "ruff.toml", "targets/ptfkit-py/ruff.toml"] {
        fs::copy(project_dir.join(path), root.join(path)).unwrap();
    }
    root
}

#[test]
fn full_generation_and_check_preserve_unchanged_files() -> Result<()> {
    let root = fixture();
    let cache = root.join("cache.redb");
    generate(&root, false, &cache)?;
    let module = root.join("targets/ptfkit-rs/src/example2026.rs");
    let original = fs::read(&module)?;
    fs::File::options()
        .write(true)
        .open(&module)?
        .set_modified(std::time::UNIX_EPOCH)?;
    let timestamp = module.metadata()?.modified()?;

    let report = generate(&root, true, &cache)?;
    assert_eq!(report.specifications.rebuilt, 3);
    assert_eq!(report.files.written, 0);
    assert_eq!(module.metadata()?.modified()?, timestamp);

    targets::check_generated(&root, crate::load_validated_all(&root)?)?;
    assert_eq!(module.metadata()?.modified()?, timestamp);

    fs::write(&module, [original.as_slice(), b"// drift\n"].concat())?;
    let error = targets::check_generated(&root, crate::load_validated_all(&root)?).unwrap_err();
    let drift = error
        .downcast_ref::<output::error::GeneratedDrift>()
        .unwrap();
    assert_eq!(drift.modified, [module.strip_prefix(&root)?]);
    assert_eq!(fs::read(&module)?, original);
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn incremental_generation_tracks_consumers_and_restores_old_snapshots() -> Result<()> {
    let root = fixture();
    let db = Database::create(root.join("cache.redb"))?;
    let generate = |force| generate_with(&root, &db, &Inputs::read(&root)?, force);
    assert_eq!(generate(false)?.specifications.rebuilt, 3);
    let module = root.join("targets/ptfkit-rs/src/example2026.rs");
    let index = root.join("targets/ptfkit-rs/src/lib.rs");
    let original = fs::read(&module)?;
    let timestamp = module.metadata()?.modified()?;
    let report = generate(false)?;
    assert_eq!(report.specifications.rebuilt, 0);
    assert_eq!(report.files.written, 0);
    assert_eq!(module.metadata()?.modified()?, timestamp);
    fs::remove_file(&module)?;
    fs::write(&index, "drift")?;
    let report = generate(false)?;
    assert_eq!(report.specifications.rebuilt, 0);
    assert_eq!(report.files.written, 2);
    assert_eq!(fs::read(&module)?, original);
    assert!(fs::read_to_string(&index)?.contains("pub mod example2026;"));

    let definition = root.join("specs/definitions/soil.yaml");
    fs::write(
        &definition,
        fs::read_to_string(&definition)?.replace("Shared category.", "New category."),
    )?;
    assert_eq!(generate(false)?.specifications.rebuilt, 2);
    assert!(
        fs::read_to_string(root.join("targets/ptfkit-rs/src/soil.rs"))?.contains("New category.")
    );
    let before = output::snapshot_generated(&root)?;
    assert_eq!(generate(true)?.specifications.rebuilt, 3);
    output::assert_unchanged(&root, before)?;

    let spec = root.join("specs/functions/example2026.yaml");
    let yaml = fs::read_to_string(&spec)?;
    fs::write(
        &spec,
        yaml.replace("Synthetic rendering example.", "Edited summary."),
    )?;
    assert_eq!(generate(false)?.specifications.rebuilt, 1);
    assert!(
        fs::read_to_string(root.join("docs/src/ptf-catalog/sources/index.md"))?
            .contains("Edited summary.")
    );
    let before = output::snapshot_generated(&root)?;
    assert_eq!(generate(true)?.specifications.rebuilt, 3);
    output::assert_unchanged(&root, before)?;

    fs::remove_file(&spec)?;
    assert_eq!(generate(false)?.specifications.rebuilt, 0);
    assert!(!module.exists());
    assert!(!fs::read_to_string(&index)?.contains("pub mod example2026;"));
    fs::write(&spec, &yaml)?;
    assert_eq!(generate(false)?.specifications.rebuilt, 0);
    assert_eq!(fs::read(&module)?, original);

    let invalid = yaml.replace("calc_ptf_example_scalar", "calc_ptf_first2026");
    fs::write(&spec, invalid)?;
    test_support::write_cases(
        &root,
        "example2026",
        &include_str!("../fixtures/verification/source.yaml")
            .replace("calc_ptf_example_scalar", "calc_ptf_first2026"),
    );
    let error = generate(false).unwrap_err();
    assert!(
        error.to_string().contains("duplicate function"),
        "{error:#}"
    );
    assert_eq!(fs::read(&module)?, original);
    drop(db);
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn trimming_keeps_latest_snapshot_and_shared_blobs_even_above_budget() -> Result<()> {
    let root = fixture();
    let db = Database::create(root.join("cache.redb"))?;
    let first = Inputs::read(&root)?;
    generate_with(&root, &db, &first, false)?;
    let removed = root.join("targets/ptfkit-rs/src/example2026.rs");
    let obsolete: Hash = blake3::hash(&fs::read(&removed)?).into();
    fs::remove_file(root.join("specs/functions/example2026.yaml"))?;
    let latest = Inputs::read(&root)?;
    generate_with(&root, &db, &latest, false)?;
    let tx = db.begin_write()?;
    assert!(tx.open_table(BLOBS)?.get(obsolete)?.is_some());
    trim(&tx, 1, 1)?;
    assert!(tx.open_table(BLOBS)?.get(obsolete)?.is_none());
    assert!(tx.open_table(SNAPSHOTS)?.get(first.state)?.is_none());
    assert_eq!(tx.open_table(SOURCES)?.len()?, 2);
    tx.commit()?;
    let shared = root.join("targets/ptfkit-rs/src/first2026.rs");
    let expected = fs::read(&shared)?;
    fs::remove_file(&shared)?;
    let report = generate_with(&root, &db, &latest, false)?;
    assert_eq!(report.specifications.rebuilt, 0);
    assert_eq!(report.files.written, 1);
    assert_eq!(fs::read(&shared)?, expected);
    drop(db);
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn adding_a_qrf_collection_rebuilds_the_registry_and_tracks_external_cases() -> Result<()> {
    let root = fixture();
    let db = Database::create(root.join("cache.redb"))?;
    let generate = || generate_with(&root, &db, &Inputs::read(&root)?, false);
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/fixtures/qrf");
    fs::create_dir_all(root.join("specs/verification"))?;
    let add = |slug: &str| -> Result<()> {
        let file = format!("{slug}.yaml");
        fs::copy(
            fixtures.join(&file),
            root.join("specs/functions").join(&file),
        )?;
        fs::copy(
            fixtures.join("verification").join(&file),
            root.join("specs/verification").join(&file),
        )?;
        Ok(())
    };
    add("beta2026")?;
    generate()?;
    add("alpha2026")?;
    assert_eq!(generate()?.specifications.rebuilt, 2);
    let registry = fs::read_to_string(root.join("targets/ptfkit-rs/src/detail/qrf.rs"))?;
    assert!(registry.contains("QRF_ALPHA2026") && registry.contains("QRF_BETA2026"));
    let before = output::snapshot_generated(&root)?;
    assert_eq!(
        generate_with(&root, &db, &Inputs::read(&root)?, true)?
            .specifications
            .rebuilt,
        5
    );
    output::assert_unchanged(&root, before)?;
    fs::write(root.join("specs/verification/beta2026.yaml"), "not: [valid")?;
    let error = generate().unwrap_err();
    assert!(format!("{error:#}").contains("beta2026.yaml"));
    drop(db);
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn failed_formatting_preserves_the_tree_and_does_not_publish_a_snapshot() -> Result<()> {
    let root = fixture();
    let db = Database::create(root.join("cache.redb"))?;
    let original = Inputs::read(&root)?;
    generate_with(&root, &db, &original, false)?;
    let module = root.join("targets/ptfkit-rs/src/example2026.rs");
    let expected = fs::read(&module)?;
    let spec = root.join("specs/functions/example2026.yaml");
    let yaml = fs::read_to_string(&spec)?;
    fs::write(
        &spec,
        yaml.replace("Synthetic rendering example.", "Changed publication."),
    )?;
    let config = root.join("targets/ptfkit-py/ruff.toml");
    let valid = fs::read(&config)?;
    fs::write(&config, "line-length = 'invalid'")?;

    let failed = Inputs::read(&root)?;
    let error = generate_with(&root, &db, &failed, false).unwrap_err();
    assert_eq!(
        error
            .downcast_ref::<output::error::FormatterFailure>()
            .unwrap()
            .program,
        "ruff"
    );
    assert_eq!(fs::read(&module)?, expected);
    assert!(
        db.begin_read()?
            .open_table(SNAPSHOTS)?
            .get(failed.state)?
            .is_none()
    );

    fs::write(&config, valid)?;
    fs::write(&spec, yaml)?;
    let report = generate_with(&root, &db, &Inputs::read(&root)?, false)?;
    assert_eq!(report.specifications.rebuilt, 0);
    assert_eq!(report.files.written, 0);
    assert_eq!(fs::read(&module)?, expected);
    drop(db);
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn clear_respects_redb_locks_and_can_remove_a_corrupt_database() -> Result<()> {
    let root = test_support::fixture_root("cache-clear");
    let path = root.join("cache.redb");
    let clear = || Command::Clear.run(path.clone());
    let db = Database::create(&path)?;
    let error = clear().unwrap_err();
    assert!(
        error.to_string().contains("codegen cache is busy"),
        "{error:#}"
    );
    assert!(path.is_file());
    drop(db);

    fs::write(&path, b"invalid database")?;
    clear()?;
    assert!(!path.exists());
    clear()?;
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn formatter_configuration_changes_invalidate_formatted_outputs() -> Result<()> {
    let root = fixture();
    let db = Database::create(root.join("cache.redb"))?;
    let generate = |force| generate_with(&root, &db, &Inputs::read(&root)?, force);
    generate(false)?;
    for (config, settings, output) in [
        (
            "targets/ptfkit-rs/rustfmt.toml",
            "max_width = 45",
            "targets/ptfkit-rs/src/example2026.rs",
        ),
        (
            "targets/ptfkit-native/include/ptfkit/.clang-format",
            "IndentWidth: 8",
            "targets/ptfkit-native/include/ptfkit/example2026.h",
        ),
    ] {
        let path = root.join(output);
        let original = fs::read(&path)?;
        fs::write(root.join(config), settings)?;
        generate(false)?;
        let incremental = fs::read(&path)?;
        assert!(incremental != original, "{config} did not affect {output}");
        generate(true)?;
        assert_eq!(fs::read(&path)?, incremental, "{output}");
        fs::remove_file(root.join(config))?;
        generate(false)?;
        assert_eq!(fs::read(&path)?, original, "{output}");
    }
    drop(db);
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn info_reports_empty_after_first_generation_fails_validation() -> Result<()> {
    let root = fixture();
    let path = root.join("cache.redb");
    let source = root.join("specs/functions/example2026.yaml");
    fs::write(&source, "invalid: [")?;
    let error = generate(&root, false, &path).unwrap_err();
    assert!(format!("{error:#}").contains("example2026.yaml"));
    assert!(path.is_file());
    assert!(matches!(
        Command::Info.run(path.clone())?,
        Report::Empty { .. }
    ));
    fs::remove_file(source)?;
    generate(&root, false, &path)?;
    assert!(matches!(
        Command::Info.run(path)?,
        Report::Exists { snapshots: 1, .. }
    ));
    fs::remove_dir_all(root)?;
    Ok(())
}
