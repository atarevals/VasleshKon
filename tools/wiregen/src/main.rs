//! Writes the Rust wire types into the given folder. Run through `tools/generate.ps1`.
//! Separate from vk-wire, so a damaged or outdated generated file cannot stop its own repair.

use std::{env, io, path::PathBuf};

fn main() -> io::Result<()> {
    // The contract comes from the caller. A path compiled in would follow a binary that another
    // checkout built in the same target folder.
    let paths: Vec<PathBuf> = env::args_os().skip(1).map(PathBuf::from).collect();
    let [contract, out] = paths.as_slice() else {
        return Err(io::Error::other(
            "usage: vk-wiregen <contract folder> <output folder>",
        ));
    };
    prost_build::Config::new()
        // A snapshot is far larger than the other payloads of an event.
        .boxed(".vk.v1.Event.payload.confirmed")
        .out_dir(out)
        .compile_protos(&[contract.join("v1.proto")], &[contract])
}
