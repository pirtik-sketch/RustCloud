//! Rust, build.rs, Windows'ta assets/dalga.ico'yu exe kaynağı olarak gömer

fn main() {
    println!("cargo:rerun-if-changed=assets/dalga.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/dalga.ico");
        if let Err(e) = res.compile() {
            // simge gömülemezse derleme yine sürsün
            println!("cargo:warning=simge gömülemedi: {e}");
        }
    }
}
