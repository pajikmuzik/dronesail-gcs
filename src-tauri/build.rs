fn main() {
    // The icons are compiled into the app; without this a new logo shows only after a clean build.
    println!("cargo:rerun-if-changed=icons");
    tauri_build::build()
}
