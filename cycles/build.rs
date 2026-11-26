//! Builds `libspumcake_cycles.so`: the shim compiled with the flags Cycles compiles its own session code with,
//! linked with the same libraries as Cycles' own program. Cycles is built beforehand, unchanged, in
//! `CYCLES_ROOT` (by default `src/cycles/` beside the app repository's worktrees).

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let root = env::var_os("CYCLES_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| manifest.join("../../../../cycles"));
    println!("cargo:rerun-if-env-changed=CYCLES_ROOT");
    println!("cargo:rerun-if-changed=shim/spumcake_cycles.cpp");
    println!("cargo:rerun-if-changed=shim/spumcake_cycles.h");

    let build = root.join("build");
    let commands = build.join("compile_commands.json");
    let link = build.join("src/app/CMakeFiles/cycles.dir/link.txt");
    if !commands.is_file() || !link.is_file() {
        panic!(
            "Cycles is not built in {}. Build it as the 0.2 plan's renderer proof says: Cycles' source in cycles/, \
             its libraries from `make update`, then CMake into build/ and `make install` into install/. \
             Set CYCLES_ROOT if it is elsewhere.",
            root.display()
        );
    }
    println!("cargo:rerun-if-changed={}", link.display());

    // Compile with the same compiler, defines, includes and flags as session.cpp.
    let commands: serde_json::Value = serde_json::from_str(&fs::read_to_string(&commands).unwrap()).unwrap();
    let session = commands
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["file"].as_str().is_some_and(|file| file.ends_with("src/session/session.cpp")))
        .expect("compile_commands.json has no entry for session.cpp");
    let words = shell_words(session["command"].as_str().unwrap());
    let compiler = words[0].clone();
    let mut flags = Vec::new();
    let mut skip = false;
    for word in &words[1..] {
        if skip {
            skip = false;
        } else if word == "-o" || word == "-c" {
            skip = true;
        } else {
            flags.push(word.clone());
        }
    }
    let object = out.join("spumcake_cycles.o");
    let source = manifest.join("shim/spumcake_cycles.cpp");
    let status = Command::new(&compiler)
        .args(&flags)
        .arg(format!("-I{}", root.join("cycles/src").display()))
        .arg(format!("-I{}", manifest.join("shim").display()))
        .args(["-c", "-o"])
        .arg(&object)
        .arg(&source)
        .status()
        .expect("could not run the C++ compiler");
    assert!(status.success(), "the shim did not compile");

    // Link it with every library Cycles' own program links, in the same order.
    let link_dir = build.join("src/app");
    let line = fs::read_to_string(&link).unwrap();
    let words: Vec<&str> = line.split_whitespace().collect();
    let after_output = words.iter().position(|word| *word == "-o").expect("link.txt has no -o") + 2;
    let mut libraries = Vec::new();
    for word in &words[after_output..] {
        if word.starts_with("-Wl,-rpath,") || word.starts_with("-l") {
            libraries.push(word.to_string());
        } else if word.ends_with(".a") || word.contains(".so") {
            let path = Path::new(word);
            let path = if path.is_absolute() { path.to_path_buf() } else { link_dir.join(path) };
            libraries.push(path.to_string_lossy().into_owned());
        }
    }
    let library = out.join("libspumcake_cycles.so");
    // Export only the shim's own functions. Cycles' CUDA wrangler defines `cuInit` and the rest as pointer
    // variables; exported, they would stand in for the driver's functions in every other library loaded,
    // such as OpenImageDenoise's CUDA module, which then calls into data and crashes.
    let exports = out.join("exports.map");
    fs::write(&exports, "{ global: spc_*; local: *; };\n").unwrap();
    let status = Command::new(&compiler)
        // Old-style RPATH, which the libraries Cycles links pass on to their own dependencies.
        .args(["-shared", "-fPIC", "-Wl,--no-undefined", "-Wl,--disable-new-dtags"])
        .arg(format!("-Wl,--version-script={}", exports.display()))
        .arg(format!("-Wl,-rpath,{}", root.join("install/lib").display()))
        .arg("-o")
        .arg(&library)
        .arg(&object)
        .args(&libraries)
        .args(["-lpthread", "-lstdc++"])
        .status()
        .expect("could not run the linker");
    assert!(status.success(), "libspumcake_cycles.so did not link");

    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=dylib=spumcake_cycles");
    println!("cargo:rustc-link-arg=-Wl,--disable-new-dtags");
    println!("cargo:rustc-link-arg=-Wl,-rpath,{}", out.display());
    println!("cargo:rustc-link-arg=-Wl,-rpath,{}", root.join("install/lib").display());
    // Where the compiled GPU kernels are, for dependents that need it.
    println!("cargo:install={}", root.join("install").display());
    println!("cargo:rustc-env=SPUMCAKE_CYCLES_INSTALL={}", root.join("install").display());
}

/// Splits a command line as a shell would: whitespace separates words, except inside double quotes, which
/// are removed, as is a backslash before any character.
fn shell_words(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    let mut started = false;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(next) = chars.next() {
                    word.push(next);
                    started = true;
                }
            }
            '"' => {
                quoted = !quoted;
                started = true;
            }
            c if c.is_whitespace() && !quoted => {
                if started {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            c => {
                word.push(c);
                started = true;
            }
        }
    }
    if started {
        words.push(word);
    }
    words
}
