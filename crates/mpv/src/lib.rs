//! The part of libmpv that rustdian uses, behind a safe interface: [`Mpv`]
//! plays a video and [`Screen`] draws its frames in memory.
//!
//! Each goes in a thread of its own, as `render.h` asks for: one that draws
//! must never wait for one that gives orders.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::fmt;
use std::ptr::{self, NonNull};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

/// The functions, from `mpv/client.h` and `mpv/render.h` (client API 2.x).
mod sys {
    use std::ffi::{c_char, c_int, c_void};

    #[repr(C)]
    pub struct Handle {
        _opaque: [u8; 0],
    }
    #[repr(C)]
    pub struct Render {
        _opaque: [u8; 0],
    }
    #[repr(C)]
    pub struct Event {
        pub id: c_int,
        pub error: c_int,
        pub reply: u64,
        pub data: *mut c_void,
    }
    /// The start of `mpv_event_end_file`.
    #[repr(C)]
    pub struct EndFile {
        pub reason: c_int,
        pub error: c_int,
    }
    #[repr(C)]
    pub struct Param {
        pub kind: c_int,
        pub data: *mut c_void,
    }

    pub const EVENT_NONE: c_int = 0;
    pub const EVENT_SHUTDOWN: c_int = 1;
    pub const EVENT_END_FILE: c_int = 7;
    pub const EVENT_FILE_LOADED: c_int = 8;
    pub const EVENT_PLAYBACK_RESTART: c_int = 21;
    pub const END_EOF: c_int = 0;
    pub const END_ERROR: c_int = 4;
    pub const FORMAT_FLAG: c_int = 3;
    pub const FORMAT_DOUBLE: c_int = 5;
    pub const PARAM_API_TYPE: c_int = 1;
    pub const PARAM_BLOCK_FOR_TARGET_TIME: c_int = 12;
    pub const PARAM_SW_SIZE: c_int = 17;
    pub const PARAM_SW_FORMAT: c_int = 18;
    pub const PARAM_SW_STRIDE: c_int = 19;
    pub const PARAM_SW_POINTER: c_int = 20;
    pub const UPDATE_FRAME: u64 = 1;

    pub type Callback = unsafe extern "C" fn(*mut c_void);

    /// Dynamically resolved entry points into `libmpv`.
    pub struct Api {
        pub mpv_error_string: unsafe extern "C" fn(c_int) -> *const c_char,
        pub mpv_free: unsafe extern "C" fn(*mut c_void),
        pub mpv_create: unsafe extern "C" fn() -> *mut Handle,
        pub mpv_initialize: unsafe extern "C" fn(*mut Handle) -> c_int,
        pub mpv_terminate_destroy: unsafe extern "C" fn(*mut Handle),
        pub mpv_set_option_string:
            unsafe extern "C" fn(*mut Handle, *const c_char, *const c_char) -> c_int,
        pub mpv_set_property_string:
            unsafe extern "C" fn(*mut Handle, *const c_char, *const c_char) -> c_int,
        pub mpv_get_property_string:
            unsafe extern "C" fn(*mut Handle, *const c_char) -> *mut c_char,
        pub mpv_get_property:
            unsafe extern "C" fn(*mut Handle, *const c_char, c_int, *mut c_void) -> c_int,
        pub mpv_command: unsafe extern "C" fn(*mut Handle, *mut *const c_char) -> c_int,
        pub mpv_wait_event: unsafe extern "C" fn(*mut Handle, f64) -> *mut Event,
        pub mpv_set_wakeup_callback:
            unsafe extern "C" fn(*mut Handle, Option<Callback>, *mut c_void),
        pub mpv_render_context_create:
            unsafe extern "C" fn(*mut *mut Render, *mut Handle, *mut Param) -> c_int,
        pub mpv_render_context_set_update_callback:
            unsafe extern "C" fn(*mut Render, Option<Callback>, *mut c_void),
        pub mpv_render_context_update: unsafe extern "C" fn(*mut Render) -> u64,
        pub mpv_render_context_render: unsafe extern "C" fn(*mut Render, *mut Param) -> c_int,
        pub mpv_render_context_free: unsafe extern "C" fn(*mut Render),
    }

    #[cfg(unix)]
    mod dynamic {
        use super::Api;
        use std::ffi::{CStr, c_char, c_int, c_void};
        use std::sync::OnceLock;

        #[cfg(target_os = "macos")]
        const RTLD_FLAGS: c_int = 0x1 | 0x4; // RTLD_LAZY | RTLD_LOCAL
        #[cfg(not(target_os = "macos"))]
        const RTLD_FLAGS: c_int = 0x1; // RTLD_LAZY | RTLD_LOCAL

        #[cfg(target_os = "macos")]
        const CANDIDATES: &[&CStr] = &[c"libmpv.2.dylib", c"libmpv.1.dylib", c"libmpv.dylib"];
        #[cfg(not(target_os = "macos"))]
        const CANDIDATES: &[&CStr] = &[c"libmpv.so.2", c"libmpv.so.1", c"libmpv.so"];

        unsafe extern "C" {
            fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
            fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
            fn dlerror() -> *const c_char;
        }

        fn last_dlerror() -> String {
            // SAFETY: `dlerror` returns either null or a valid NUL-terminated error message.
            let ptr = unsafe { dlerror() };
            if ptr.is_null() {
                "unknown dynamic loader error".to_owned()
            } else {
                // SAFETY: non-null string returned by `dlerror`.
                unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned()
            }
        }

        unsafe fn load_sym<T: Copy>(handle: *mut c_void, name: &CStr) -> Result<T, String> {
            // Clear any previous error before resolving.
            let _ = unsafe { dlerror() };
            let ptr = unsafe { dlsym(handle, name.as_ptr()) };
            if ptr.is_null() {
                return Err(format!(
                    "missing symbol {}: {}",
                    name.to_string_lossy(),
                    last_dlerror()
                ));
            }
            // SAFETY: caller ensures `T` matches the exact C function pointer signature in mpv/client.h & render.h.
            Ok(unsafe { std::mem::transmute_copy(&ptr) })
        }

        fn open_libmpv() -> Result<Api, String> {
            let mut last_err = String::new();
            let mut handle = std::ptr::null_mut();
            for candidate in CANDIDATES {
                // SAFETY: `candidate` is a valid NUL-terminated library name.
                let h = unsafe { dlopen(candidate.as_ptr(), RTLD_FLAGS) };
                if !h.is_null() {
                    handle = h;
                    break;
                }
                last_err = last_dlerror();
            }
            if handle.is_null() {
                return Err(format!("could not load libmpv: {last_err}"));
            }
            // Keep the handle loaded for the lifetime of the process so function pointers stay valid.
            // SAFETY: every signature matches `mpv/client.h` and `mpv/render.h` (API 2.x).
            unsafe {
                Ok(Api {
                    mpv_error_string: load_sym(handle, c"mpv_error_string")?,
                    mpv_free: load_sym(handle, c"mpv_free")?,
                    mpv_create: load_sym(handle, c"mpv_create")?,
                    mpv_initialize: load_sym(handle, c"mpv_initialize")?,
                    mpv_terminate_destroy: load_sym(handle, c"mpv_terminate_destroy")?,
                    mpv_set_option_string: load_sym(handle, c"mpv_set_option_string")?,
                    mpv_set_property_string: load_sym(handle, c"mpv_set_property_string")?,
                    mpv_get_property_string: load_sym(handle, c"mpv_get_property_string")?,
                    mpv_get_property: load_sym(handle, c"mpv_get_property")?,
                    mpv_command: load_sym(handle, c"mpv_command")?,
                    mpv_wait_event: load_sym(handle, c"mpv_wait_event")?,
                    mpv_set_wakeup_callback: load_sym(handle, c"mpv_set_wakeup_callback")?,
                    mpv_render_context_create: load_sym(handle, c"mpv_render_context_create")?,
                    mpv_render_context_set_update_callback: load_sym(
                        handle,
                        c"mpv_render_context_set_update_callback",
                    )?,
                    mpv_render_context_update: load_sym(handle, c"mpv_render_context_update")?,
                    mpv_render_context_render: load_sym(handle, c"mpv_render_context_render")?,
                    mpv_render_context_free: load_sym(handle, c"mpv_render_context_free")?,
                })
            }
        }

        pub fn api() -> Result<&'static Api, String> {
            static LOADED: OnceLock<Result<Api, String>> = OnceLock::new();
            LOADED.get_or_init(open_libmpv).as_ref().map_err(Clone::clone)
        }
    }

    #[cfg(not(unix))]
    mod dynamic {
        use super::{Api, Callback, Event, Handle, Param, Render};
        use std::ffi::{c_char, c_int, c_void};

        #[link(name = "mpv")]
        unsafe extern "C" {
            fn mpv_error_string(error: c_int) -> *const c_char;
            fn mpv_free(data: *mut c_void);
            fn mpv_create() -> *mut Handle;
            fn mpv_initialize(mpv: *mut Handle) -> c_int;
            fn mpv_terminate_destroy(mpv: *mut Handle);
            fn mpv_set_option_string(mpv: *mut Handle, name: *const c_char, data: *const c_char) -> c_int;
            fn mpv_set_property_string(mpv: *mut Handle, name: *const c_char, data: *const c_char) -> c_int;
            fn mpv_get_property_string(mpv: *mut Handle, name: *const c_char) -> *mut c_char;
            fn mpv_get_property(mpv: *mut Handle, name: *const c_char, format: c_int, data: *mut c_void) -> c_int;
            fn mpv_command(mpv: *mut Handle, args: *mut *const c_char) -> c_int;
            fn mpv_wait_event(mpv: *mut Handle, timeout: f64) -> *mut Event;
            fn mpv_set_wakeup_callback(mpv: *mut Handle, call: Option<Callback>, data: *mut c_void);
            fn mpv_render_context_create(render: *mut *mut Render, mpv: *mut Handle, params: *mut Param) -> c_int;
            fn mpv_render_context_set_update_callback(render: *mut Render, call: Option<Callback>, data: *mut c_void);
            fn mpv_render_context_update(render: *mut Render) -> u64;
            fn mpv_render_context_render(render: *mut Render, params: *mut Param) -> c_int;
            fn mpv_render_context_free(render: *mut Render);
        }

        static STATIC_API: Api = Api {
            mpv_error_string,
            mpv_free,
            mpv_create,
            mpv_initialize,
            mpv_terminate_destroy,
            mpv_set_option_string,
            mpv_set_property_string,
            mpv_get_property_string,
            mpv_get_property,
            mpv_command,
            mpv_wait_event,
            mpv_set_wakeup_callback,
            mpv_render_context_create,
            mpv_render_context_set_update_callback,
            mpv_render_context_update,
            mpv_render_context_render,
            mpv_render_context_free,
        };

        pub fn api() -> Result<&'static Api, String> {
            Ok(&STATIC_API)
        }
    }

    pub use dynamic::api;
}

/// Why mpv did not do something.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error(String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

fn check(api: &sys::Api, code: c_int) -> Result<(), Error> {
    if code >= 0 {
        return Ok(());
    }
    // SAFETY: it takes any number and returns a string that is never freed.
    let words = unsafe { (api.mpv_error_string)(code) };
    // SAFETY: as above, and it is never null.
    let words = unsafe { CStr::from_ptr(words) };
    Err(Error(words.to_string_lossy().into_owned()))
}

fn words(text: &str) -> Result<CString, Error> {
    CString::new(text).map_err(|_| Error("a zero byte in a text for mpv".to_owned()))
}

/// Wakes the thread of a [`Mpv`] or of a [`Screen`].
#[derive(Default)]
pub struct Bell {
    rung: Mutex<bool>,
    wakes: Condvar,
}

impl Bell {
    pub fn ring(&self) {
        *self.rung.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.wakes.notify_one();
    }

    /// Waits until it rings, or for `most`. A ring from before counts.
    pub fn wait(&self, most: Duration) {
        let rung = self.rung.lock().unwrap_or_else(PoisonError::into_inner);
        let waited = self.wakes.wait_timeout_while(rung, most, |rung| !*rung);
        *waited.unwrap_or_else(PoisonError::into_inner).0 = false;
    }
}

/// What mpv calls from any of its threads. It must not call mpv back.
unsafe extern "C" fn ring(bell: *mut c_void) {
    // SAFETY: it is the `Bell` of a `Core` or a `Screen`, which keep it for
    // longer than mpv keeps this callback.
    let bell = unsafe { &*bell.cast::<Bell>() };
    bell.ring();
}

/// The player. The last one that holds it ends it.
struct Core {
    api: &'static sys::Api,
    mpv: NonNull<sys::Handle>,
    bell: Arc<Bell>,
}

// SAFETY: `client.h`: "The client API is generally fully thread-safe, unless
// otherwise noted". The exception, `mpv_wait_event`, is behind `&mut Mpv`.
unsafe impl Send for Core {}
// SAFETY: as above.
unsafe impl Sync for Core {}

impl Drop for Core {
    fn drop(&mut self) {
        // SAFETY: the handle is alive, nobody else has it, and any `Screen`,
        // which holds this, has freed its context before.
        unsafe { (self.api.mpv_terminate_destroy)(self.mpv.as_ptr()) };
    }
}

/// Something that happened in the player.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The video is known, with its tracks.
    Loaded,
    /// It plays from a new place: at the start, or after a seek.
    Restarted,
    /// It played to its end, or it could not go on.
    Ended(Result<(), Error>),
    /// The player is gone.
    Closed,
}

/// A player.
pub struct Mpv {
    core: Arc<Core>,
}

impl Mpv {
    /// Starts a player that draws only in a [`Screen`]. `bell` rings when
    /// there are events.
    ///
    /// # Errors
    ///
    /// When there is no memory or an option is not one of mpv.
    pub fn new(options: &[(&str, &str)], bell: Arc<Bell>) -> Result<Self, Error> {
        let api = sys::api().map_err(Error)?;
        // SAFETY: it has no conditions. Without the "C" locale for numbers,
        // which Rust never changes, it returns null.
        let mpv = NonNull::new(unsafe { (api.mpv_create)() }).ok_or(Error("mpv does not start".to_owned()))?;
        let core = Core { api, mpv, bell };
        for (name, value) in options.iter().chain(&[("vo", "libmpv")]) {
            let (name, value) = (words(name)?, words(value)?);
            // SAFETY: the handle is alive, and mpv copies both strings.
            check(api, unsafe { (api.mpv_set_option_string)(mpv.as_ptr(), name.as_ptr(), value.as_ptr()) })?;
        }
        // SAFETY: the handle is alive and was not initialized yet.
        check(api, unsafe { (api.mpv_initialize)(mpv.as_ptr()) })?;
        let data = Arc::as_ptr(&core.bell).cast_mut().cast();
        // SAFETY: `core` keeps the bell until the handle is gone.
        unsafe { (api.mpv_set_wakeup_callback)(mpv.as_ptr(), Some(ring), data) };
        Ok(Self { core: Arc::new(core) })
    }

    /// What draws the video. Make it before a video is loaded: there is one
    /// at a time. `bell` rings when there is a frame.
    ///
    /// # Errors
    ///
    /// When there is another one.
    pub fn screen(&self, bell: Arc<Bell>) -> Result<Screen, Error> {
        let api = self.core.api;
        let mut params =
            [param(sys::PARAM_API_TYPE, c"sw".as_ptr().cast_mut()), param(0, ptr::null_mut::<c_int>())];
        let mut render = ptr::null_mut();
        let mpv = self.core.mpv.as_ptr();
        // SAFETY: the handle is alive, the list ends in a zero, and what it
        // points to outlives the call.
        check(api, unsafe { (api.mpv_render_context_create)(&raw mut render, mpv, params.as_mut_ptr()) })?;
        let render = NonNull::new(render).ok_or(Error("mpv does not draw".to_owned()))?;
        let data = Arc::as_ptr(&bell).cast_mut().cast();
        let screen = Screen { render, bell, core: Arc::clone(&self.core) };
        // SAFETY: the context is alive, and `Screen` keeps the bell until it
        // is freed.
        unsafe { (api.mpv_render_context_set_update_callback)(render.as_ptr(), Some(ring), data) };
        Ok(screen)
    }

    /// Runs a command, whose words go as they are: nothing in them is read as
    /// another command.
    ///
    /// # Errors
    ///
    /// When mpv refuses it.
    pub fn command(&self, args: &[&str]) -> Result<(), Error> {
        let api = self.core.api;
        let args = args.iter().map(|arg| words(arg)).collect::<Result<Vec<_>, _>>()?;
        let mut args: Vec<*const c_char> = args.iter().map(|arg| arg.as_ptr()).chain([ptr::null()]).collect();
        // SAFETY: the handle is alive, and the list ends in null and, with its
        // strings, outlives the call.
        check(api, unsafe { (api.mpv_command)(self.core.mpv.as_ptr(), args.as_mut_ptr()) })
    }

    /// Changes a property.
    ///
    /// # Errors
    ///
    /// When there is none with that name, or not now.
    pub fn set(&self, name: &str, value: &str) -> Result<(), Error> {
        let api = self.core.api;
        let (name, value) = (words(name)?, words(value)?);
        // SAFETY: the handle is alive, and mpv copies both strings.
        check(api, unsafe { (api.mpv_set_property_string)(self.core.mpv.as_ptr(), name.as_ptr(), value.as_ptr()) })
    }

    /// A property that is a number, if there is one now.
    #[must_use]
    pub fn number(&self, name: &str) -> Option<f64> {
        let api = self.core.api;
        let name = words(name).ok()?;
        let mut value = 0.0_f64;
        let (mpv, data) = (self.core.mpv.as_ptr(), (&raw mut value).cast());
        // SAFETY: the handle is alive, and this format writes one double.
        check(api, unsafe { (api.mpv_get_property)(mpv, name.as_ptr(), sys::FORMAT_DOUBLE, data) }).ok()?;
        value.is_finite().then_some(value)
    }

    /// A property that is yes or no, and no when there is none now.
    #[must_use]
    pub fn flag(&self, name: &str) -> bool {
        let api = self.core.api;
        let Ok(name) = words(name) else { return false };
        let mut value: c_int = 0;
        let (mpv, data) = (self.core.mpv.as_ptr(), (&raw mut value).cast());
        // SAFETY: the handle is alive, and this format writes one int.
        let got = check(api, unsafe { (api.mpv_get_property)(mpv, name.as_ptr(), sys::FORMAT_FLAG, data) });
        got.is_ok() && value != 0
    }

    /// A property as text, if there is one now.
    #[must_use]
    pub fn text(&self, name: &str) -> Option<String> {
        let api = self.core.api;
        let name = words(name).ok()?;
        // SAFETY: the handle is alive.
        let text = unsafe { (api.mpv_get_property_string)(self.core.mpv.as_ptr(), name.as_ptr()) };
        let text = NonNull::new(text)?;
        // SAFETY: mpv returned it, and it ends in a zero.
        let copy = unsafe { CStr::from_ptr(text.as_ptr()) }.to_string_lossy().into_owned();
        // SAFETY: it is ours to free, once, and nobody uses it now.
        unsafe { (api.mpv_free)(text.as_ptr().cast()) };
        Some(copy)
    }

    /// The next thing that happened, without waiting.
    pub fn event(&mut self) -> Option<Event> {
        let api = self.core.api;
        loop {
            // SAFETY: the handle is alive, and `&mut self` makes this the only
            // call.
            let event = unsafe { (api.mpv_wait_event)(self.core.mpv.as_ptr(), 0.0) };
            // SAFETY: it is never null, and it is good until the next call.
            let event = unsafe { &*event };
            return Some(match event.id {
                sys::EVENT_NONE => return None,
                sys::EVENT_SHUTDOWN => Event::Closed,
                sys::EVENT_FILE_LOADED => Event::Loaded,
                sys::EVENT_PLAYBACK_RESTART => Event::Restarted,
                sys::EVENT_END_FILE if !event.data.is_null() => {
                    // SAFETY: this event always comes with this data.
                    let end = unsafe { &*event.data.cast::<sys::EndFile>() };
                    match end.reason {
                        sys::END_EOF => Event::Ended(Ok(())),
                        sys::END_ERROR => Event::Ended(check(api, end.error)),
                        // Stopped, or a list that goes on with another file.
                        _ => continue,
                    }
                }
                _ => continue,
            });
        }
    }
}

/// A parameter of a list that ends in one of kind 0.
fn param<T>(kind: c_int, data: *mut T) -> sys::Param {
    sys::Param { kind, data: data.cast() }
}

/// Draws the frames of a [`Mpv`] in memory. Never use both in one thread.
pub struct Screen {
    render: NonNull<sys::Render>,
    /// Kept while mpv can ring it.
    bell: Arc<Bell>,
    core: Arc<Core>,
}

// SAFETY: `render.h`: its functions "can be called from any thread", one at a
// time, which `&mut self` makes sure of.
unsafe impl Send for Screen {}

impl Screen {
    /// Waits for a frame, or for `most`, and returns whether there is a new
    /// one. Its bell ends the wait too.
    pub fn wait(&mut self, most: Duration) -> bool {
        self.bell.wait(most);
        // SAFETY: the context is alive, and nobody else uses it.
        let what = unsafe { (self.core.api.mpv_render_context_update)(self.render.as_ptr()) };
        what & sys::UPDATE_FRAME != 0
    }

    /// Draws the newest frame, stretched to `width` by `height` with its shape
    /// kept, as opaque BGRA, as GPUI wants it. A width that is a multiple of 16 is the fastest.
    ///
    /// # Errors
    ///
    /// When mpv cannot draw in that size.
    pub fn draw(&mut self, width: u16, height: u16) -> Result<Vec<u8>, Error> {
        let mut stride = usize::from(width) * 4;
        let mut pixels = vec![0_u8; stride * usize::from(height)];
        let mut size = [c_int::from(width), c_int::from(height)];
        let mut wait: c_int = 0;
        let mut params = [
            param(sys::PARAM_SW_SIZE, size.as_mut_ptr()),
            param(sys::PARAM_SW_FORMAT, c"bgr0".as_ptr().cast_mut()),
            param(sys::PARAM_SW_STRIDE, &raw mut stride),
            param(sys::PARAM_SW_POINTER, pixels.as_mut_ptr()),
            param(sys::PARAM_BLOCK_FOR_TARGET_TIME, &raw mut wait),
            param(0, ptr::null_mut::<c_int>()),
        ];
        // SAFETY: the context is alive, and nobody else uses it. The list ends
        // in a zero, all that it points to outlives the call, and there are
        // `stride * height` bytes to write.
        check(self.core.api, unsafe { (self.core.api.mpv_render_context_render)(self.render.as_ptr(), params.as_mut_ptr()) })?;
        // mpv leaves anything in the fourth byte.
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel[3] = 255;
        }
        Ok(pixels)
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        // SAFETY: the context is alive, and this is its last use. The player
        // and the bell, which this holds, outlive it.
        unsafe { (self.core.api.mpv_render_context_free)(self.render.as_ptr()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// A video that ffmpeg makes up as it plays: no file is needed.
    const TEST: &str = "av://lavfi:testsrc=duration=1:size=64x48:rate=10";

    fn player(bell: &Arc<Bell>) -> Mpv {
        let options = [("ao", "null"), ("config", "no"), ("untimed", "yes")];
        Mpv::new(&options, Arc::clone(bell)).unwrap()
    }

    fn next(mpv: &mut Mpv, bell: &Bell) -> Event {
        let since = Instant::now();
        loop {
            if let Some(event) = mpv.event() {
                return event;
            }
            assert!(since.elapsed() < Duration::from_secs(20), "nothing happened");
            bell.wait(Duration::from_millis(200));
        }
    }

    #[test]
    fn a_video_is_drawn_to_its_end() {
        let (bell, frames) = (Arc::default(), Arc::default());
        let mut mpv = player(&bell);
        let mut screen = mpv.screen(frames).unwrap();
        assert!(mpv.screen(Arc::default()).is_err(), "there is one screen");
        let drawing = std::thread::spawn(move || {
            let first = (0..100).any(|_| screen.wait(Duration::from_millis(200)));
            (first.then(|| screen.draw(64, 48).unwrap()), screen)
        });
        mpv.command(&["loadfile", TEST]).unwrap();
        assert_eq!(next(&mut mpv, &bell), Event::Loaded);
        assert_eq!(mpv.number("width"), Some(64.0));
        assert_eq!(mpv.text("track-list/0/type").as_deref(), Some("video"));
        // Without its screen, the video would stop.
        let (pixels, _screen) = drawing.join().unwrap();
        let pixels = pixels.unwrap();
        assert_eq!(pixels.len(), 64 * 48 * 4);
        assert!(pixels.chunks(4).all(|p| p[3] == 255) && pixels.chunks(4).any(|p| p[2] > 200));
        while next(&mut mpv, &bell) != Event::Ended(Ok(())) {}
    }

    #[test]
    fn what_is_wrong_is_an_error() {
        let bell = Arc::default();
        assert!(Mpv::new(&[("no-such-option", "1")], Arc::clone(&bell)).is_err());
        let mut mpv = player(&bell);
        assert!(mpv.command(&["no-such-command"]).is_err());
        assert!(mpv.command(&["loadfile", "a\0b"]).is_err());
        assert_eq!((mpv.number("time-pos"), mpv.flag("pause"), mpv.text("nothing")), (None, false, None));
        mpv.command(&["loadfile", "/nothing/here"]).unwrap();
        assert!(matches!(next(&mut mpv, &bell), Event::Ended(Err(_))));
    }
}
