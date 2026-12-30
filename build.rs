// SDK 3b95f14d195a56e24cc12608d52b408398bd561a from
// https://github.com/elripalda/RecompAchievements, with RetroAchievements and the upstream 3DS hash module.
use std::path::Path;

fn main() {
    let root = Path::new("vendor/recomp-achievements");
    let rc = root.join("third_party/rcheevos");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut sdk = cc::Build::new();
    sdk.include(root.join("include"))
        .include(root.join("third_party/cjson"))
        .include(rc.join("include"))
        .include(rc.join("src"))
        .define("RC_DISABLE_LUA", None)
        .define("RL_ACH_WITH_RA", None)
        .define("RC_CLIENT_SUPPORTS_HASH", None)
        .define("RC_HASH_NO_ZIP", None)
        .file(root.join("src/rl_ra_http.c"))
        .file(root.join("src/rl_achievements.c"))
        .file(root.join("src/rl_ra.c"))
        .file(root.join("third_party/cjson/cJSON.c"));
    for dir in [
        "src/runtime",
        "src/util",
        "src/api",
        "src/client",
        "src/hash",
    ] {
        let mut files: Vec<_> = std::fs::read_dir(rc.join(dir))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "c"))
            .collect();
        files.sort();
        sdk.files(files);
    }
    sdk.compile("rl_achievements");
    match std::env::var("CARGO_CFG_TARGET_OS").unwrap().as_str() {
        "windows" => println!("cargo:rustc-link-lib=winhttp"),
        "linux" => println!("cargo:rustc-link-lib=dl"),
        _ => (),
    }
}
