use std::path::Path;

/// Written when the real UI is not built; never shipped in a release.
const PLACEHOLDER: &str = "<!doctype html><meta charset=\"utf-8\"><title>Skills Control</title>\
     <p>Falta la interfaz: ejecuta <code>npm run build:ui</code>.</p>\n";

fn main() {
    // `tauri::generate_context!` needs the frontend folder at compile time.
    // On a clean checkout (`cargo clippy`, `cargo test`) `ui/dist` is not
    // built yet: create a placeholder so the crate compiles, and say so. `npm
    // run build:ui` (run by `tauri build`) replaces it with the real UI; build
    // output is never committed (`dist/` is ignored). Building the shipped app
    // without the real UI fails instead of shipping the placeholder
    // (R3-004/R4-004). The shipped app is the one `tauri build` compiles: it
    // enables tauri's `custom-protocol` feature, which tauri reports to this
    // script as `DEP_TAURI_DEV=false`. Any other build (`cargo test
    // --release`, `cargo clippy --release`, `tauri dev`) keeps compiling with
    // a warning (R3-release-clean-checkout).
    // Read at run time: the build script binary may be reused from another checkout.
    let manifest = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
    let dist = Path::new(&manifest).join("../ui/dist");
    let index = dist.join("index.html");
    let real_ui = std::fs::read_to_string(&index).is_ok_and(|t| t != PLACEHOLDER);
    if !real_ui {
        if std::env::var("DEP_TAURI_DEV").as_deref() == Ok("false") {
            panic!(
                "falta la interfaz real en {} (no existe o es el marcador): ejecuta `npm run build:ui` antes de `tauri build`",
                index.display()
            );
        }
        println!(
            "cargo:warning=ui/dist/index.html no es la interfaz real: este binario no se puede distribuir; ejecuta `npm run build:ui`"
        );
        if !index.exists() {
            std::fs::create_dir_all(&dist).expect("no se pudo crear ui/dist");
            std::fs::write(&index, PLACEHOLDER).expect("no se pudo escribir ui/dist/index.html");
            println!(
                "cargo:warning=ui/dist/index.html no existía: se ha escrito un marcador sin interfaz; ejecuta `npm run build:ui` para la interfaz real"
            );
        }
    }
    println!("cargo:rerun-if-changed=../ui/dist/index.html");
    println!("cargo:rerun-if-env-changed=DEP_TAURI_DEV");
    tauri_build::build()
}
