use std::process::Command;

fn main() {
    build_ui();
    tauri_build::build()
}

/// The interface is written in TypeScript: `dist/` and `generated/` must be up to date before the app embeds
/// them, whatever command started the build
fn build_ui() {
    for path in ["../src", "src/youtube_tv.ts", "../scripts/build-ui.ts", "../tsconfig.json", "../tsconfig.build.json"] {
        println!("cargo:rerun-if-changed={path}");
    }
    // Gone after a cleanup: made again
    for path in ["../dist/index.html", "generated/youtube_tv.js"] {
        println!("cargo:rerun-if-changed={path}");
    }
    let done = Command::new("node").args(["--import", "tsx", "scripts/build-ui.ts"]).current_dir("..").status();
    assert!(
        done.is_ok_and(|status| status.success()),
        "the interface could not be built: Node.js 22 is needed, and `npm install` in the project folder"
    );
}
