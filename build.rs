//! The pages drawn in the browser are made before the program that holds them.

fn main() {
    let (dir, files): (&str, &[&str]) = if cfg!(feature = "new-pages") {
        (
            "web/dist-new",
            &[
                "index.html",
                "app.js",
                "app.css",
                "frame/arto.js",
                "frame/chat.css",
                "frame/chat.html",
                "frame/chat.js",
                "frame/hljs-common.js",
                "frame/math.js",
                "frame/mermaid.js",
                "frame/reader.html",
                "frame/reader.js",
                "frame/reader.css",
            ],
        )
    } else {
        ("web/dist", &["index.html", "app.js", "app.css"])
    };
    println!("cargo::rerun-if-changed={dir}");
    for file in files {
        if !std::path::Path::new(dir).join(file).is_file() {
            println!(
                "cargo::error={dir}/{file} is missing. Run `bash scripts/build-web.sh` first."
            );
        }
    }
}
