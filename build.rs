fn main() {
    println!("cargo:rerun-if-changed=assets");
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        embed_resource::compile_for("assets/app.rc", ["LyricWall"], embed_resource::NONE).manifest_required().unwrap();
    }
}
