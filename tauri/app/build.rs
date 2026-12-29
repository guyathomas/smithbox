use std::path::Path;

const NOT_BUILT: &str = "<!doctype html><title>Smithbox</title><p>The page wasn't built. In tauri/ui: pnpm build</p>\n";

fn main() {
    // Cargo shares this build script across the desktop and Frame Speed
    // targets. Each binary rejects a missing release page of its own.
    let release = std::env::var("PROFILE").as_deref() == Ok("release");
    for (folder, page, missing) in [
        ("../ui/dist", "index.html", "missing_desktop_page"),
        ("../ui/dist-e2e", "frame-speed.html", "missing_frame_speed_page"),
    ] {
        let page = Path::new(folder).join(page);
        println!("cargo:rustc-check-cfg=cfg({missing})");
        // Debug checks can compile without Node. A placeholder left by an
        // earlier check must still fail a subsequent release build.
        if !page.exists() {
            std::fs::create_dir_all(folder).expect("the folder of the page can be made");
            std::fs::write(&page, NOT_BUILT).expect("the folder of the page can be written");
        }
        if release
            && !std::fs::read_to_string(&page)
                .is_ok_and(|html| !html.trim().is_empty() && html.trim() != NOT_BUILT.trim())
        {
            println!("cargo:rustc-cfg={missing}");
        }
        println!("cargo:rerun-if-changed={folder}");
    }
    tauri_build::build();
}
