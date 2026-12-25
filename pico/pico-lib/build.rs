use std::io::Result;

fn main() -> Result<()> {
    let proto_dir = "../../proto";
    let proto_file = "../../proto/tata.proto";
    println!("cargo:rerun-if-changed={proto_file}");

    let mut config = prost_build::Config::new();
    config.compile_protos(&[proto_file], &[proto_dir])?;
    Ok(())
}
