//! Compare logical file bytes on Linux. Run only on trusted builds, since this uses ldd.
//! rustc --edition 2024 tools/parity/footprint.rs -o target/footprint
//! target/footprint [OBSIDIAN_DIR ELECTRON_DIR RUSTDIAN_BINARY]

use std::collections::HashSet;
use std::env;
use std::fs;
use std::io::{self, Error};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Default)]
struct Files {
    ids: HashSet<(u64, u64)>,
    bytes: u64,
}

impl Files {
    fn add(&mut self, path: &Path) -> io::Result<()> {
        let metadata = fs::symlink_metadata(path)?;
        if metadata.is_dir() {
            for entry in fs::read_dir(path)? {
                self.add(&entry?.path())?;
            }
        } else if metadata.is_file() && self.ids.insert((metadata.dev(), metadata.ino())) {
            self.bytes += metadata.len();
        }
        Ok(())
    }

    fn add_linked_libraries(&mut self, program: &Path) -> io::Result<()> {
        let output = Command::new("ldd")
            .env("LC_ALL", "C")
            .arg(program.canonicalize()?)
            .output()?;
        if !output.status.success() {
            return Err(Error::other(
                String::from_utf8_lossy(&output.stderr).into_owned(),
            ));
        }

        let libraries = String::from_utf8(output.stdout).map_err(Error::other)?;
        for line in libraries.lines() {
            let target = line
                .split_once(" => ")
                .map_or(line, |(_, path)| path)
                .trim();
            if target.starts_with("linux-vdso.") || target.starts_with("linux-gate.") {
                continue;
            }
            let path = target.rsplit_once(" (0x").map_or(target, |(path, _)| path);
            if !Path::new(path).is_absolute() {
                return Err(Error::other(format!("Unresolved ldd entry {line:?}")));
            }
            self.add(&fs::canonicalize(path)?)?;
        }
        Ok(())
    }
}

fn row(item: &str, obsidian: u64, rustdian: u64) {
    let mib = |bytes: u64| bytes as f64 / 1_048_576.0;
    println!(
        "{item:<34} {obsidian:>12} ({:6.2} MiB) {rustdian:>12} ({:6.2} MiB)",
        mib(obsidian),
        mib(rustdian)
    );
}

fn main() -> io::Result<()> {
    let args: Vec<_> = env::args_os().skip(1).map(PathBuf::from).collect();
    let (app, runtime, binary) = match args.as_slice() {
        [] => (
            Path::new("/usr/lib/obsidian"),
            Path::new("/usr/lib/electron43"),
            Path::new("target/release/rustdian"),
        ),
        [app, runtime, binary] => (app.as_path(), runtime.as_path(), binary.as_path()),
        _ => {
            return Err(Error::other(
                "usage: footprint [OBSIDIAN_DIR ELECTRON_DIR RUSTDIAN_BINARY]",
            ));
        }
    };
    if !app.join("obsidian.asar").is_file()
        || !runtime.join("electron").is_file()
        || !binary.is_file()
    {
        return Err(Error::other(
            "Check the app, runtime and release binary paths",
        ));
    }

    let (mut reference, mut native) = (Files::default(), Files::default());
    reference.add(&app.canonicalize()?)?;
    native.add(&binary.canonicalize()?)?;
    println!(
        "{:<34} {:>25} {:>25}",
        "Logical file bytes", "Obsidian", "Rustdian"
    );
    row("App payload", reference.bytes, native.bytes);
    reference.add(&runtime.canonicalize()?)?;
    row("App + runtime", reference.bytes, native.bytes);
    let (before_ref, before_native) = (reference.bytes, native.bytes);
    reference.add_linked_libraries(&runtime.join("electron"))?;
    native.add_linked_libraries(binary)?;
    row(
        "Additional linked libraries",
        reference.bytes - before_ref,
        native.bytes - before_native,
    );
    row(
        "App + runtime + linked libraries",
        reference.bytes,
        native.bytes,
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directory_excludes_symlinks_and_counts_a_hard_link_once() {
        let dir = env::temp_dir().join(format!("rustdian-size-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("one"), b"abc").unwrap();
        fs::hard_link(dir.join("one"), dir.join("two")).unwrap();
        std::os::unix::fs::symlink(&dir, dir.join("cycle")).unwrap();
        let mut files = Files::default();
        files.add(&dir).unwrap();
        fs::remove_dir_all(dir).unwrap();
        assert_eq!(files.bytes, 3);
    }
}
