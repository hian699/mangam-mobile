fn main() {
    println!("cargo:rerun-if-changed=mobile/ios/ReaderChrome.m");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("ios") {
        cc::Build::new()
            .file("mobile/ios/ReaderChrome.m")
            .flag("-fobjc-arc")
            .compile("reader_chrome");
        println!("cargo:rustc-link-lib=framework=UIKit");
    }
}
