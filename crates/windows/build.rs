//! Names the shipped programs, which is what the administrator prompt shows.

include!("../../tools/version_resource.rs");

fn main() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    for (binary, description, file_name) in [
        (
            "vasleshkon-service",
            "VasleshKon setup and service",
            "VasleshKon-service.exe",
        ),
        ("vasleshkon-cli", "VasleshKon console", "vasleshkon-cli.exe"),
    ] {
        let resource = version_resource(description, file_name, false);
        println!("cargo:rustc-link-arg-bin={binary}={}", resource.display());
    }
}
