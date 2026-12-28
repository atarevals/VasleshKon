//! Names `vk_client.dll`.

include!("../../tools/version_resource.rs");

fn main() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let resource = version_resource("VasleshKon engine", "vk_client.dll", true);
    println!("cargo:rustc-cdylib-link-arg={}", resource.display());
}
