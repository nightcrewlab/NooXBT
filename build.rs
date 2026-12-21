// Simge, sürüm bilgisi ve manifest'i exe'ye gömer.
fn main() {
    println!("cargo:rerun-if-changed=res/app.rc");
    println!("cargo:rerun-if-changed=res/nooxbt.ico");
    println!("cargo:rerun-if-changed=res/nooxbt.manifest");
    match embed_resource::compile("res/app.rc", embed_resource::NONE) {
        embed_resource::CompilationResult::Ok | embed_resource::CompilationResult::NotWindows => {}
        other => println!("cargo:warning=Kaynaklar gomulemedi (exe simgesiz olur): {other}"),
    }
}
