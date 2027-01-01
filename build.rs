//! The pages drawn in the browser are made before the program that holds them.

fn main() {
    println!("cargo::rerun-if-changed=web/dist");
    for file in ["index.html", "app.js", "app.css"] {
        if !std::path::Path::new("web/dist").join(file).is_file() {
            println!(
                "cargo::error=web/dist/{file} is missing. Run `bash scripts/build-web.sh` first."
            );
        }
    }
}
