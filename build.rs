fn main() {
    // Icona e metadati dell'eseguibile su Windows
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/renvo.ico");
        res.set("ProductName", "Renvo");
        res.set("FileDescription", "Renvo");
        res.set_manifest_file("assets/renvo.exe.manifest");
        res.compile().expect("risorse Windows");
    }
    println!("cargo:rerun-if-changed=assets/renvo.ico");
    println!("cargo:rerun-if-changed=assets/renvo.exe.manifest");
}
