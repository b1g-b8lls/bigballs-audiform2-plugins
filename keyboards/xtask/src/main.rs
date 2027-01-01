//! `cargo xtask bundle -p <plugin> [-p <plugin>...] [cargo build options]`
//!
//! nice-plug-xtask's own `main` takes the outermost folder with a `Cargo.toml`
//! as the workspace, which is the wrong one here because this workspace sits
//! inside another. So this finds the workspace itself and calls the same steps.

use std::path::{Path, PathBuf};

const USAGE: &str = "Usage: cargo xtask bundle -p <plugin> [-p <plugin>...] [--release]";

fn main() -> nice_plug_xtask::Result<()> {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some("bundle") {
        exit_with_usage();
    }
    let (mut packages, mut options) = (Vec::new(), Vec::new());
    while let Some(arg) = args.next() {
        if arg == "-p" || arg == "--package" {
            packages.push(args.next().unwrap_or_else(|| exit_with_usage()));
        } else {
            options.push(arg);
        }
    }
    if packages.is_empty() {
        exit_with_usage();
    }

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    // A relative CARGO_TARGET_DIR counts from the folder cargo was run in.
    let target = match std::env::var_os("CARGO_TARGET_DIR") {
        Some(dir) => std::env::current_dir()?.join(PathBuf::from(dir)),
        None => root.join("target"),
    };
    std::env::set_var("CARGO_TARGET_DIR", &target);
    std::env::set_current_dir(root)?;

    nice_plug_xtask::build(&packages, &options)?;
    for package in &packages {
        nice_plug_xtask::bundle(&target, package, &options, false)?;
    }
    Ok(())
}

fn exit_with_usage() -> ! {
    eprintln!("{USAGE}");
    std::process::exit(2)
}
