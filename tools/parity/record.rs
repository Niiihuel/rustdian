//! Short, repeatable smoke tour. Run from the repository root on Linux.
//! See docs/media/README.md for dependencies and the full video's capture method.

use std::fs;
use std::io::{self, BufRead, BufReader, Error, Write};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

const APP: &str = "target/debug/rustdian";
const OUTPUT: &str = "target/atlas-austral.mp4";
const START: &[&str] = &[
    "open",
    r#"{"path":"Cielo de invierno.md"}"#,
    "command",
    r#"{"id":"ToggleViewMode"}"#,
    "command",
    r#"{"id":"ToggleRightSidebar"}"#,
];
const TOUR: &[&str] = &[
    "wait",
    r#"{"ms":2200}"#,
    "open",
    r#"{"path":"Cielo/Omega Centauri.md"}"#,
    "wait",
    r#"{"ms":1600}"#,
    "key",
    r#"{"keys":"ctrl-shift-f"}"#,
    "type",
    r#"{"text":"binoculares"}"#,
    "wait",
    r#"{"ms":2000}"#,
    "command",
    r#"{"id":"ToggleRightSidebar"}"#,
    "command",
    r#"{"id":"OpenGraphView"}"#,
    "wait",
    r#"{"ms":3000}"#,
    "open",
    r#"{"path":"Plan de observación.canvas"}"#,
    "wait",
    r#"{"ms":2400}"#,
    "open",
    r#"{"path":"Catálogo.base"}"#,
    "wait",
    r#"{"ms":2600}"#,
];

struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Session(PathBuf);
impl Drop for Session {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn copy_vault(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let out = to.join(entry.file_name());
        if kind.is_file() {
            fs::copy(entry.path(), out)?;
        } else if kind.is_dir() {
            copy_vault(&entry.path(), &out)?;
        }
    }
    Ok(())
}

fn prepare() -> io::Result<Session> {
    let dir = PathBuf::from(format!("/tmp/rustdian-demo-{}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&dir)?;
    let session = Session(dir);
    let root = &session.0;
    let vault = root.join("Atlas austral");
    copy_vault(Path::new("examples/Atlas austral"), &vault)?;
    fs::create_dir_all(root.join("config/rustdian"))?;
    fs::write(
        root.join("config/rustdian/config.json"),
        format!(
            r#"{{"last_vault":"{}","settings":{{"color_scheme":"dark"}}}}"#,
            vault.display()
        ),
    )?;
    Ok(session)
}

fn virtual_display() -> io::Result<(Process, String)> {
    // Only a number written by our own X server can be passed to FFmpeg.
    let mut server = Process(
        Command::new("Xvfb")
            .args([
                "-displayfd",
                "1",
                "-screen",
                "0",
                "1360x860x24",
                "-nolisten",
                "tcp",
                "-noreset",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?,
    );
    let pipe = server.0.stdout.take().unwrap();
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        if BufReader::new(pipe).read_line(&mut line).is_ok() {
            let _ = send.send(line.trim().parse::<u16>());
        }
    });
    let number = receive
        .recv_timeout(Duration::from_secs(6))
        .ok()
        .and_then(Result::ok)
        .ok_or_else(|| Error::other("Xvfb could not start an isolated display"))?;
    if server.0.try_wait()?.is_some() {
        return Err(Error::other("Xvfb stopped before capture"));
    }
    Ok((server, format!(":{number}")))
}

fn record() -> io::Result<()> {
    if Path::new(OUTPUT).try_exists()? {
        return Err(Error::other(format!(
            "Move {OUTPUT} before recording again"
        )));
    }
    if !Path::new(APP).is_file() {
        return Err(Error::other(
            "Build the desktop app first with cargo build --locked",
        ));
    }
    let session = prepare()?;
    let root = &session.0;
    let (mut server, display) = virtual_display()?;
    let socket = root.join("control.sock");
    let app = || {
        let mut cmd = Command::new(APP);
        cmd.env_remove("WAYLAND_DISPLAY")
            .env("DISPLAY", &display)
            .env("XDG_SESSION_TYPE", "x11")
            .env("XDG_CONFIG_HOME", root.join("config"))
            .env("XDG_DATA_HOME", root.join("data"))
            .env("XDG_CACHE_HOME", root.join("cache"))
            .env("XDG_RUNTIME_DIR", root)
            .env("RUSTDIAN_CONTROL", &socket);
        cmd
    };
    let mut desktop = Process(app().arg("--control").spawn()?);
    for _ in 0..150 {
        if socket.exists() {
            break;
        }
        if desktop.0.try_wait()?.is_some() {
            return Err(Error::other(
                "Rustdian exited. Check the Vulkan software driver.",
            ));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    if !socket.exists() || !app().arg("call").args(START).status()?.success() {
        return Err(Error::other("Could not open the demo note"));
    }
    std::thread::sleep(Duration::from_millis(700));
    if server.0.try_wait()?.is_some() || desktop.0.try_wait()?.is_some() {
        return Err(Error::other("The isolated session exited"));
    }
    let mut video = Process(
        Command::new("ffmpeg")
            .args([
                "-n",
                "-loglevel",
                "error",
                "-f",
                "x11grab",
                "-framerate",
                "30",
                "-video_size",
                "1360x860",
                "-draw_mouse",
                "0",
                "-i",
                &display,
                "-an",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
                "-crf",
                "17",
                "-movflags",
                "+faststart",
                "-t",
                "45",
                OUTPUT,
            ])
            .stdin(Stdio::piped())
            .spawn()?,
    );
    let tour = app().arg("call").args(TOUR).status()?;
    video.0.stdin.take().unwrap().write_all(b"q\n")?;
    if !video.0.wait()?.success() || !tour.success() {
        return Err(Error::other("The tour or the encoder failed"));
    }
    println!("Saved {OUTPUT}");
    Ok(())
}

fn main() -> io::Result<()> {
    record()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temporary_vault_is_a_disposable_copy() {
        let session = prepare().unwrap();
        let root = session.0.clone();
        let note = "Atlas austral/Cielo de invierno.md";
        let original = fs::read(Path::new("examples").join(note)).unwrap();
        assert_eq!(original, fs::read(root.join(note)).unwrap());
        fs::write(root.join(note), b"changed").unwrap();
        drop(session);
        assert!(!root.exists());
        assert_eq!(
            original,
            fs::read(Path::new("examples").join(note)).unwrap()
        );
    }

    #[test]
    fn tour_instructions_are_pairs() {
        for actions in [START, TOUR] {
            assert_eq!(actions.len() % 2, 0);
            for pair in actions.chunks_exact(2) {
                assert!(matches!(
                    pair[0],
                    "open" | "command" | "key" | "type" | "wait"
                ));
                assert!(pair[1].starts_with('{') && pair[1].ends_with('}'));
            }
        }
    }
}
