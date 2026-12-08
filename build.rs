//! Rust, build.rs, Windows'ta assets/rustcloud.ico'yu exe kaynağı olarak gömer

fn main() {
    // Sürüm yayınlanırken (GitHub release) etiket adı kullanılır, yoksa Cargo.toml'daki sürüm
    let version = match (std::env::var("GITHUB_REF_TYPE"), std::env::var("GITHUB_REF_NAME")) {
        (Ok(kind), Ok(name)) if kind == "tag" => name.trim_start_matches('v').to_owned(),
        _ => std::env::var("CARGO_PKG_VERSION").unwrap_or_default(),
    };
    println!("cargo:rustc-env=APP_VERSION={version}");
    println!("cargo:rerun-if-env-changed=GITHUB_REF_NAME");
    println!("cargo:rerun-if-env-changed=GITHUB_REF_TYPE");
    println!("cargo:rerun-if-changed=assets/rustcloud.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/rustcloud.ico");
        if let Err(e) = res.compile() {
            // simge gömülemezse derleme yine sürsün
            println!("cargo:warning=simge gömülemedi: {e}");
        }
    }
}
