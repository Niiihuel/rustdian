//! Compare startup time, RAM, CPU and GPU usage on Linux (Wayland + amdgpu/DRM).
//! Measures the entire process tree for both Obsidian and Rustdian on disposable copies
//! of the same vault (`examples/Atlas austral`) opening the same note (`Cielo de invierno.md`).
//!
//! Build and run from the repository root:
//!   cargo build --release --locked -p rustdian-app
//!   rustc --edition 2024 -O tools/parity/bench.rs -o target/bench
//!   target/bench [--runs 5]

use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::io::{self, BufRead, BufReader, Error, Read, Write};
use std::net::TcpStream;
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const NOTE_PATH: &str = "Cielo de invierno.md";
const SETTLE_SECS: u64 = 5;
const IDLE_WINDOW_SECS: u64 = 10;
const READY_TIMEOUT_SECS: u64 = 25;

struct Config {
    runs: usize,
    obsidian_asar: PathBuf,
    electron: PathBuf,
    rustdian: PathBuf,
    vault: PathBuf,
    vulkan_icd: PathBuf,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            runs: 5,
            obsidian_asar: PathBuf::from("/usr/lib/obsidian/app.asar"),
            electron: PathBuf::from("/usr/bin/electron43"),
            rustdian: PathBuf::from("target/release/rustdian"),
            vault: PathBuf::from("examples/Atlas austral"),
            vulkan_icd: PathBuf::from("/usr/share/vulkan/icd.d/radeon_icd.json"),
        }
    }
}

struct TempDir(PathBuf);
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct ManagedApp {
    child: Child,
}

impl ManagedApp {
    fn pid(&self) -> u32 {
        self.child.id()
    }

    fn stop(&mut self) {
        let pids = process_tree(self.child.id());
        for pid in &pids {
            let _ = Command::new("kill")
                .args(["-TERM", &pid.to_string()])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if let Ok(Some(_)) = self.child.try_wait() {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        for pid in process_tree(self.child.id()) {
            let _ = Command::new("kill")
                .args(["-KILL", &pid.to_string()])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for ManagedApp {
    fn drop(&mut self) {
        self.stop();
    }
}

#[derive(Default, Clone, Debug)]
struct MemSample {
    pss_bytes: u64,
    private_bytes: u64,
}

#[derive(Default, Clone, Debug)]
struct DrmSample {
    engine_ns: u64,
    vram_bytes: u64,
    gtt_bytes: u64,
    driver: String,
    pdev: String,
}

#[derive(Clone, Debug)]
struct TreeSample {
    at: Instant,
    processes: usize,
    mem: MemSample,
    cpu_ticks: u64,
    drm: DrmSample,
}

#[derive(Clone, Debug)]
struct RunResult {
    startup_ms: f64,
    processes: usize,
    ram_pss_mib: f64,
    ram_private_mib: f64,
    cpu_startup_ms: f64,
    cpu_idle_pct: f64,
    gpu_startup_ms: f64,
    gpu_idle_pct: f64,
    gpu_vram_mib: f64,
    gpu_gtt_mib: f64,
    gpu_driver: String,
    gpu_pdev: String,
}

fn copy_dir(src: &Path, dst: &Path) -> io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let out = dst.join(entry.file_name());
        let ty = entry.file_type()?;
        if ty.is_dir() {
            copy_dir(&entry.path(), &out)?;
        } else if ty.is_file() {
            fs::copy(entry.path(), out)?;
        }
    }
    Ok(())
}

fn clk_tck() -> u64 {
    Command::new("getconf")
        .arg("CLK_TCK")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(100)
}

fn parse_proc_stat(text: &str) -> Option<(u32, u64, u64)> {
    let rparen = text.rfind(')')?;
    let fields: Vec<&str> = text.get(rparen + 2..)?.split_whitespace().collect();
    // fields[0] = state (field 3), [1] = ppid (4), [11] = utime (14), [12] = stime (15),
    // [13] = cutime (16), [14] = cstime (17)
    let ppid = fields.get(1)?.parse::<u32>().ok()?;
    let utime = fields.get(11)?.parse::<u64>().ok()?;
    let stime = fields.get(12)?.parse::<u64>().ok()?;
    let cutime = fields.get(13)?.parse::<u64>().ok()?;
    let cstime = fields.get(14)?.parse::<u64>().ok()?;
    Some((ppid, utime + stime, cutime + cstime))
}

fn process_tree(root: u32) -> Vec<u32> {
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut alive = HashSet::new();
    if let Ok(entries) = fs::read_dir("/proc") {
        for entry in entries.flatten() {
            if let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() {
                if let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) {
                    if let Some((ppid, _, _)) = parse_proc_stat(&stat) {
                        alive.insert(pid);
                        children.entry(ppid).or_default().push(pid);
                    }
                }
            }
        }
    }
    if !alive.contains(&root) {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut stack = vec![root];
    let mut seen = HashSet::new();
    while let Some(pid) = stack.pop() {
        if seen.insert(pid) {
            out.push(pid);
            if let Some(kids) = children.get(&pid) {
                stack.extend(kids);
            }
        }
    }
    out
}

fn parse_kib_field(line: &str) -> Option<u64> {
    let mut parts = line.split_whitespace();
    let _key = parts.next()?;
    let value = parts.next()?.parse::<u64>().ok()?;
    let unit = parts.next().unwrap_or("kB");
    let mult = match unit {
        "B" => 1,
        "kB" | "KiB" => 1024,
        "MB" | "MiB" => 1024 * 1024,
        "GB" | "GiB" => 1024 * 1024 * 1024,
        _ => return None,
    };
    Some(value.saturating_mul(mult))
}

fn parse_smaps_rollup(text: &str) -> MemSample {
    let mut sample = MemSample::default();
    for line in text.lines() {
        if line.starts_with("Pss:") {
            if let Some(b) = parse_kib_field(line) {
                sample.pss_bytes += b;
            }
        } else if line.starts_with("Private_Clean:") || line.starts_with("Private_Dirty:") {
            if let Some(b) = parse_kib_field(line) {
                sample.private_bytes += b;
            }
        }
    }
    sample
}

fn parse_drm_size(val: &str) -> Option<u64> {
    let mut parts = val.split_whitespace();
    let num = parts.next()?.parse::<u64>().ok()?;
    let unit = parts.next().unwrap_or("B");
    let mult = match unit {
        "B" => 1,
        "KiB" | "kB" => 1024,
        "MiB" | "MB" => 1024 * 1024,
        "GiB" | "GB" => 1024 * 1024 * 1024,
        _ => return None,
    };
    Some(num.saturating_mul(mult))
}

fn parse_drm_ns(val: &str) -> Option<u64> {
    let mut parts = val.split_whitespace();
    let num = parts.next()?.parse::<u64>().ok()?;
    let unit = parts.next().unwrap_or("ns");
    let mult = match unit {
        "ns" => 1,
        "us" => 1_000,
        "ms" => 1_000_000,
        "s" => 1_000_000_000,
        _ => return None,
    };
    Some(num.saturating_mul(mult))
}

fn parse_drm_fdinfo(text: &str) -> Option<(String, DrmSample)> {
    if !text.contains("drm-driver:") {
        return None;
    }
    let mut client_id = String::new();
    let mut sample = DrmSample::default();
    let mut resident_vram = None;
    let mut resident_gtt = None;
    let mut memory_vram = None;
    let mut memory_gtt = None;

    for line in text.lines() {
        let Some((key, raw)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let val = raw.trim();
        match key {
            "drm-driver" => sample.driver = val.to_owned(),
            "drm-client-id" => client_id = val.to_owned(),
            "drm-pdev" => sample.pdev = val.to_owned(),
            "drm-resident-vram" => resident_vram = parse_drm_size(val),
            "drm-resident-gtt" => resident_gtt = parse_drm_size(val),
            "drm-memory-vram" => memory_vram = parse_drm_size(val),
            "drm-memory-gtt" => memory_gtt = parse_drm_size(val),
            k if k.starts_with("drm-engine-") => {
                if let Some(ns) = parse_drm_ns(val) {
                    sample.engine_ns = sample.engine_ns.saturating_add(ns);
                }
            }
            _ => {}
        }
    }
    sample.vram_bytes = resident_vram.or(memory_vram).unwrap_or(0);
    sample.gtt_bytes = resident_gtt.or(memory_gtt).unwrap_or(0);
    let key = format!("{}:{}:{}", sample.driver, sample.pdev, client_id);
    Some((key, sample))
}

fn sample_tree(root: u32) -> TreeSample {
    let at = Instant::now();
    let pids = process_tree(root);
    let mut mem = MemSample::default();
    let mut cpu_ticks = 0u64;
    let mut drm = DrmSample::default();
    let mut seen_clients = HashSet::new();

    for &pid in &pids {
        if let Ok(smaps) = fs::read_to_string(format!("/proc/{pid}/smaps_rollup")) {
            let s = parse_smaps_rollup(&smaps);
            mem.pss_bytes += s.pss_bytes;
            mem.private_bytes += s.private_bytes;
        }
        if let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) {
            if let Some((_, self_ticks, child_ticks)) = parse_proc_stat(&stat) {
                cpu_ticks += self_ticks;
                if pid == root {
                    cpu_ticks += child_ticks;
                }
            }
        }
        if let Ok(entries) = fs::read_dir(format!("/proc/{pid}/fdinfo")) {
            for entry in entries.flatten() {
                if let Ok(text) = fs::read_to_string(entry.path()) {
                    if let Some((client_key, s)) = parse_drm_fdinfo(&text) {
                        if seen_clients.insert(client_key) {
                            drm.engine_ns += s.engine_ns;
                            drm.vram_bytes += s.vram_bytes;
                            drm.gtt_bytes += s.gtt_bytes;
                            if drm.driver.is_empty() {
                                drm.driver = s.driver;
                            }
                            if drm.pdev.is_empty() {
                                drm.pdev = s.pdev;
                            }
                        }
                    }
                }
            }
        }
    }

    TreeSample {
        at,
        processes: pids.len(),
        mem,
        cpu_ticks,
        drm,
    }
}

fn rustdian_call(socket: &Path, tool: &str, args_json: &str) -> io::Result<String> {
    let mut stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    let payload = format!(r#"{{"tool":"{tool}","args":{args_json}}}"#);
    writeln!(stream, "{payload}")?;
    stream.flush()?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line)?;
    Ok(line)
}

fn http_get_local(port: u16, path: &str) -> io::Result<String> {
    let mut stream = TcpStream::connect(("127.0.0.1", port))?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
    )?;
    stream.flush()?;
    let mut header = Vec::new();
    let mut b = [0u8; 1];
    while !header.ends_with(b"\r\n\r\n") {
        if stream.read(&mut b)? == 0 {
            break;
        }
        header.push(b[0]);
        if header.len() > 16384 {
            return Err(Error::other("Oversized HTTP header"));
        }
    }
    let head_str = String::from_utf8_lossy(&header);
    let content_len = head_str.lines().find_map(|line| {
        let (k, v) = line.split_once(':')?;
        if k.eq_ignore_ascii_case("content-length") {
            v.trim().parse::<usize>().ok()
        } else {
            None
        }
    });
    let mut body = Vec::new();
    if let Some(len) = content_len {
        body.resize(len, 0);
        stream.read_exact(&mut body)?;
    } else {
        let _ = stream.read_to_end(&mut body);
    }
    String::from_utf8(body).map_err(Error::other)
}

fn find_cdp_ws_path(json_list: &str) -> Option<String> {
    // Find the object containing `"url": "app://obsidian.md/index.html"` and extract its ws path.
    let marker = "app://obsidian.md/index.html";
    let pos = json_list.find(marker)?;
    // Look around this object for `"webSocketDebuggerUrl": "ws://127.0.0.1:PORT/devtools/page/..."`
    let block_start = json_list[..pos].rfind('{').unwrap_or(0);
    let block_end = json_list[pos..].find('}').map(|i| pos + i).unwrap_or(json_list.len());
    let obj = &json_list[block_start..block_end];
    let ws_key = "\"webSocketDebuggerUrl\"";
    let k = obj.find(ws_key)?;
    let rest = &obj[k + ws_key.len()..];
    let q1 = rest.find('"')? + 1;
    let rest = &rest[q1..];
    let q2 = rest.find('"')?;
    let url = &rest[..q2];
    let slash = url.find("/devtools/")?;
    Some(url[slash..].to_owned())
}

struct CdpClient {
    stream: TcpStream,
    next_id: u32,
}

impl CdpClient {
    fn connect(port: u16, ws_path: &str) -> io::Result<Self> {
        let mut stream = TcpStream::connect(("127.0.0.1", port))?;
        stream.set_read_timeout(Some(Duration::from_secs(3)))?;
        stream.set_write_timeout(Some(Duration::from_secs(3)))?;
        write!(
            stream,
            "GET {ws_path} HTTP/1.1\r\n\
             Host: 127.0.0.1:{port}\r\n\
             Upgrade: websocket\r\n\
             Connection: Upgrade\r\n\
             Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
             Sec-WebSocket-Version: 13\r\n\r\n"
        )?;
        stream.flush()?;
        let mut header = Vec::new();
        let mut buf = [0u8; 1];
        while !header.ends_with(b"\r\n\r\n") {
            stream.read_exact(&mut buf)?;
            header.push(buf[0]);
            if header.len() > 16384 {
                return Err(Error::other("Oversized WebSocket response header"));
            }
        }
        let head_str = String::from_utf8_lossy(&header);
        if !head_str.starts_with("HTTP/1.1 101") {
            return Err(Error::other(format!("WebSocket upgrade failed: {head_str}")));
        }
        Ok(Self { stream, next_id: 1 })
    }

    fn send_text(&mut self, text: &str) -> io::Result<()> {
        let bytes = text.as_bytes();
        let mut frame = Vec::with_capacity(bytes.len() + 14);
        frame.push(0x81); // FIN + text
        let mask = [0x12u8, 0x34, 0x56, 0x78];
        if bytes.len() < 126 {
            frame.push(0x80 | (bytes.len() as u8));
        } else if bytes.len() <= 65535 {
            frame.push(0x80 | 126);
            frame.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
        } else {
            frame.push(0x80 | 127);
            frame.extend_from_slice(&(bytes.len() as u64).to_be_bytes());
        }
        frame.extend_from_slice(&mask);
        for (i, b) in bytes.iter().enumerate() {
            frame.push(b ^ mask[i & 3]);
        }
        self.stream.write_all(&frame)?;
        self.stream.flush()
    }

    fn read_text(&mut self) -> io::Result<String> {
        loop {
            let mut hdr = [0u8; 2];
            self.stream.read_exact(&mut hdr)?;
            let opcode = hdr[0] & 0x0f;
            let masked = (hdr[1] & 0x80) != 0;
            let mut len = (hdr[1] & 0x7f) as u64;
            if len == 126 {
                let mut ext = [0u8; 2];
                self.stream.read_exact(&mut ext)?;
                len = u16::from_be_bytes(ext) as u64;
            } else if len == 127 {
                let mut ext = [0u8; 8];
                self.stream.read_exact(&mut ext)?;
                len = u64::from_be_bytes(ext);
            }
            let mask = if masked {
                let mut m = [0u8; 4];
                self.stream.read_exact(&mut m)?;
                Some(m)
            } else {
                None
            };
            let mut payload = vec![0u8; len as usize];
            self.stream.read_exact(&mut payload)?;
            if let Some(m) = mask {
                for (i, b) in payload.iter_mut().enumerate() {
                    *b ^= m[i & 3];
                }
            }
            if opcode == 0x01 {
                return String::from_utf8(payload).map_err(Error::other);
            } else if opcode == 0x08 {
                return Err(Error::other("WebSocket closed"));
            }
        }
    }

    fn eval(&mut self, expr: &str) -> io::Result<String> {
        let id = self.next_id;
        self.next_id += 1;
        let escaped = expr
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n");
        let msg = format!(
            r#"{{"id":{id},"method":"Runtime.evaluate","params":{{"expression":"{escaped}","awaitPromise":true,"returnByValue":true}}}}"#
        );
        self.send_text(&msg)?;
        let id_needle = format!(r#""id":{id}"#);
        loop {
            let resp = self.read_text()?;
            if resp.contains(&id_needle) {
                return Ok(resp);
            }
        }
    }
}

fn spawn_rustdian(cfg: &Config, root: &Path) -> io::Result<ManagedApp> {
    let sock = root.join("rustdian.sock");
    let _ = fs::remove_file(&sock);
    let mut cmd = Command::new(&cfg.rustdian);
    cmd.arg("--control")
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("XDG_DATA_HOME", root.join("data"))
        .env("XDG_CACHE_HOME", root.join("cache"))
        .env("RUSTDIAN_CONTROL", &sock)
        .env("DRI_PRIME", "0")
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if cfg.vulkan_icd.is_file() {
        cmd.env("VK_DRIVER_FILES", &cfg.vulkan_icd);
    }
    Ok(ManagedApp { child: cmd.spawn()? })
}

fn spawn_obsidian(cfg: &Config, root: &Path, port: u16) -> io::Result<ManagedApp> {
    let mut cmd = Command::new(&cfg.electron);
    cmd.args([
        cfg.obsidian_asar.to_string_lossy().as_ref(),
        &format!("--user-data-dir={}", root.join("profile").display()),
        "--ozone-platform=wayland",
        &format!("--remote-debugging-port={port}"),
        "--remote-debugging-address=127.0.0.1",
    ])
    .env("DRI_PRIME", "0")
    .stdout(Stdio::null())
    .stderr(Stdio::null());
    Ok(ManagedApp { child: cmd.spawn()? })
}

fn wait_rustdian_ready(app: &mut ManagedApp, sock: &Path, t0: Instant) -> io::Result<(f64, String)> {
    let deadline = t0 + Duration::from_secs(READY_TIMEOUT_SECS);
    while Instant::now() < deadline {
        if let Some(status) = app.child.try_wait()? {
            return Err(Error::other(format!("Rustdian exited early: {status}")));
        }
        if sock.exists() {
            if let Ok(resp) = rustdian_call(sock, "state", "{}") {
                if resp.contains("\"ok\"") && resp.contains("Atlas austral") {
                    return Ok((t0.elapsed().as_secs_f64() * 1000.0, resp));
                }
            }
        }
        thread::sleep(Duration::from_millis(5));
    }
    Err(Error::other("Rustdian timed out waiting for control socket"))
}

fn wait_obsidian_ready(app: &mut ManagedApp, port: u16, t0: Instant) -> io::Result<(f64, String)> {
    let deadline = t0 + Duration::from_secs(READY_TIMEOUT_SECS);
    let mut cdp: Option<CdpClient> = None;
    let mut last_state = String::from("no contact");
    while Instant::now() < deadline {
        if let Some(status) = app.child.try_wait()? {
            return Err(Error::other(format!("Obsidian exited early: {status}")));
        }
        if cdp.is_none() {
            match http_get_local(port, "/json/list") {
                Ok(list) => match find_cdp_ws_path(&list) {
                    Some(ws_path) => match CdpClient::connect(port, &ws_path) {
                        Ok(client) => {
                            last_state = format!("connected {ws_path}");
                            cdp = Some(client);
                        }
                        Err(e) => last_state = format!("ws connect err: {e}"),
                    },
                    None => last_state = format!("no obsidian target in: {}", &list[..list.len().min(200)]),
                },
                Err(e) => last_state = format!("http err: {e}"),
            }
        }
        if let Some(client) = cdp.as_mut() {
            let expr = "(() => { const a = window.app; if (!a || !a.workspace || !a.workspace.layoutReady) return ''; const f = a.workspace.getActiveFile && a.workspace.getActiveFile(); return f ? ('READY:' + f.path) : 'READY:none'; })()";
            match client.eval(expr) {
                Ok(resp) => {
                    if resp.contains("READY:") {
                        return Ok((t0.elapsed().as_secs_f64() * 1000.0, resp));
                    }
                    last_state = format!("eval resp: {}", &resp[..resp.len().min(240)]);
                }
                Err(e) => {
                    last_state = format!("eval err: {e}");
                    cdp = None;
                }
            }
        }
        thread::sleep(Duration::from_millis(10));
    }
    Err(Error::other(format!(
        "Obsidian timed out waiting for layoutReady (last: {last_state})"
    )))
}

fn setup_rustdian_env(cfg: &Config, root: &Path) -> io::Result<()> {
    let vault = root.join("Atlas austral");
    copy_dir(&cfg.vault, &vault)?;
    fs::create_dir_all(root.join("config/rustdian"))?;
    fs::write(
        root.join("config/rustdian/config.json"),
        format!(
            r#"{{"last_vault":"{}","settings":{{"color_scheme":"dark"}}}}"#,
            vault.display()
        ),
    )?;
    // Warm-up once: open Cielo de invierno.md and let Rustdian save workspace + shader cache.
    let sock = root.join("rustdian.sock");
    let t0 = Instant::now();
    let mut app = spawn_rustdian(cfg, root)?;
    let _ = wait_rustdian_ready(&mut app, &sock, t0)?;
    let open_args = format!(r#"{{"path":"{NOTE_PATH}"}}"#);
    let _ = rustdian_call(&sock, "open", &open_args)?;
    thread::sleep(Duration::from_millis(1800));
    let state = rustdian_call(&sock, "state", "{}")?;
    if !state.contains(NOTE_PATH) {
        return Err(Error::other(format!(
            "Rustdian warm-up did not open {NOTE_PATH}: {state}"
        )));
    }
    app.stop();
    thread::sleep(Duration::from_millis(500));
    Ok(())
}

fn setup_obsidian_env(cfg: &Config, root: &Path, port: u16) -> io::Result<()> {
    let vault = root.join("Atlas austral");
    copy_dir(&cfg.vault, &vault)?;
    fs::create_dir_all(root.join("profile"))?;
    fs::write(
        root.join("profile/obsidian.json"),
        format!(
            r#"{{"updateDisabled":true,"vaults":{{"aaaaaaaaaaaaaaaa":{{"path":"{}","ts":1700000000000,"open":true}}}}}}"#,
            vault.display()
        ),
    )?;
    fs::write(
        root.join("profile/aaaaaaaaaaaaaaaa.json"),
        r#"{"x":0,"y":0,"width":1360,"height":860}"#,
    )?;
    fs::write(
        vault.join(".obsidian/appearance.json"),
        r#"{"theme":"obsidian"}"#,
    )?;
    // Warm-up once: open Cielo de invierno.md and let Obsidian persist workspace + cache.
    let t0 = Instant::now();
    let mut app = spawn_obsidian(cfg, root, port)?;
    let _ = wait_obsidian_ready(&mut app, port, t0)?;
    let list = http_get_local(port, "/json/list")?;
    let ws = find_cdp_ws_path(&list).ok_or_else(|| Error::other("CDP target disappeared"))?;
    let mut cdp = CdpClient::connect(port, &ws)?;
    let open_js = format!(
        "(async () => {{ await app.workspace.openLinkText('{NOTE_PATH}', '', false); await app.workspace.requestSaveLayout(); return app.workspace.getActiveFile()?.path || ''; }})()"
    );
    let res = cdp.eval(&open_js)?;
    if !res.contains(NOTE_PATH) {
        return Err(Error::other(format!(
            "Obsidian warm-up did not open {NOTE_PATH}: {res}"
        )));
    }
    thread::sleep(Duration::from_millis(2000));
    app.stop();
    thread::sleep(Duration::from_millis(500));
    Ok(())
}

fn measure_run(
    mut app: ManagedApp,
    startup_ms: f64,
    t0: Instant,
    hz: u64,
) -> io::Result<RunResult> {
    let settle_target = t0 + Duration::from_secs(SETTLE_SECS);
    if let Some(rem) = settle_target.checked_duration_since(Instant::now()) {
        thread::sleep(rem);
    }
    let a = sample_tree(app.pid());
    if a.processes == 0 {
        return Err(Error::other("App exited before settle sample"));
    }

    thread::sleep(Duration::from_secs(IDLE_WINDOW_SECS));
    let b = sample_tree(app.pid());
    if b.processes == 0 {
        return Err(Error::other("App exited before idle sample"));
    }

    let wall_secs = b.at.duration_since(a.at).as_secs_f64();
    let wall_ns = b.at.duration_since(a.at).as_nanos() as f64;
    let cpu_a_secs = a.cpu_ticks as f64 / hz as f64;
    let cpu_b_secs = b.cpu_ticks as f64 / hz as f64;
    let cpu_idle_pct = ((cpu_b_secs - cpu_a_secs).max(0.0) / wall_secs) * 100.0;
    let gpu_idle_pct = (b.drm.engine_ns.saturating_sub(a.drm.engine_ns) as f64 / wall_ns) * 100.0;

    app.stop();
    thread::sleep(Duration::from_millis(800));

    let mib = |bytes: u64| bytes as f64 / 1_048_576.0;
    Ok(RunResult {
        startup_ms,
        processes: b.processes,
        ram_pss_mib: mib(b.mem.pss_bytes),
        ram_private_mib: mib(b.mem.private_bytes),
        cpu_startup_ms: cpu_a_secs * 1000.0,
        cpu_idle_pct,
        gpu_startup_ms: a.drm.engine_ns as f64 / 1_000_000.0,
        gpu_idle_pct,
        gpu_vram_mib: mib(b.drm.vram_bytes),
        gpu_gtt_mib: mib(b.drm.gtt_bytes),
        gpu_driver: b.drm.driver,
        gpu_pdev: b.drm.pdev,
    })
}

fn stats(values: &[f64]) -> (f64, f64, f64) {
    let mut s = values.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    let n = s.len();
    let median = if n % 2 == 1 {
        s[n / 2]
    } else {
        (s[n / 2 - 1] + s[n / 2]) / 2.0
    };
    (median, s[0], s[n - 1])
}

fn print_summary(obs: &[RunResult], rus: &[RunResult]) {
    let metric = |label: &str, unit: &str, f: fn(&RunResult) -> f64| {
        let ov: Vec<f64> = obs.iter().map(f).collect();
        let rv: Vec<f64> = rus.iter().map(f).collect();
        let (om, omin, omax) = stats(&ov);
        let (rm, rmin, rmax) = stats(&rv);
        println!(
            "{label:<32} | {om:7.1} {unit:<4} ({omin:6.1}-{omax:6.1}) | {rm:7.1} {unit:<4} ({rmin:6.1}-{rmax:6.1})"
        );
    };

    println!("\n=== SUMMARY (median and min-max across {} runs) ===", obs.len());
    println!(
        "{:<32} | {:^28} | {:^28}",
        "Metric", "Obsidian", "Rustdian"
    );
    println!("{}", "-".repeat(94));
    metric("Startup to ready note", "ms", |r| r.startup_ms);
    metric("RAM total PSS (process tree)", "MiB", |r| r.ram_pss_mib);
    metric("RAM private (process tree)", "MiB", |r| r.ram_private_mib);
    metric("Processes (idle)", "cnt", |r| r.processes as f64);
    metric("CPU time startup+settle (5s)", "ms", |r| r.cpu_startup_ms);
    metric("CPU usage idle (10s, 1 core)", "%", |r| r.cpu_idle_pct);
    metric("GPU time startup+settle (5s)", "ms", |r| r.gpu_startup_ms);
    metric("GPU usage idle (10s)", "%", |r| r.gpu_idle_pct);
    metric("GPU resident VRAM", "MiB", |r| r.gpu_vram_mib);
    metric("GPU resident GTT", "MiB", |r| r.gpu_gtt_mib);
    metric("GPU resident total (VRAM+GTT)", "MiB", |r| {
        r.gpu_vram_mib + r.gpu_gtt_mib
    });
    if let (Some(o), Some(r)) = (obs.first(), rus.first()) {
        println!(
            "\nDRM device: Obsidian={} ({}), Rustdian={} ({})",
            o.gpu_driver, o.gpu_pdev, r.gpu_driver, r.gpu_pdev
        );
    }
}

fn parse_args() -> io::Result<Config> {
    let mut cfg = Config::default();
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        let next = |args: &mut std::iter::Skip<env::Args>, flag: &str| -> io::Result<String> {
            args.next()
                .ok_or_else(|| Error::other(format!("Missing value for {flag}")))
        };
        match arg.as_str() {
            "--runs" => {
                cfg.runs = next(&mut args, "--runs")?
                    .parse()
                    .map_err(|_| Error::other("Invalid --runs"))?;
                if cfg.runs == 0 {
                    return Err(Error::other("--runs must be >= 1"));
                }
            }
            "--obsidian-asar" => cfg.obsidian_asar = PathBuf::from(next(&mut args, "--obsidian-asar")?),
            "--electron" => cfg.electron = PathBuf::from(next(&mut args, "--electron")?),
            "--rustdian" => cfg.rustdian = PathBuf::from(next(&mut args, "--rustdian")?),
            "--vault" => cfg.vault = PathBuf::from(next(&mut args, "--vault")?),
            "--vulkan-icd" => cfg.vulkan_icd = PathBuf::from(next(&mut args, "--vulkan-icd")?),
            _ => {
                return Err(Error::other(
                    "usage: bench [--runs N] [--obsidian-asar PATH] [--electron PATH] [--rustdian PATH] [--vault PATH] [--vulkan-icd PATH]",
                ));
            }
        }
    }
    Ok(cfg)
}

fn main() -> io::Result<()> {
    let cfg = parse_args()?;
    for (label, path) in [
        ("Obsidian asar", &cfg.obsidian_asar),
        ("Electron binary", &cfg.electron),
        ("Rustdian binary", &cfg.rustdian),
    ] {
        if !path.is_file() {
            return Err(Error::other(format!("Missing {label}: {}", path.display())));
        }
    }
    if !cfg.vault.is_dir() {
        return Err(Error::other(format!("Missing vault: {}", cfg.vault.display())));
    }

    let hz = clk_tck();
    let base = PathBuf::from(format!("/tmp/rustdian-bench-{}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&base)?;
    let _guard = TempDir(base.clone());
    let r_dir = base.join("rustdian");
    let o_dir = base.join("obsidian");
    fs::create_dir_all(&r_dir)?;
    fs::create_dir_all(&o_dir)?;

    let base_port: u16 = 9450;
    println!("Warming up isolated Rustdian profile on Atlas austral...");
    setup_rustdian_env(&cfg, &r_dir)?;
    println!("Warming up isolated Obsidian profile on Atlas austral...");
    setup_obsidian_env(&cfg, &o_dir, base_port)?;

    let mut obs_results = Vec::with_capacity(cfg.runs);
    let mut rus_results = Vec::with_capacity(cfg.runs);

    for i in 0..cfg.runs {
        // Alternate order each iteration to avoid systematic ordering bias.
        let rustdian_first = i % 2 == 0;
        let order = if rustdian_first {
            ["rustdian", "obsidian"]
        } else {
            ["obsidian", "rustdian"]
        };
        for which in order {
            match which {
                "rustdian" => {
                    let t0 = Instant::now();
                    let mut app = spawn_rustdian(&cfg, &r_dir)?;
                    let (startup_ms, state) =
                        wait_rustdian_ready(&mut app, &r_dir.join("rustdian.sock"), t0)?;
                    if !state.contains(NOTE_PATH) {
                        return Err(Error::other(format!(
                            "Run {}: Rustdian did not reopen {NOTE_PATH}",
                            i + 1
                        )));
                    }
                    let res = measure_run(app, startup_ms, t0, hz)?;
                    println!(
                        "Run {}/{} Rustdian : startup={:6.1}ms  PSS={:6.1}MiB  procs={}  CPU(5s)={:6.0}ms  CPU(idle)={:4.2}%  GPU(5s)={:5.1}ms  GPU(idle)={:4.2}%  VRAM={:5.1}MiB  GTT={:5.1}MiB",
                        i + 1,
                        cfg.runs,
                        res.startup_ms,
                        res.ram_pss_mib,
                        res.processes,
                        res.cpu_startup_ms,
                        res.cpu_idle_pct,
                        res.gpu_startup_ms,
                        res.gpu_idle_pct,
                        res.gpu_vram_mib,
                        res.gpu_gtt_mib,
                    );
                    rus_results.push(res);
                }
                _ => {
                    let port = base_port + 1 + (i as u16);
                    let t0 = Instant::now();
                    let mut app = spawn_obsidian(&cfg, &o_dir, port)?;
                    let (startup_ms, state) = wait_obsidian_ready(&mut app, port, t0)?;
                    if !state.contains(NOTE_PATH) {
                        return Err(Error::other(format!(
                            "Run {}: Obsidian did not reopen {NOTE_PATH}: {state}",
                            i + 1
                        )));
                    }
                    let res = measure_run(app, startup_ms, t0, hz)?;
                    println!(
                        "Run {}/{} Obsidian : startup={:6.1}ms  PSS={:6.1}MiB  procs={}  CPU(5s)={:6.0}ms  CPU(idle)={:4.2}%  GPU(5s)={:5.1}ms  GPU(idle)={:4.2}%  VRAM={:5.1}MiB  GTT={:5.1}MiB",
                        i + 1,
                        cfg.runs,
                        res.startup_ms,
                        res.ram_pss_mib,
                        res.processes,
                        res.cpu_startup_ms,
                        res.cpu_idle_pct,
                        res.gpu_startup_ms,
                        res.gpu_idle_pct,
                        res.gpu_vram_mib,
                        res.gpu_gtt_mib,
                    );
                    obs_results.push(res);
                }
            }
        }
    }

    print_summary(&obs_results, &rus_results);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_proc_stat_with_spaces_in_comm() {
        let line = "1234 (Web Content (1)) S 42 1234 1234 0 -1 4194304 0 0 0 0 150 35 10 5 20 0 1 0 999";
        let (ppid, self_ticks, child_ticks) = parse_proc_stat(line).unwrap();
        assert_eq!(ppid, 42);
        assert_eq!(self_ticks, 185);
        assert_eq!(child_ticks, 15);
    }

    #[test]
    fn parses_smaps_rollup_bytes() {
        let text = "\
5555-7fff ---p 00000000 00:00 0 [rollup]
Rss:              204800 kB
Pss:              102400 kB
Private_Clean:      2048 kB
Private_Dirty:     90112 kB
";
        let m = parse_smaps_rollup(text);
        assert_eq!(m.pss_bytes, 102400 * 1024);
        assert_eq!(m.private_bytes, (2048 + 90112) * 1024);
    }

    #[test]
    fn parses_drm_fdinfo_mixed_units_and_engines() {
        let text = "\
pos:\t0
drm-driver:\tamdgpu
drm-client-id:\t42
drm-pdev:\t0000:65:00.0
drm-resident-gtt:\t2 MiB
drm-resident-vram:\t512 KiB
drm-engine-gfx:\t11000000 ns
drm-engine-compute:\t2500000 ns
";
        let (key, s) = parse_drm_fdinfo(text).unwrap();
        assert_eq!(key, "amdgpu:0000:65:00.0:42");
        assert_eq!(s.gtt_bytes, 2 * 1024 * 1024);
        assert_eq!(s.vram_bytes, 512 * 1024);
        assert_eq!(s.engine_ns, 13_500_000);
    }

    #[test]
    fn computes_median_and_extrema() {
        let (med, min, max) = stats(&[30.0, 10.0, 50.0, 20.0, 40.0]);
        assert_eq!((med, min, max), (30.0, 10.0, 50.0));
        let (med2, min2, max2) = stats(&[40.0, 10.0, 20.0, 30.0]);
        assert_eq!((med2, min2, max2), (25.0, 10.0, 40.0));
    }

    #[test]
    fn extracts_cdp_websocket_path() {
        let sample = r#"[{"type":"page","url":"app://obsidian.md/index.html","webSocketDebuggerUrl":"ws://127.0.0.1:9450/devtools/page/ABC123"}]"#;
        assert_eq!(
            find_cdp_ws_path(sample).as_deref(),
            Some("/devtools/page/ABC123")
        );
    }
}
