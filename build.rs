fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=src/overlay/glass.hlsl");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("assets/icon.ico").set("ProductName", "StatsCitizen").set("FileDescription", "StatsCitizen").set("LegalCopyright", "Independent project, not affiliated with RSI or CIG");
    r.compile().expect("recursos de Windows");
}
