fn main() {
    println!("cargo:rustc-check-cfg=cfg(u60_native)");
    if std::env::var("TARGET").unwrap() == "aarch64-unknown-linux-musl"
        && std::env::var_os("CARGO_FEATURE_NATIVE_RGB565").is_some()
    {
        println!("cargo:rustc-cfg=u60_native");
        let native = std::path::Path::new("native/out")
            .canonicalize()
            .expect("compile native/build.sh first");
        println!("cargo:rustc-link-search=native={}", native.display());
        for name in ["vantage", "freetype", "z"] {
            println!("cargo:rerun-if-changed={}/lib{}.a", native.display(), name);
            println!("cargo:rustc-link-lib=static={name}");
        }
        // musl provides math in libc. Explicit -lm would pick the host glibc archive.
    }
    let config = slint_build::CompilerConfiguration::new()
        .with_style("fluent".into())
        .with_bundled_translations("translations")
        .with_default_translation_context(slint_build::DefaultTranslationContext::None)
        .embed_resources(slint_build::EmbedResourcesKind::EmbedFiles);
    slint_build::compile_with_config("ui/main.slint", config).expect("compile native screen");
}
