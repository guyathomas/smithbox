//! An ALSA device without a sound card, for tests of the real cpal: an ioplug that takes samples as fast as its rate says, and
//! writes down what would have been heard. Set in the environment:
//! CLOCK_FORMATS (numbers of snd_pcm_format_t), CLOCK_CHANNELS, CLOCK_RATES (lists), CLOCK_PERIOD (frames),
//! CLOCK_BUFFER (frames), CLOCK_LATENCY (frames behind the buffer), CLOCK_OUT (what was heard, raw; one file for each stream),
//! CLOCK_DIE_MS (it is unplugged so long after its start), CLOCK_DEATHS (for so many streams).
use std::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_ushort, c_void};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

#[repr(C)]
struct IoPlug {
    version: c_uint,
    name: *const c_char,
    flags: c_uint,
    poll_fd: c_int,
    poll_events: c_uint,
    mmap_rw: c_uint,
    callback: *const Callback,
    private_data: *mut c_void,
    pcm: *mut c_void,
    stream: c_uint,
    state: c_uint,
    appl_ptr: c_ulong,
    hw_ptr: c_ulong,
    nonblock: c_int,
    access: c_uint,
    format: c_int,
    channels: c_uint,
    rate: c_uint,
    period_size: c_ulong,
    buffer_size: c_ulong,
}

#[repr(C)]
struct Area {
    addr: *mut c_void,
    first: c_uint,
    step: c_uint,
}

#[repr(C)]
struct PollFd {
    fd: c_int,
    events: i16,
    revents: i16,
}

type Simple = Option<unsafe extern "C" fn(*mut IoPlug) -> c_int>;
type Other = Option<unsafe extern "C" fn()>;

#[repr(C)]
struct Callback {
    start: Simple,
    stop: Simple,
    pointer: Option<unsafe extern "C" fn(*mut IoPlug) -> c_long>,
    transfer: Option<unsafe extern "C" fn(*mut IoPlug, *const Area, c_ulong, c_ulong) -> c_long>,
    close: Simple,
    hw_params: Other,
    hw_free: Other,
    sw_params: Other,
    prepare: Simple,
    drain: Other,
    pause: Other,
    resume: Other,
    poll_descriptors_count: Other,
    poll_descriptors: Other,
    poll_revents: Option<unsafe extern "C" fn(*mut IoPlug, *mut PollFd, c_uint, *mut c_ushort) -> c_int>,
    dump: Other,
    delay: Option<unsafe extern "C" fn(*mut IoPlug, *mut c_long) -> c_int>,
    query_chmaps: Other,
    get_chmap: Other,
    set_chmap: Other,
}

#[link(name = "asound")]
extern "C" {
    fn snd_pcm_ioplug_create(io: *mut IoPlug, name: *const c_char, stream: c_uint, mode: c_int) -> c_int;
    fn snd_pcm_ioplug_set_param_list(io: *mut IoPlug, kind: c_int, count: c_uint, list: *const c_uint) -> c_int;
    fn snd_pcm_ioplug_set_param_minmax(io: *mut IoPlug, kind: c_int, min: c_uint, max: c_uint) -> c_int;
}
extern "C" {
    fn timerfd_create(clock: c_int, flags: c_int) -> c_int;
    fn timerfd_settime(fd: c_int, flags: c_int, new: *const [i64; 4], old: *mut c_void) -> c_int;
    fn read(fd: c_int, buffer: *mut c_void, count: usize) -> isize;
    fn close(fd: c_int) -> c_int;
}

struct Clock {
    started: Option<Instant>,
    /// All that was written, and the size of a frame.
    written: Vec<u8>,
    frame: usize,
    latency: i64,
    die_after: Option<u128>,
    xruns: usize,
}

static STREAMS: AtomicUsize = AtomicUsize::new(0);
static DEATHS: AtomicUsize = AtomicUsize::new(0);

fn number(name: &str) -> Option<i64> {
    std::env::var(name).ok()?.parse().ok()
}

fn list(name: &str, default: &str) -> Vec<c_uint> {
    let text = std::env::var(name).unwrap_or(default.to_owned());
    text.split(',').map(|value| value.trim().parse().unwrap()).collect()
}

unsafe fn clock<'a>(io: *mut IoPlug) -> &'a mut Clock {
    &mut *(*io).private_data.cast()
}

unsafe fn set_timer(io: *mut IoPlug, nanos: i64) {
    let time = [0, nanos, 0, nanos.min(1_000_000)];
    timerfd_settime((*io).poll_fd, 0, &time, std::ptr::null_mut());
}

impl Clock {
    fn elapsed(&self, rate: c_uint) -> i64 {
        self.started.map_or(0, |at| (at.elapsed().as_secs_f64() * f64::from(rate)) as i64)
    }
    fn is_dead(&self) -> bool {
        self.started.is_some_and(|at| self.die_after.is_some_and(|after| at.elapsed().as_millis() >= after))
    }
}

unsafe extern "C" fn start(io: *mut IoPlug) -> c_int {
    clock(io).started = Some(Instant::now());
    set_timer(io, 1_000_000);
    0
}

unsafe extern "C" fn stop(io: *mut IoPlug) -> c_int {
    let clock = clock(io);
    if clock.started.is_some() && !clock.written.is_empty() {
        if let Ok(out) = std::env::var("CLOCK_OUT") {
            let all = clock.written.len() / clock.frame;
            let heard = (clock.elapsed((*io).rate) - clock.latency).clamp(0, all as i64) as usize;
            let stream = STREAMS.fetch_add(1, Relaxed);
            let _ = std::fs::write(format!("{out}.{stream}.heard"), &clock.written[..heard * clock.frame]);
            let text = format!(
                "format {} channels {} rate {} period {} buffer {} heard {heard} written {all} xruns {}\n",
                (*io).format, (*io).channels, (*io).rate, (*io).period_size, (*io).buffer_size, clock.xruns
            );
            let _ = std::fs::write(format!("{out}.{stream}.txt"), text);
        }
    }
    clock.started = None;
    0
}

unsafe extern "C" fn prepare(io: *mut IoPlug) -> c_int {
    let clock = clock(io);
    clock.started = None;
    clock.written.clear();
    set_timer(io, 1);
    0
}

unsafe extern "C" fn pointer(io: *mut IoPlug) -> c_long {
    let clock = clock(io);
    if clock.is_dead() {
        return -19;
    }
    let all = if clock.frame == 0 { 0 } else { (clock.written.len() / clock.frame) as i64 };
    let at = clock.elapsed((*io).rate);
    if clock.started.is_some() && at > all {
        clock.xruns += 1;
        return -32;
    }
    at.rem_euclid((*io).buffer_size as i64)
}

unsafe extern "C" fn transfer(io: *mut IoPlug, areas: *const Area, offset: c_ulong, size: c_ulong) -> c_long {
    let (clock, area) = (clock(io), &*areas);
    let frame = area.step as usize / 8;
    clock.frame = frame;
    let from = area.addr.cast::<u8>().add(area.first as usize / 8 + offset as usize * frame);
    clock.written.extend_from_slice(std::slice::from_raw_parts(from, size as usize * frame));
    size as c_long
}

unsafe extern "C" fn close_it(io: *mut IoPlug) -> c_int {
    stop(io);
    close((*io).poll_fd);
    drop(Box::from_raw((*io).private_data.cast::<Clock>()));
    drop(Box::from_raw(io));
    0
}

unsafe extern "C" fn revents(io: *mut IoPlug, _: *mut PollFd, _: c_uint, revents: *mut c_ushort) -> c_int {
    let mut count = 0u64;
    read((*io).poll_fd, (&raw mut count).cast(), 8);
    let clock = clock(io);
    if clock.is_dead() {
        *revents = 0x10 | 0x8;
        return 0;
    }
    let all = if clock.frame == 0 { 0 } else { (clock.written.len() / clock.frame) as i64 };
    let queued = all - clock.elapsed((*io).rate);
    let is_free = queued < 0 || (*io).buffer_size as i64 - queued >= (*io).period_size as i64;
    if clock.started.is_none() {
        set_timer(io, 1);
    }
    *revents = if is_free { 4 } else { 0 };
    0
}

unsafe extern "C" fn delay(io: *mut IoPlug, delay: *mut c_long) -> c_int {
    let clock = clock(io);
    let all = if clock.frame == 0 { 0 } else { (clock.written.len() / clock.frame) as i64 };
    *delay = all - clock.elapsed((*io).rate) + clock.latency;
    0
}

static CALLBACK: Callback = Callback {
    start: Some(start),
    stop: Some(stop),
    pointer: Some(pointer),
    transfer: Some(transfer),
    close: Some(close_it),
    hw_params: None,
    hw_free: None,
    sw_params: None,
    prepare: Some(prepare),
    drain: None,
    pause: None,
    resume: None,
    poll_descriptors_count: None,
    poll_descriptors: None,
    poll_revents: Some(revents),
    dump: None,
    delay: Some(delay),
    query_chmaps: None,
    get_chmap: None,
    set_chmap: None,
};

#[no_mangle]
pub extern "C" fn __snd_pcm_clock_open_dlsym_pcm_001() {}

#[no_mangle]
pub unsafe extern "C" fn _snd_pcm_clock_open(
    pcm: *mut *mut c_void, name: *const c_char, _: *mut c_void, _: *mut c_void, stream: c_uint, mode: c_int,
) -> c_int {
    let die_after = number("CLOCK_DIE_MS").filter(|_| (DEATHS.load(Relaxed) as i64) < number("CLOCK_DEATHS").unwrap_or(i64::MAX));
    let clock = Clock {
        started: None, written: Vec::new(), frame: 0, latency: number("CLOCK_LATENCY").unwrap_or(0),
        die_after: die_after.map(|after| after as u128), xruns: 0,
    };
    let io = Box::into_raw(Box::new(IoPlug {
        version: 1 << 16 | 2, name: c"A clock".as_ptr(), flags: 2, poll_fd: timerfd_create(1, 0o4000), poll_events: 1, mmap_rw: 0,
        callback: &CALLBACK, private_data: Box::into_raw(Box::new(clock)).cast(), pcm: std::ptr::null_mut(), stream: 0, state: 0,
        appl_ptr: 0, hw_ptr: 0, nonblock: 0, access: 0, format: 0, channels: 0, rate: 0, period_size: 0, buffer_size: 0,
    }));
    let error = snd_pcm_ioplug_create(io, name, stream, mode);
    if error < 0 {
        return error;
    }
    let mut set = |kind: c_int, values: &[c_uint]| {
        let error = snd_pcm_ioplug_set_param_list(io, kind, values.len() as c_uint, values.as_ptr());
        assert!(error >= 0, "{kind} {values:?}: {error}");
    };
    set(0, &[3]);
    let (formats, channels) = (list("CLOCK_FORMATS", "14"), list("CLOCK_CHANNELS", "2"));
    set(1, &formats);
    set(2, &channels);
    set(3, &list("CLOCK_RATES", "48000"));
    let bytes = |format: c_uint| match format { 0 | 1 => 1, 2..=5 => 2, 16 | 17 => 8, _ => 4 };
    if let ([format], [channels]) = (&formats[..], &channels[..]) {
        let frame = bytes(*format) * channels;
        if let Some(period) = number("CLOCK_PERIOD") {
            snd_pcm_ioplug_set_param_minmax(io, 4, period as c_uint * frame, period as c_uint * frame);
        }
        if let Some(buffer) = number("CLOCK_BUFFER") {
            snd_pcm_ioplug_set_param_minmax(io, 5, buffer as c_uint * frame, buffer as c_uint * frame);
        }
    }
    if die_after.is_some() {
        DEATHS.fetch_add(1, Relaxed);
    }
    *pcm = (*io).pcm;
    0
}
