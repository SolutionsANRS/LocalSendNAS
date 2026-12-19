use std::path::Path;

fn main() {
    // The compiled frontend is embedded into the binary (rust-embed).
    // Make sure the folder exists so that a backend-only build still works.
    let dist = Path::new(env!("CARGO_MANIFEST_DIR")).join("../frontend/dist");
    if !dist.join("index.html").exists() {
        std::fs::create_dir_all(&dist).ok();
        std::fs::write(
            dist.join("index.html"),
            "<!doctype html><meta charset=utf-8><title>LocalSendNAS</title>\
             <p>Frontend non compilé. Exécutez <code>npm run build</code> dans <code>frontend/</code>.</p>",
        )
        .ok();
    }
    // Public key used to verify signed update manifests (never the private key).
    let pubkey_file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../keys/update-signing.pub");
    let pubkey = std::fs::read_to_string(&pubkey_file).unwrap_or_default();
    println!("cargo:rustc-env=LSN_UPDATE_PUBKEY={}", pubkey.trim());
    println!("cargo:rerun-if-changed=../frontend/dist");
    println!("cargo:rerun-if-env-changed=LSN_DEFAULT_REPO");
    println!("cargo:rerun-if-env-changed=LSN_BUILD_ARCH");
    println!("cargo:rerun-if-changed=../keys/update-signing.pub");
}
