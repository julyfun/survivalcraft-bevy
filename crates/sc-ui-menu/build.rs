fn main() {
    println!("cargo:rerun-if-changed=src/text_dialog_ios.m");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("ios") {
        cc::Build::new()
            .file("src/text_dialog_ios.m")
            .flag("-fobjc-arc")
            .flag("-fblocks")
            .compile("sc_text_dialog");
        println!("cargo:rustc-link-lib=framework=UIKit");
        println!("cargo:rustc-link-lib=framework=Foundation");
    }
}
