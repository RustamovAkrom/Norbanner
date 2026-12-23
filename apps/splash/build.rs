/// Puts Visual C++'s runtime inside the program: Windows does not come with
/// `VCRUNTIME140.dll`, and without it the program does not open. The
/// universal C runtime stays outside; every Windows 10 and 11 has it.
fn static_vcruntime() {
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    for library in [
        "libvcruntimed.lib",
        "vcruntime.lib",
        "vcruntimed.lib",
        "libcmtd.lib",
        "msvcrt.lib",
        "msvcrtd.lib",
        "libucrt.lib",
        "libucrtd.lib",
    ] {
        println!("cargo:rustc-link-arg-bins=/NODEFAULTLIB:{library}");
    }
    for library in ["libcmt.lib", "libvcruntime.lib", "ucrt.lib"] {
        println!("cargo:rustc-link-arg-bins=/DEFAULTLIB:{library}");
    }
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    static_vcruntime();
}
