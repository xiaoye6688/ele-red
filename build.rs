fn main() {
    println!("cargo:rerun-if-changed=icon/app.ico");
    println!("cargo:rerun-if-changed=app.rc");
    let version = env!("CARGO_PKG_VERSION");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    std::fs::write(
        out.join("ele-red-version.h"),
        format!(
            "#define APP_VERSION \"{version}\"\n#define APP_VERSION_NUM {},0\n",
            version.replace('.', ",")
        ),
    )
    .expect("无法生成版本信息");
    embed_resource::compile("app.rc", embed_resource::NONE)
        .manifest_required()
        .expect("无法嵌入应用图标");
}
