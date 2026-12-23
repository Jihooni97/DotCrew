fn main() {
    println!("cargo:rerun-if-changed=assets/DotCrew.ico");
    // The icon of the program file. Needs the Windows tools, so only there.
    #[cfg(windows)]
    {
        let rc = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("DotCrew.rc");
        let ico = std::env::current_dir().unwrap().join("assets/DotCrew.ico").display().to_string().replace('\\', "/");
        std::fs::write(&rc, format!("1 ICON \"{ico}\"\n")).unwrap();
        embed_resource::compile(&rc, embed_resource::NONE).manifest_required().unwrap();
    }
}
