use std::{env, path::PathBuf, process::Command};
fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let vendor =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("target/Frameworks");
    assert!(
        vendor.join("libmpv.2.dylib").exists(),
        "Run scripts/deps.sh first"
    );
    println!("cargo:rerun-if-changed=native");
    let obj = out.join("mac.o");
    assert!(
        Command::new("clang")
            .args([
                "-mmacosx-version-min=14.0",
                "-fobjc-arc",
                "-fmodules",
                "-DGL_SILENCE_DEPRECATION",
                "-O2",
                "-Wall",
                "-c",
                "native/mac.m",
                "-o"
            ])
            .arg(&obj)
            .arg(format!("-fmodules-cache-path={}", out.display()))
            .status()
            .unwrap()
            .success()
    );
    println!("cargo:rustc-link-arg={}", obj.display());
    println!("cargo:rustc-link-search=native={}", vendor.display());
    println!("cargo:rustc-link-lib=dylib=mpv.2");
    for lib in [
        "AppKit",
        "AVFoundation",
        "CoreMedia",
        "OpenGL",
        "IOSurface",
        "QuartzCore",
        "Foundation",
        "UniformTypeIdentifiers",
    ] {
        println!("cargo:rustc-link-lib=framework={lib}");
    }
    println!("cargo:rustc-link-arg=-Wl,-rpath,@executable_path/../Frameworks");
    println!("cargo:rustc-link-arg=-Wl,-rpath,@executable_path/../../Frameworks");
}
