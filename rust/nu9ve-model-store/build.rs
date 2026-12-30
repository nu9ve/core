//! For Windows, the Visual C++ runtime that the runners of the catalog ask for and neither Windows nor their archives
//! bring (nu9ve-speech-v1 §3.1): taken as it is from the Visual Studio of whoever compiles, whose license lets an app
//! distribute it. `VCToolsRedistDir`, which its command prompts set, names another one.

use std::path::{Path, PathBuf};

/// The toolset that linked the newest runner of the catalog: an older runtime does not serve it. It goes up with the
/// `revision` of the runner (`dumpbin /headers`, «linker version»).
const OLDEST: (u32, u32) = (14, 52);

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=VCToolsRedistDir");
    let of = |name: &str| std::env::var(name).unwrap_or_default();
    let (folder, names): (&str, &[&str]) = match (
        of("CARGO_CFG_TARGET_OS").as_str(),
        of("CARGO_CFG_TARGET_ARCH").as_str(),
    ) {
        ("windows", "x86_64") => (
            "x64",
            &[
                "msvcp140.dll",
                "vcomp140.dll",
                "vcruntime140.dll",
                "vcruntime140_1.dll",
            ],
        ),
        // Its archive brings its own OpenMP.
        ("windows", "aarch64") => ("arm64", &["msvcp140.dll", "vcruntime140.dll"]),
        _ => ("", &[]),
    };
    let mut files = Vec::new();
    if !names.is_empty() {
        match runtime(folder, names) {
            Some(found) => files = found,
            // Checking for Windows from another system is fine; what is distributed is compiled on Windows.
            None if !cfg!(windows) => println!(
                "cargo:warning=without the Visual C++ runtime for {folder}: this build is not to be distributed"
            ),
            None => panic!(
                "no Visual C++ runtime {}.{} or later for {folder}. Update Visual Studio (or its Build Tools) with the \
                 C++ tools for {folder}, or name the folder of the version in VCToolsRedistDir",
                OLDEST.0, OLDEST.1
            ),
        }
    }
    let rows: String = names
        .iter()
        .zip(&files)
        .map(|(name, path)| {
            println!("cargo:rerun-if-changed={}", path.display());
            format!("({name:?}, include_bytes!({path:?})),")
        })
        .collect();
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR")).join("runtime.rs");
    std::fs::write(out, format!("&[{rows}]")).expect("runtime.rs");
}

/// Each name, from the newest version that is new enough and has them all.
fn runtime(folder: &str, names: &[&str]) -> Option<Vec<PathBuf>> {
    let mut versions = match std::env::var_os("VCToolsRedistDir") {
        Some(named) => vec![PathBuf::from(named)],
        None => installed(),
    };
    versions.retain(|v| version(v).is_some_and(|v| (v[0], v[1]) >= OLDEST));
    versions.sort_by_key(|v| version(v));
    versions.iter().rev().find_map(|v| {
        // `Microsoft.VC145.CRT`, `Microsoft.VC145.OpenMP`. What may not be distributed is in another folder.
        let parts: Vec<PathBuf> = below(&v.join(folder));
        names
            .iter()
            .map(|name| parts.iter().map(|p| p.join(name)).find(|p| p.is_file()))
            .collect()
    })
}

/// `14.52.37025`, the name of the folder.
fn version(folder: &Path) -> Option<[u32; 3]> {
    let name = folder.file_name()?.to_str()?;
    let parts: Vec<u32> = name
        .split('.')
        .map(|p| p.parse().ok())
        .collect::<Option<_>>()?;
    parts.try_into().ok()
}

/// The versions of every Visual Studio of this machine.
fn installed() -> Vec<PathBuf> {
    let Some(programs) = std::env::var_os("ProgramFiles(x86)") else {
        return Vec::new();
    };
    let asked = std::process::Command::new(
        Path::new(&programs).join(r"Microsoft Visual Studio\Installer\vswhere.exe"),
    )
    .args([
        "-products",
        "*",
        "-prerelease",
        "-utf8",
        "-property",
        "installationPath",
    ])
    .output();
    let Ok(asked) = asked else {
        return Vec::new();
    };
    String::from_utf8_lossy(&asked.stdout)
        .lines()
        .flat_map(|root| below(&Path::new(root.trim()).join(r"VC\Redist\MSVC")))
        .collect()
}

fn below(folder: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect()
}
