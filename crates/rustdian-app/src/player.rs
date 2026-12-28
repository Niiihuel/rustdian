//! Plays a sound or a video with libmpv, away from the thread of the window (Fase 2 spec, «Audio y video»).

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use mpv::{Bell, Event, Mpv, Screen};

const OPTIONS: &[(&str, &str)] = &[
    ("config", "no"),
    ("load-scripts", "no"),
    ("ytdl", "no"),
    ("osd-level", "0"),
    ("sid", "no"),
    ("sub-auto", "no"),
    ("audio-file-auto", "no"),
    // The cover of a song is not a video.
    ("audio-display", "no"),
    ("hwdec", "auto-copy"),
    ("audio-client-name", "rustdian"),
    // Test playback with libmpv's clock even on hosts without a sound server.
    #[cfg(test)]
    ("ao", "null"),
    // Without a sound device it goes on in silence.
    ("audio-fallback-to-null", "yes"),
    ("video-timing-offset", "0"),
    // It stays on its last picture.
    ("keep-open", "yes"),
    ("pause", "yes"),
    ("hr-seek", "yes"),
    ("volume-max", "100"),
];
/// How often the place is read while it plays, and while it does not: then its orders wake it.
const TICK: Duration = Duration::from_millis(80);
const REST: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Order {
    /// At the end it starts again.
    Pause(bool),
    Seek(f64),
    Volume(f64),
    Mute(bool),
    Speed(f64),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Now {
    pub loaded: bool,
    pub failed: Option<String>,
    pub paused: bool,
    /// From an order until it is there.
    pub seeking: bool,
    pub at: f64,
    pub length: f64,
    /// The size of its picture; a sound has none.
    pub shape: Option<(f64, f64)>,
    pub sound: bool,
    /// From 0 to 1.
    pub volume: f64,
    pub muted: bool,
    pub speed: f64,
}

/// A picture as GPUI wants it.
pub struct Picture {
    pub size: (u16, u16),
    pub pixels: Vec<u8>,
}

#[derive(Default)]
struct Shared {
    now: Mutex<Option<Now>>,
    picture: Mutex<Option<Picture>>,
    /// The size to draw in, as `width << 16 | height`.
    room: AtomicU32,
    over: AtomicBool,
    orders: Arc<Bell>,
    frames: Arc<Bell>,
}

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the window keeps of one that plays; without it, it ends.
pub struct Player {
    shared: Arc<Shared>,
    orders: Sender<Order>,
    asked: Instant,
}

impl Drop for Player {
    fn drop(&mut self) {
        self.shared.over.store(true, Ordering::Release);
        self.shared.orders.ring();
        self.shared.frames.ring();
    }
}

impl Player {
    pub fn new(path: &Path) -> Self {
        let shared: Arc<Shared> = Arc::default();
        let (orders, received) = channel();
        let (own, path) = (shared.clone(), path.to_path_buf());
        std::thread::spawn(move || {
            let failed = match path.to_str() {
                Some(path) => run(&own, &received, path).err().map(|error| error.to_string()),
                None => Some("su nombre no se puede leer".to_owned()),
            };
            if failed.is_some() {
                let mut now = lock(&own.now);
                let last = now.take().unwrap_or_else(start);
                *now = Some(Now { failed, paused: true, seeking: false, ..last });
            }
        });
        Self { shared, orders, asked: Instant::now() }
    }

    pub fn now(&self) -> Now {
        lock(&self.shared.now).clone().unwrap_or_else(start)
    }

    pub fn order(&mut self, order: Order) {
        self.asked = Instant::now();
        // One that failed does not listen.
        let _ = self.orders.send(order);
        self.shared.orders.ring();
    }

    /// The picture drawn since the last time.
    pub fn picture(&self) -> Option<Picture> {
        lock(&self.shared.picture).take()
    }

    pub fn draw_in(&self, width: u16, height: u16) {
        let room = u32::from(width) << 16 | u32::from(height);
        if self.shared.room.swap(room, Ordering::AcqRel) != room {
            self.shared.frames.ring();
        }
    }

    /// Whether what it shows can change by itself.
    pub fn is_busy(&self) -> bool {
        let now = self.now();
        now.failed.is_none() && (!now.loaded || !now.paused || now.seeking || self.asked.elapsed() < Duration::from_millis(400))
    }
}

fn start() -> Now {
    Now { loaded: false, failed: None, paused: true, seeking: false, at: 0., length: 0., shape: None, sound: true, volume: 1., muted: false, speed: 1. }
}

fn run(shared: &Arc<Shared>, orders: &Receiver<Order>, path: &str) -> Result<(), mpv::Error> {
    let mut mpv = Mpv::new(OPTIONS, shared.orders.clone())?;
    let screen = mpv.screen(shared.frames.clone())?;
    let drawn = shared.clone();
    std::thread::spawn(move || draw(screen, &drawn));
    mpv.command(&["loadfile", path])?;
    let mut now = start();
    loop {
        if shared.over.load(Ordering::Acquire) {
            return Ok(());
        }
        let mut goal = None;
        loop {
            match orders.try_recv() {
                Ok(Order::Seek(to)) => goal = Some(to),
                Ok(Order::Pause(paused)) => {
                    if !paused && mpv.flag("eof-reached") {
                        goal = Some(0.);
                    }
                    mpv.set("pause", if paused { "yes" } else { "no" })?;
                }
                // What is asked too early changes nothing.
                Ok(Order::Volume(volume)) => drop(mpv.set("volume", &format!("{:.0}", volume * 100.))),
                Ok(Order::Mute(muted)) => drop(mpv.set("mute", if muted { "yes" } else { "no" })),
                Ok(Order::Speed(speed)) => drop(mpv.set("speed", &speed.to_string())),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Ok(()),
            }
        }
        if let Some(to) = goal.filter(|_| now.loaded) {
            now.at = to;
            now.seeking = mpv.command(&["seek", &format!("{to:.3}"), "absolute"]).is_ok();
        }
        while let Some(event) = mpv.event() {
            match event {
                Event::Loaded => now.loaded = true,
                Event::Restarted => now.seeking = false,
                Event::Ended(how) => return how,
                Event::Closed => return Ok(()),
            }
        }
        now.paused = mpv.flag("pause");
        now.length = mpv.number("duration").unwrap_or(0.);
        if !now.seeking {
            now.at = mpv.number("time-pos").unwrap_or(now.at);
        }
        if mpv.flag("eof-reached") {
            now.at = now.length;
        }
        if let (Some(width), Some(height)) = (mpv.number("dwidth"), mpv.number("dheight")) {
            now.shape = Some((width, height)).filter(|(width, height)| *width > 0. && *height > 0.);
        }
        if now.loaded {
            now.sound = mpv.text("aid").is_some_and(|track| track != "no");
        }
        now.volume = mpv.number("volume").map_or(1., |volume| volume / 100.);
        now.muted = mpv.flag("mute");
        now.speed = mpv.number("speed").unwrap_or(1.);
        *lock(&shared.now) = Some(now.clone());
        shared.orders.wait(if now.loaded && now.paused && !now.seeking { REST } else { TICK });
    }
}

fn draw(mut screen: Screen, shared: &Shared) {
    let mut last = 0;
    while !shared.over.load(Ordering::Acquire) {
        let new = screen.wait(REST);
        let room = shared.room.load(Ordering::Acquire);
        // Before it is known where it goes, a small one keeps the video going.
        let (width, height) = if room == 0 { (16, 16) } else { ((room >> 16) as u16, room as u16) };
        if !new && room == last {
            continue;
        }
        last = room;
        if let Ok(pixels) = screen.draw(width, height)
            && room != 0
        {
            *lock(&shared.picture) = Some(Picture { size: (width, height), pixels });
        }
    }
}

/// `0:07`, or `1:02:03` in what lasts hours.
pub fn clock(seconds: f64) -> String {
    let whole = seconds.max(0.) as u64;
    let (hours, minutes, seconds) = (whole / 3600, whole / 60 % 60, whole % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes}:{seconds:02}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn until(player: &Player, what: impl Fn(&Now) -> bool) -> Now {
        let since = Instant::now();
        loop {
            let now = player.now();
            if what(&now) {
                return now;
            }
            assert!(since.elapsed() < Duration::from_secs(10), "it stays in {now:?}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// A second of silence.
    fn silence() -> Vec<u8> {
        let rate = 8000_u32;
        let mut wav = b"RIFF".to_vec();
        wav.extend((36 + rate).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16_u32.to_le_bytes());
        for word in [1_u16, 1] {
            wav.extend(word.to_le_bytes());
        }
        wav.extend(rate.to_le_bytes());
        wav.extend(rate.to_le_bytes());
        for word in [1_u16, 8] {
            wav.extend(word.to_le_bytes());
        }
        wav.extend(b"data");
        wav.extend(rate.to_le_bytes());
        wav.resize(wav.len() + rate as usize, 128);
        wav
    }

    #[test]
    fn a_sound_waits_is_moved_and_stops_at_its_end() {
        let file = std::env::temp_dir().join(format!("rustdian-silence-{}.wav", std::process::id()));
        std::fs::write(&file, silence()).unwrap();
        let mut player = Player::new(&file);
        let now = until(&player, |now| now.loaded && now.length > 0.);
        assert!(now.paused && now.sound && now.shape.is_none() && (now.length - 1.).abs() < 0.05);
        player.order(Order::Mute(true));
        player.order(Order::Seek(0.5));
        until(&player, |now| !now.seeking && now.muted && (now.at - 0.5).abs() < 0.05);
        player.order(Order::Pause(false));
        until(&player, |now| now.paused && now.at == now.length);
        std::fs::remove_file(file).unwrap();
        let lost = Player::new(Path::new("/no/existe.mp3"));
        until(&lost, |now| now.failed.is_some());
        assert!(!lost.is_busy());
    }

    #[test]
    fn the_clock_has_hours_only_when_needed() {
        assert_eq!([0., 67.9, 3723.].map(clock), ["0:00", "1:07", "1:02:03"]);
    }
}
