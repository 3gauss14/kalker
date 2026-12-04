use std::sync::atomic::{AtomicBool, Ordering};

static ACTIVE: AtomicBool = AtomicBool::new(false);
static CANCELLED: AtomicBool = AtomicBool::new(false);

#[cfg(unix)]
extern "C" fn on_signal(_: libc::c_int) {
    if ACTIVE.load(Ordering::Relaxed) {
        CANCELLED.store(true, Ordering::Relaxed);
    }
}

#[cfg(windows)]
unsafe extern "system" fn on_signal(kind: u32) -> i32 {
    if kind == winapi::um::wincon::CTRL_C_EVENT && ACTIVE.load(Ordering::Relaxed) {
        CANCELLED.store(true, Ordering::Relaxed);
        1
    } else {
        0
    }
}

pub fn install() {
    // The callback performs only lock-free atomic accesses; no allocation or I/O.
    #[cfg(unix)]
    unsafe {
        libc::signal(libc::SIGINT, on_signal as *const () as libc::sighandler_t);
    }
    #[cfg(windows)]
    unsafe {
        winapi::um::consoleapi::SetConsoleCtrlHandler(Some(on_signal), 1);
    }
}

pub struct Evaluation;

impl Evaluation {
    pub fn begin() -> Self {
        CANCELLED.store(false, Ordering::Relaxed);
        ACTIVE.store(true, Ordering::Relaxed);
        Self
    }
}

impl Drop for Evaluation {
    fn drop(&mut self) {
        ACTIVE.store(false, Ordering::Relaxed);
    }
}

pub fn cancelled() -> bool {
    CANCELLED.load(Ordering::Relaxed)
}
