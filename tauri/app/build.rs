use std::path::Path;

const NOT_BUILT: &str = "<!doctype html><title>Smithbox</title><p>The page wasn't built. In tauri/ui: pnpm build</p>\n";

fn main() {
    // Tauri needs the folder to compile, but checking the program shouldn't need node
    let page = Path::new("../ui/dist/index.html");
    if !page.exists() {
        std::fs::create_dir_all("../ui/dist").expect("ui/dist can be made");
        std::fs::write(page, NOT_BUILT).expect("ui/dist can be written");
    }
    println!("cargo:rerun-if-changed=../ui/dist");
    tauri_build::build();
}
