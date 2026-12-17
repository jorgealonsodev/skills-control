use std::path::Path;

fn main() {
    // `tauri::generate_context!` needs the frontend folder at compile time.
    // On a clean checkout (`cargo clippy`, `cargo test`) `ui/dist` is not
    // built yet: create a placeholder so the crate compiles. `npm run
    // build:ui` (run by `tauri build`) replaces it with the real UI; build
    // output is never committed (`dist/` is ignored).
    // Read at run time: the build script binary may be reused from another checkout.
    let manifest = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
    let dist = Path::new(&manifest).join("../ui/dist");
    let index = dist.join("index.html");
    if !index.exists() {
        std::fs::create_dir_all(&dist).expect("no se pudo crear ui/dist");
        std::fs::write(
            &index,
            "<!doctype html><meta charset=\"utf-8\"><title>Skills Control</title>\
             <p>Falta la interfaz: ejecuta <code>npm run build:ui</code>.</p>\n",
        )
        .expect("no se pudo escribir ui/dist/index.html");
    }
    println!("cargo:rerun-if-changed=../ui/dist/index.html");
    tauri_build::build()
}
