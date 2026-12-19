//! Mete el icono y los datos de la aplicación dentro de tikrust.exe.
fn main() {
    println!("cargo::rerun-if-changed=assets/tikrust.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        // Id 1: lo usa también la ventana (Icon::from_resource(1, ..)).
        res.set_icon_with_id("assets/tikrust.ico", "1");
        res.set("ProductName", "TikRust");
        res.set("FileDescription", "TikRust");
        res.compile().expect("no se pudo compilar el recurso del icono");
    }
}
