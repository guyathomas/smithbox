use std::path::Path;

const NOT_BUILT: &str = "<!doctype html><title>Smithbox</title><p>The page wasn't built. In tauri/ui: pnpm build</p>\n";

fn main() {
    // Tauri needs the folders to compile, but checking the program shouldn't need node. The second is for the examples
    for (folder, page) in [("../ui/dist", "index.html"), ("../ui/dist-e2e", "frame-speed.html")] {
        let page = Path::new(folder).join(page);
        if !page.exists() {
            std::fs::create_dir_all(folder).expect("the folder of the page can be made");
            std::fs::write(page, NOT_BUILT).expect("the folder of the page can be written");
        }
        println!("cargo:rerun-if-changed={folder}");
    }
    tauri_build::build();
}
