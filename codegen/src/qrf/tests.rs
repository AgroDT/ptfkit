use super::*;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn fixture() -> PathBuf {
    let root = crate::test_support::fixture_root("qrf-program");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/fixtures/qrf");
    let models = root.join("specs/models/controlled");
    fs::create_dir_all(&models).unwrap();
    for name in ["collection.json", "scalar.ptfq", "controlled.ptfq"] {
        fs::copy(source.join(name), models.join(name)).unwrap();
    }
    for name in ["scalar2026.yaml", "controlled2026.yaml"] {
        fs::copy(source.join(name), root.join("specs/functions").join(name)).unwrap();
    }
    fs::create_dir_all(root.join("targets/ptfkit-py")).unwrap();
    fs::write(root.join("ruff.toml"), include_str!("../../../ruff.toml")).unwrap();
    fs::write(
        root.join("targets/ptfkit-py/ruff.toml"),
        include_str!("../../../targets/ptfkit-py/ruff.toml"),
    )
    .unwrap();
    root
}

fn run(command: &mut Command) -> String {
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn normal_pipeline_executes_specified_composition_through_all_four_public_apis() {
    let root = fixture();
    let loaded = crate::load_validated_all(&root).unwrap();
    assert!(
        loaded
            .entries
            .iter()
            .all(|e| !crate::neural::public::has_model(e))
    );
    let compiled = crate::compile::functions(loaded.entries.clone()).unwrap();
    assert_eq!(
        compiled.len(),
        2,
        "QRF functions must remain in normal compilation"
    );
    crate::targets::run(&root, loaded).unwrap();
    let library = fs::read_to_string(root.join("targets/ptfkit-rs/src/lib.rs")).unwrap();
    assert!(library.contains("pub mod controlled2026;"));
    assert!(!library.contains("dense_models"));
    let include = root.join("targets/ptfkit-native/include");
    let source = root.join("targets/ptfkit-rs/src");
    let mut c = String::from(
        "#include <ptfkit/ptfkit.h>\n#include <assert.h>\nint main(int argc,char **argv){(void)argc;\n",
    );
    let mut rust = format!(
        "#[path={:?}]mod models;\n#[path={:?}]mod controlled2026;\n#[path={:?}]mod scalar2026;\nfn main(){{let args=std::env::args().collect::<Vec<_>>();\n",
        source.join("models.rs"),
        source.join("controlled2026.rs"),
        source.join("scalar2026.rs")
    );
    let mut cpp = String::from(
        "#include <cstdio>\nimport ptfkit.models;\nint main(int argc,char **argv){(void)argc;\n",
    );
    let mut expected = Vec::new();
    for (i, function) in compiled.iter().enumerate() {
        let spec = &function.entry.spec.functions[function.function_index];
        let model = spec
            .implementation
            .as_ref()
            .unwrap()
            .qrf_model
            .as_ref()
            .unwrap();
        let case = &function.verification_cases[0];
        let args = case
            .inputs
            .iter()
            .map(|v| match v {
                crate::model::CompiledInput::Number(v) => format!("{v:?}"),
                _ => unreachable!(),
            })
            .collect::<Vec<_>>()
            .join(",");
        let name = &function.core.name;
        let result = spec.result_class().unwrap();
        let c_type = format!(
            "ptfkit_{}",
            convert_case::Casing::to_case(&result, convert_case::Case::Snake)
        );
        c.push_str(&format!("ptfkit_euptf2_model *model{i}=NULL;assert(ptfkit_euptf2_load({:?},argv[{}],&model{i})==PTFKIT_MODEL_OK);{c_type} result{i};assert({name}(model{i},{args},&result{i})==PTFKIT_MODEL_OK);\n",model.name,i+1));
        rust.push_str(&format!("let model{i}=models::Euptf2Model::load({:?},&args[{}]).unwrap();let result{i}=model{i}.{name}({args}).unwrap();\n",model.name,i+1));
        cpp.push_str(&format!("auto model{i}=ptfkit::Euptf2Model::load({:?},argv[{}]);auto result{i}=model{i}.{name}({args});\n",model.name,i+1));
        for field in spec.outputs.fields() {
            c.push_str(&format!("printf(\"%.17g\\n\",result{i}.{});\n", field.name));
            rust.push_str(&format!(
                "println!(\"{{:.17}}\",result{i}.{});\n",
                field.name
            ));
            cpp.push_str(&format!(
                "std::printf(\"%.17g\\n\",result{i}.{});\n",
                field.name
            ));
        }
        expected.extend(&case.expected);
        if model.name == "controlled" {
            c.push_str(&format!("const double inputs{i}[]={{0,29}},p{i}[]={{.95,.05,.5}};double means{i}[4],q{i}[9];assert(ptfkit_euptf2_predict(model{i},inputs{i},2,p{i},3,means{i},4,q{i},9)==PTFKIT_MODEL_OK);for(size_t j=0;j<3;++j)printf(\"%.17g\\n\",q{i}[j]);\n"));
            rust.push_str(&format!("let custom=model{i}.predict_quantiles(&[0.,29.],&[0.95,0.05,0.5]).unwrap();for value in &custom.quantiles[0]{{println!(\"{{:.17}}\",value);}}\n"));
            cpp.push_str(&format!("double inputs{i}[]={{0,29}},p{i}[]={{.95,.05,.5}};auto custom{i}=model{i}.predict(inputs{i},p{i});for(double value:custom{i}.quantiles[0])std::printf(\"%.17g\\n\",value);\n"));
            // Samples .2/.8 interpolate to .77/.23/.5 in requested order, then 10^q+1.
            expected.extend([6.88843655355589, 2.6982436524617444, 4.162_277_660_168_379]);
        }
        c.push_str(&format!("ptfkit_euptf2_free(model{i});\n"));
    }
    c.push_str("return 0;}\n");
    rust.push_str("}\n");
    cpp.push_str("}\n");
    let model_paths = compiled
        .iter()
        .map(|f| {
            root.join("specs/models/controlled").join(format!(
                "{}.ptfq",
                f.entry.spec.functions[f.function_index]
                    .implementation
                    .as_ref()
                    .unwrap()
                    .qrf_model
                    .as_ref()
                    .unwrap()
                    .name
            ))
        })
        .collect::<Vec<_>>();
    for is_rust in [false, true] {
        let name = if is_rust {
            "rust_consumer"
        } else {
            "c_consumer"
        };
        let path = root.join(format!("{name}.{}", if is_rust { "rs" } else { "c" }));
        fs::write(&path, if is_rust { &rust } else { &c }).unwrap();
        let exe = root.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        let mut command = if is_rust {
            let deps = std::env::current_exe()
                .unwrap()
                .parent()
                .unwrap()
                .to_owned();
            let sha = fs::read_dir(&deps)
                .unwrap()
                .map(|e| e.unwrap().path())
                .find(|p| {
                    p.file_name()
                        .unwrap()
                        .to_string_lossy()
                        .starts_with("libsha2-")
                        && p.extension().is_some_and(|s| s == "rlib")
                })
                .unwrap();
            let mut command = Command::new("rustc");
            command
                .args(["--edition", "2024", "-L"])
                .arg(format!("dependency={}", deps.display()))
                .arg("--extern")
                .arg(format!("sha2={}", sha.display()));
            command
        } else {
            let mut command = Command::new(std::env::var("CC").unwrap_or_else(|_| "clang".into()));
            command.args(["-std=c11", "-I"]).arg(&include);
            command
        };
        if is_rust {
            check_generated_rust_tests(&root, &command);
        }
        command.arg(&path).arg("-o").arg(&exe);
        if !is_rust && !cfg!(windows) {
            command.arg("-lm");
        }
        run(&mut command);
        let actual = run(Command::new(exe).args(&model_paths))
            .split_whitespace()
            .map(|v| v.parse::<f64>().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(actual.len(), expected.len());
        for (i, (a, e)) in actual.iter().zip(&expected).enumerate() {
            assert!((a - e).abs() < 1e-12, "{name} result {i}: {a} != {e}");
        }
    }
    let pcm = root.join("models.pcm");
    let object = root.join("models.o");
    let module = root.join("targets/ptfkit-native/cpp/models.cppm");
    run(Command::new("clang")
        .arg("--driver-mode=g++")
        .args(["-std=c++23", "--precompile", "-I"])
        .arg(&include)
        .arg(&module)
        .arg("-o")
        .arg(&pcm));
    run(Command::new("clang")
        .arg("--driver-mode=g++")
        .args(["-std=c++23", "-c"])
        .arg(&pcm)
        .arg("-o")
        .arg(&object));
    let consumer = root.join("cpp_consumer.cpp");
    fs::write(&consumer, cpp).unwrap();
    let exe = root.join(format!("cpp_consumer{}", std::env::consts::EXE_SUFFIX));
    run(Command::new("clang")
        .arg("--driver-mode=g++")
        .arg("-std=c++23")
        .arg(format!("-fmodule-file=ptfkit.models={}", pcm.display()))
        .arg(consumer)
        .arg(&object)
        .arg("-o")
        .arg(&exe));
    let actual = run(Command::new(exe).args(&model_paths))
        .split_whitespace()
        .map(|v| v.parse::<f64>().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(actual.len(), expected.len());
    for (a, e) in actual.iter().zip(&expected) {
        assert!((a - e).abs() < 1e-12, "C++ result: {a} != {e}");
    }
    let yaml = root.join("specs/functions/scalar2026.yaml");
    let original = fs::read_to_string(&yaml).unwrap();
    for mutation in [false, true, false] {
        fs::write(
            &yaml,
            if mutation {
                original.replace("\"mean\": 0.5", "\"mean\": 100.0")
            } else {
                original.clone()
            },
        )
        .unwrap();
        crate::targets::run(&root, crate::load_validated_all(&root).unwrap()).unwrap();
        check_generated_native_tests(&root, &pcm, &object, mutation);
        check_python_batch(&root, mutation);
    }
    fs::remove_dir_all(root).unwrap();
}

fn check_generated_rust_tests(root: &Path, compiler: &Command) {
    let source = root.join("targets/ptfkit-rs/src");
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../targets/ptfkit-rs/src/test_support.rs"),
        source.join("test_support.rs"),
    )
    .unwrap();
    let yaml = root.join("specs/functions/scalar2026.yaml");
    let original = fs::read_to_string(&yaml).unwrap();
    let changed = original.replace("\"mean\": 0.5", "\"mean\": 100.0");
    assert_ne!(original, changed);
    let exe = root.join(format!(
        "generated_rust_tests{}",
        std::env::consts::EXE_SUFFIX
    ));
    for (index, text) in [&original, &changed, &original].iter().enumerate() {
        fs::write(&yaml, text).unwrap();
        crate::targets::run(root, crate::load_validated_all(root).unwrap()).unwrap();
        run(Command::new(compiler.get_program())
            .args(compiler.get_args())
            .arg("--test")
            .arg(source.join("lib.rs"))
            .arg("-o")
            .arg(&exe)
            .env("CARGO_PKG_VERSION", "0.0.0"));
        let output = Command::new(&exe)
            .args(["qrf_verification", "--ignored"])
            .env("PTFKIT_QRF_MODELS", root.join("specs/models/controlled"))
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        if index == 1 {
            assert!(
                !output.status.success(),
                "mutated YAML expectation was accepted"
            );
            assert!(stdout.contains("expected=100"), "{stdout}");
        } else {
            assert!(output.status.success(), "{stdout}");
            assert!(stdout.contains("2 passed"), "{stdout}");
        }
    }
    let missing = Command::new(&exe)
        .args(["qrf_verification", "--ignored"])
        .env("PTFKIT_QRF_MODELS", root.join("missing-models"))
        .output()
        .unwrap();
    assert!(!missing.status.success());
    assert!(
        String::from_utf8_lossy(&missing.stdout).contains("load authenticated verification model")
    );
    let ignored = run(Command::new(exe)
        .arg("qrf_verification")
        .env_remove("PTFKIT_QRF_MODELS"));
    assert!(ignored.contains("2 ignored"), "{ignored}");
}

fn check_generated_native_tests(
    root: &Path,
    models_pcm: &Path,
    models_object: &Path,
    mutation: bool,
) {
    let include = root.join("targets/ptfkit-native/include");
    let tests = root.join("targets/ptfkit-native/tests");
    fs::create_dir_all(tests.join("support")).unwrap();
    for file in ["close_enough.h", "qrf_models.h"] {
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../targets/ptfkit-native/tests/support")
                .join(file),
            tests.join("support").join(file),
        )
        .unwrap();
    }
    for slug in ["scalar2026", "controlled2026"] {
        for cpp in [false, true] {
            let exe = root.join(format!(
                "generated_{slug}_{cpp}{}",
                std::env::consts::EXE_SUFFIX
            ));
            let mut command = Command::new("clang");
            if cpp {
                let pcm = root.join(format!("{slug}.pcm"));
                let object = root.join(format!("{slug}.o"));
                let dependency = format!("-fmodule-file=ptfkit.models={}", models_pcm.display());
                run(Command::new("clang")
                    .args(["--driver-mode=g++", "-std=c++23", "--precompile", "-I"])
                    .arg(&include)
                    .arg(&dependency)
                    .arg(root.join(format!("targets/ptfkit-native/cpp/{slug}.cppm")))
                    .arg("-o")
                    .arg(&pcm));
                run(Command::new("clang")
                    .args(["--driver-mode=g++", "-std=c++23", "-c"])
                    .arg(&pcm)
                    .arg(&dependency)
                    .arg("-o")
                    .arg(&object));
                command
                    .args(["--driver-mode=g++", "-std=c++23"])
                    .arg(dependency)
                    .arg(format!("-fmodule-file=ptfkit.{slug}={}", pcm.display()))
                    .arg(models_object)
                    .arg(object);
            } else {
                command.arg("-std=c11");
            }
            command
                .arg("-I")
                .arg(&include)
                .arg("-I")
                .arg(&tests)
                .arg(tests.join(format!(
                    "{}/qrf_{slug}.{}",
                    if cpp { "cpp" } else { "c" },
                    if cpp { "cpp" } else { "c" }
                )))
                .arg("-o")
                .arg(&exe);
            if !cfg!(windows) {
                command.arg("-lm");
            }
            run(&mut command);
            let result = Command::new(&exe)
                .env("PTFKIT_QRF_MODELS", root.join("specs/models/controlled"))
                .output()
                .unwrap();
            let diagnostic = String::from_utf8_lossy(&result.stderr);
            if mutation && slug == "scalar2026" {
                assert_eq!(result.status.code(), Some(1), "{diagnostic}");
                assert!(diagnostic.contains("expected=100"), "{diagnostic}");
            } else {
                assert!(result.status.success(), "{diagnostic}");
            }
            let skip = Command::new(&exe)
                .env_remove("PTFKIT_QRF_MODELS")
                .output()
                .unwrap();
            assert_eq!(skip.status.code(), Some(77));
            let failure = Command::new(&exe)
                .env("PTFKIT_QRF_MODELS", root.join("missing-models"))
                .output()
                .unwrap();
            assert!(!failure.status.success());
            assert_ne!(failure.status.code(), Some(77));
        }
    }
}

fn check_python_batch(root: &Path, mutation: bool) {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../targets/ptfkit-py");
    let python = run(Command::new("uv")
        .args(["run", "--no-sync", "--project"])
        .arg(project)
        .args(["python", "-c", "import json,sys,sysconfig; print(json.dumps([sys.executable,sysconfig.get_path('purelib')]))"]));
    let package = root.join("targets/ptfkit-py/src/ptfkit");
    fs::write(package.join("__init__.py"), "").unwrap();
    let project_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../targets/ptfkit-py");
    fs::copy(
        project_root.join("src/ptfkit/enums.py"),
        package.join("enums.py"),
    )
    .unwrap();
    fs::copy(
        project_root.join("tests/_helpers.py"),
        root.join("targets/ptfkit-py/tests/_helpers.py"),
    )
    .unwrap();
    run(Command::new("ruff")
        .arg("check")
        .arg(root.join("targets/ptfkit-py/tests")));
    let script = root.join("check_batch.py");
    fs::write(&script, include_str!("batch_test.py")).unwrap();
    let paths: Vec<String> = serde_json::from_str(&python).unwrap();
    let mut command = Command::new(&paths[0]);
    command.arg("-S").arg(script);
    if mutation {
        command
            .arg("BatchTests.test_generated_yaml_cases_use_real_models_or_explicitly_skip")
            .env("PTFKIT_QRF_EXPECT_MUTATION", "1");
    } else {
        command.env_remove("PTFKIT_QRF_EXPECT_MUTATION");
    }
    run(command.arg(root).arg(&paths[1]));
}

#[test]
fn rejects_quantile_dependent_means_and_forest_arguments() {
    for mean in [true, false] {
        let root = fixture();
        let path = root.join("specs/functions/scalar2026.yaml");
        let text = fs::read_to_string(&path).unwrap();
        let changed = if mean {
            text.replace("expr: 'fitted_value.mean'", "expr: 'fitted_value.quantile'")
        } else {
            text.replace("    - name: mean", "    - name: second\n      qrf_statistics: {component: 0, arguments: [inputs, fitted_value.quantile]}\n    - name: mean")
        };
        fs::write(path, changed).unwrap();
        let error = crate::load_validated_all(&root).err().unwrap();
        let error = error
            .downcast_ref::<computation::ComputationError>()
            .unwrap();
        if mean {
            assert!(
                matches!(error,computation::ComputationError::QuantileMean{variable,..} if variable=="mean")
            );
        } else {
            assert!(matches!(
                error,
                computation::ComputationError::QuantileArgument { .. }
            ));
        }
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn rejects_component_and_predictor_shape_mismatches() {
    for (before, after) in [
        ("component: 0", "component: 1"),
        ("arguments: [inputs, depth]", "arguments: [inputs]"),
    ] {
        let root = fixture();
        let path = root.join("specs/functions/scalar2026.yaml");
        let source = fs::read_to_string(&path).unwrap();
        assert!(source.contains(before));
        fs::write(path, source.replace(before, after)).unwrap();
        let error = crate::load_validated_all(&root).err().unwrap();
        assert!(matches!(
            error.downcast_ref::<computation::ComputationError>(),
            Some(computation::ComputationError::Contract { function })
                if function == "calc_ptf_scalar2026"
        ));
        fs::remove_dir_all(root).unwrap();
    }
}
