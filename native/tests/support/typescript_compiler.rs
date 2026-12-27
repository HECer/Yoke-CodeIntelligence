use std::{env, path::Path};
use yoke::projects::CompilerSpec;

pub fn compiler() -> CompilerSpec {
    let node = env::split_paths(&env::var_os("PATH").unwrap())
        .map(|dir| dir.join(if cfg!(windows) { "node.exe" } else { "node" }))
        .find(|path| path.is_file())
        .expect("Node is required for compiler integration tests")
        .canonicalize()
        .unwrap();
    // Node's CommonJS loader and tsc entry point can reject the verbatim
    // drive prefix returned by Windows canonicalize(). Keep an absolute
    // module path and check it resolves to the same installed compiler.
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let module = "node_modules/typescript/lib/typescript.js";
    let typescript = manifest.parent().unwrap().join(module);
    assert!(typescript.is_absolute() && typescript.is_file());
    assert_eq!(
        typescript.canonicalize().unwrap(),
        manifest.join("..").join(module).canonicalize().unwrap()
    );
    CompilerSpec {
        node,
        typescript,
        trusted: true,
    }
}
