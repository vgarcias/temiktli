// Incrusta el icono en el .exe (Explorador, accesos directos). El de la ventana va aparte,
// en `window_icon()`. Si no hay compilador de recursos, se avisa y se compila sin icono.
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // La ventana principal recorre las páginas abiertas: con el 1 MB de Windows, una que anida
        // unos miles de elementos desbordaría la pila. 16 MB (como en Linux y macOS, 8 MB, de
        // sobra hasta `MAX_PAGE_DEPTH`); solo se reserva, no se ocupa.
        const STACK: u32 = 16 << 20;
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            println!("cargo:rustc-link-arg-bins=/STACK:{STACK}");
        } else {
            println!("cargo:rustc-link-arg-bins=-Wl,--stack,{STACK}");
        }
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        if let Err(e) = res.compile() {
            println!("cargo:warning=no se pudo incrustar el icono en el .exe: {e}");
        }
    }
}
