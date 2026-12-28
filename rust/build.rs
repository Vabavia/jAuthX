fn main() {
    let font = "../JAuth/fonts/digital.ttf";
    println!("cargo:rerun-if-changed={font}");
    if !std::path::Path::new(font).is_file() {
        panic!("Supply Digital-7 Mono 1.02 before building. See the font setup in rust/README.md.");
    }
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=jauthx.rc");
        println!("cargo:rerun-if-changed=../JAuth/logo/logo.ico");
        println!("cargo:rerun-if-changed=../JAuth/fonts/Digital-7.txt");
        println!("cargo:rerun-if-changed=jauthx.manifest");
        embed_resource::compile("jauthx.rc", embed_resource::NONE)
            .manifest_required()
            .unwrap();
    }
    #[cfg(target_os = "macos")]
    {
        println!("cargo:rerun-if-changed=src/keychain.m");
        println!("cargo:rerun-if-changed=src/mac.m");
        println!("cargo:rerun-if-changed=src/mac.h");
        cc::Build::new()
            .file("src/keychain.m")
            .file("src/mac.m")
            .flag("-fobjc-arc")
            .flag("-fblocks")
            .compile("jauthx_keychain");
        for lib in [
            "Foundation",
            "Security",
            "LocalAuthentication",
            "AppKit",
            "CoreText",
            "CoreGraphics",
            "QuartzCore",
        ] {
            println!("cargo:rustc-link-lib=framework={lib}");
        }
    }
}
