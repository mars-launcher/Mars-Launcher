//! The card's time of our lists, by what they do (`SUSPECT_NATIVE_PC_RENDER_TIMES`: 1 by programs of dispatches and by targets of draws, 2 by programs of
//! draws too; without it there is no clock, and nothing of it is done). `SUSPECT_NATIVE_PC_RENDER_TIMES_NAMED=<n>`: so many kinds are named.
//!
//! A list takes a timestamp of the card's wherever the kind of its work changes, and one at its end. When the card is through with it
//! ([`super::submit`] knows), the time between two of them is added to what the work was. Nothing waits for a timestamp. Work of two kinds that
//! overlaps on the card counts for the later one, and a queue's time holds whatever the other queue's work took from it.
//!
//! The panel's pass profiler (`SUSPECT_NATIVE_PASS_PROFILER`, or the menu's "Pass profiler") turns the same clock on and off while the game runs, at
//! the end of a frame. Its figures are of the same timestamps, by [`GROUPS`].
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;

use super::recorder::Open;
use crate::d3d::err;

/// Timestamps of a list at most: what comes behind the last but one counts for the kind before. (With 64, long lists of dispatches gave their second half
/// to one program, and the structures for rays had no line.)
const MARKS: usize = 512;
/// Lists that have some, by their number.
const LISTS: usize = 2048;
/// Kinds a report names, on the graphics queue and on the compute queue.
const NAMED: [usize; 2] = [36, 14];

/// The end of a list: what goes back to its layout between lists.
pub(crate) const HOME: u64 = 1;
pub(crate) const COPIES: u64 = 2;
pub(crate) const CLEARS: u64 = 3;
pub(crate) const ASIDE: u64 = 4;
pub(crate) const STRUCTURES: u64 = 5;
pub(crate) const UPSCALE: u64 = 6;
pub(crate) const ARES: u64 = 7;
pub(crate) const MIRRORS: u64 = 8;

/// The groups of the profiler's figures. What no name tells apart (the draws, most dispatches, copies) is the last one: sun and lamp shadow maps are
/// draws, so they are there too.
pub(crate) const GROUPS: [&str; 6] = ["Shadows", "Volumetrics", "Reflections", "Ares lighting", "Post-process", "Other"];
const SHADOWS: usize = 0;
const VOLUMETRICS: usize = 1;
const REFLECTIONS: usize = 2;
const ARES_LIGHTING: usize = 3;
const POST: usize = 4;
const OTHER: usize = 5;
/// Kinds the profiler names on their own.
const TOP: usize = 4;

/// Programs of the engine's whose work is known, by their sums (as in [`super::light`], [`super::recorder::estimate`], [`super::rr`] and
/// [`super::crash`]).
const KNOWN: [(&str, usize); 26] = [
    // Shadows of far lights by rays, and of hair in the light of lamps.
    ("a1b20bc47e3c9597", SHADOWS),
    ("e8c962358d862e3f", SHADOWS),
    ("17829ac71aab4e8d", SHADOWS),
    ("afeea48bbb9913ad", SHADOWS),
    ("888af37a584acf98", SHADOWS),
    ("2889c21328c69e58", SHADOWS),
    // The light in the water's volume, and what the air and see-through things scatter.
    ("5dc3b25986622949", VOLUMETRICS),
    ("6f225b641c5b0708", VOLUMETRICS),
    ("b7de1a805fbbac3c", VOLUMETRICS),
    ("0b922bb75dab88ed", VOLUMETRICS),
    // The same two lights smoothed over frames, and resolved.
    ("c7fd991b910dc7fe", VOLUMETRICS),
    ("89ed0b981f99573c", VOLUMETRICS),
    // The shimmer over hot ground.
    ("731a39171b568298", POST),
    // Rays of reflections, their resolves, and mirrors.
    ("7168dd781ca7efb9", REFLECTIONS),
    ("fd8393c7f4e0e3da", REFLECTIONS),
    ("6d7fe7745ab9c6d8", REFLECTIONS),
    ("63381c3250b287fa", REFLECTIONS),
    ("06bb6e728c7c99bf", REFLECTIONS),
    ("4031c6c05fa7ec48", REFLECTIONS),
    ("1069ceb574bc92ca", REFLECTIONS),
    ("441c0b3940ddfa2d", REFLECTIONS),
    ("049459e0c78e0d50", REFLECTIONS),
    ("11276d0c8bbe180a", REFLECTIONS),
    ("12acf5ee639f2bd7", REFLECTIONS),
    ("61e9812598bd0254", REFLECTIONS),
    ("b40b64d97932f31d", REFLECTIONS),
];

/// Which of [`GROUPS`] a kind of this name belongs to, as far as the name says.
fn group(name: &str) -> usize {
    match name {
        "Ares lighting" => ARES_LIGHTING,
        "upscaling" => POST,
        "mirrored light, ours" => REFLECTIONS,
        _ => KNOWN.iter().find(|(sum, _)| name.contains(sum)).map_or(OTHER, |known| known.1),
    }
}

/// A kind's name, short enough for the panel.
fn short(name: &str) -> String {
    match name.strip_prefix("cs=") {
        Some(sum) => format!("cs {}", sum.chars().take(8).collect::<String>()),
        None => name.chars().take(30).collect(),
    }
}

/// What the card did since the profiler last looked, in milliseconds a frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Passes {
    /// By [`GROUPS`]. (Work of both queues, so their sum may be more than a frame's time.)
    pub(crate) groups: [f32; GROUPS.len()],
    /// The heaviest kinds, the largest first.
    pub(crate) top: Vec<(f32, String)>,
}

/// Since the profiler last looked.
#[derive(Default)]
struct Live {
    frames: u64,
    ticks: HashMap<u64, u64>,
}

pub(crate) struct Clock {
    heap: ID3D12QueryHeap,
    answers: ID3D12Resource,
    /// The answers, for the processor.
    seen: usize,
    /// Ticks of a millisecond.
    rate: f64,
    sums: Mutex<Sums>,
    names: Mutex<HashMap<u64, String>>,
    live: Mutex<Live>,
}

/// Since the last report.
#[derive(Default)]
struct Sums {
    frames: u64,
    queues: [Queue; 2],
    /// Ticks and stretches of a kind, by queue.
    kinds: HashMap<(usize, u64), (u64, u64)>,
    /// Lists beyond [`LISTS`].
    without: u64,
}

#[derive(Default, Clone, Copy)]
struct Queue {
    first: u64,
    last: u64,
    busy: u64,
    lists: u64,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Clock {
    pub(crate) fn new(device: &ID3D12Device) -> Result<Clock, String> {
        let count = (MARKS * LISTS) as u32;
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() };
        let desc = super::space::buffer_desc(u64::from(count) * 8, D3D12_RESOURCE_FLAG_NONE);
        // SAFETY: plain creations; the descriptions live for the calls. The buffer stays mapped as long as it lives.
        unsafe {
            let queue: ID3D12CommandQueue = device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC::default()).map_err(err("a queue to ask"))?;
            let rate = queue.GetTimestampFrequency().map_err(err("the card's clock"))? as f64 / 1000.0;
            let mut marks: Option<ID3D12QueryHeap> = None;
            let of = D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: count, NodeMask: 0 };
            device.CreateQueryHeap(&of, &mut marks).map_err(err("timestamps"))?;
            let mut answers: Option<ID3D12Resource> = None;
            device
                .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut answers)
                .map_err(err("room for timestamps"))?;
            let (heap, answers) = (marks.ok_or("no timestamps")?, answers.ok_or("no room for timestamps")?);
            let mut seen = std::ptr::null_mut();
            answers.Map(0, None, Some(&mut seen)).map_err(err("timestamps for the processor"))?;
            Ok(Clock { heap, answers, seen: seen as usize, rate, sums: Mutex::default(), names: Mutex::default(), live: Mutex::default() })
        }
    }

    /// What is recorded from here on is work of this kind; `name` says what that is, the first time.
    pub(crate) fn mark(&self, open: &mut Open, kind: u64, name: impl FnOnce() -> String) {
        if open.number >= LISTS || open.marks.len() >= MARKS - 1 || open.marks.last() == Some(&kind) {
            return;
        }
        // SAFETY: a list that is open; a place of its own in the heap.
        unsafe { open.list.EndQuery(&self.heap, D3D12_QUERY_TYPE_TIMESTAMP, (open.number * MARKS + open.marks.len()) as u32) };
        open.marks.push(kind);
        lock(&self.names).entry(kind).or_insert_with(name);
    }

    /// The list is closed next.
    pub(crate) fn close(&self, open: &mut Open) {
        if open.marks.is_empty() {
            return;
        }
        let first = (open.number * MARKS) as u32;
        let count = open.marks.len() as u32;
        // SAFETY: as above; the answers have a place for each.
        unsafe {
            open.list.EndQuery(&self.heap, D3D12_QUERY_TYPE_TIMESTAMP, first + count);
            open.list.ResolveQueryData(&self.heap, D3D12_QUERY_TYPE_TIMESTAMP, first, count + 1, &self.answers, u64::from(first) * 8);
        }
    }

    /// The card is through with list `number`, which ran on `queue` behind those that were told of before.
    pub(crate) fn landed(&self, queue: usize, number: usize, marks: &[u64]) {
        let mut s = lock(&self.sums);
        if number >= LISTS || marks.is_empty() {
            s.without += 1;
            return;
        }
        // SAFETY: the answers of this list, which the card has written: its list is through, and is not used again before this call is.
        let at = unsafe { std::slice::from_raw_parts((self.seen as *const u64).add(number * MARKS), marks.len() + 1) };
        let mut live = PROFILING.load(Relaxed).then(|| lock(&self.live));
        for (i, &kind) in marks.iter().enumerate() {
            let ticks = at[i + 1].saturating_sub(at[i]);
            let k = s.kinds.entry((queue, kind)).or_default();
            k.0 += ticks;
            k.1 += 1;
            if let Some(live) = &mut live {
                *live.ticks.entry(kind).or_default() += ticks;
            }
        }
        let q = &mut s.queues[queue];
        let (from, to) = (at[0], at[marks.len()]);
        if q.lists == 0 {
            (q.first, q.last) = (from, from);
        }
        q.lists += 1;
        q.busy += to.saturating_sub(from.max(q.last));
        q.last = q.last.max(to);
    }

    pub(crate) fn frame(&self) {
        lock(&self.sums).frames += 1;
        if PROFILING.load(Relaxed) {
            lock(&self.live).frames += 1;
        }
    }

    /// The profiler's figures, which begin anew; none before a frame has ended.
    fn since_looked(&self) -> Option<Passes> {
        let live = std::mem::take(&mut *lock(&self.live));
        if live.frames == 0 {
            return None;
        }
        let names = lock(&self.names);
        let ms = |ticks: u64| (ticks as f64 / self.rate / live.frames as f64) as f32;
        let mut all: Vec<(u64, &str)> = live.ticks.iter().map(|(kind, &ticks)| (ticks, names.get(kind).map_or("?", |n| n.as_str()))).collect();
        all.sort_by_key(|k| std::cmp::Reverse(k.0));
        let mut groups = [0u64; GROUPS.len()];
        for &(ticks, name) in &all {
            groups[group(name)] += ticks;
        }
        Some(Passes { groups: groups.map(ms), top: all.iter().take(TOP).map(|&(ticks, name)| (ms(ticks), short(name))).collect() })
    }

    /// The time since the last report, per frame.
    pub(crate) fn line(&self) -> String {
        let s = std::mem::take(&mut *lock(&self.sums));
        let names = lock(&self.names);
        let frames = s.frames.max(1) as f64;
        let ms = |ticks: u64| ticks as f64 / self.rate / frames;
        let mut text = format!("the card's time per frame over {} frames ({} lists had no clock):", s.frames, s.without);
        for (n, q) in s.queues.iter().enumerate() {
            let mut kinds: Vec<(u64, u64, u64)> = s.kinds.iter().filter(|((of, _), _)| *of == n).map(|((_, k), (t, c))| (*t, *c, *k)).collect();
            kinds.sort_by_key(|k| std::cmp::Reverse(k.0));
            let shown = kinds.len().min(named(n));
            text.push_str(&format!(
                " the {} queue worked {:.2} ms of {:.2} in {:.0} lists, {:.2} ms of it in {} kinds more than these:",
                ["graphics", "compute"][n],
                ms(q.busy),
                ms(q.last - q.first),
                q.lists as f64 / frames,
                ms(kinds[shown..].iter().map(|k| k.0).sum()),
                kinds.len() - shown,
            ));
            for (ticks, count, kind) in &kinds[..shown] {
                let name = names.get(kind).map_or("?", |n| n.as_str());
                text.push_str(&format!(" | {:.3} ms ({:.1}x) {name}", ms(*ticks), *count as f64 / frames));
            }
            text.push(';');
        }
        text
    }
}

// SAFETY: D3D12 objects are free-threaded; a list's place among the answers is its own.
unsafe impl Send for Clock {}
// SAFETY: as above.
unsafe impl Sync for Clock {}

static CLOCK: OnceLock<Option<Clock>> = OnceLock::new();
/// Lists take timestamps now.
static ON: AtomicBool = AtomicBool::new(false);
/// The profiler was on at the last end of a frame.
static PROFILING: AtomicBool = AtomicBool::new(false);
/// What the menu says of the profiler: 0 nothing yet (then the environment's word counts), 1 off, 2 on.
static ASKED: AtomicU8 = AtomicU8::new(0);

/// 0: no clock is wanted.
pub(crate) fn wanted() -> u32 {
    static WANTED: OnceLock<u32> = OnceLock::new();
    *WANTED.get_or_init(|| std::env::var("SUSPECT_NATIVE_PC_RENDER_TIMES").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(0))
}

/// Kinds a report names of a queue.
fn named(queue: usize) -> usize {
    static ALL: OnceLock<Option<usize>> = OnceLock::new();
    ALL.get_or_init(|| std::env::var("SUSPECT_NATIVE_PC_RENDER_TIMES_NAMED").ok()?.trim().parse().ok()).unwrap_or(NAMED[queue])
}

/// The player turns the pass profiler on or off; it follows at the next end of a frame.
pub(crate) fn profile(on: bool) {
    ASKED.store(1 + u8::from(on), Relaxed);
}

fn profiling() -> bool {
    static SAID: OnceLock<bool> = OnceLock::new();
    match ASKED.load(Relaxed) {
        0 => *SAID.get_or_init(|| std::env::var("SUSPECT_NATIVE_PASS_PROFILER").is_ok_and(|v| !matches!(v.trim(), "" | "0" | "off" | "false" | "hidden"))),
        asked => asked == 2,
    }
}

fn made_with(device: &ID3D12Device) -> Option<&'static Clock> {
    CLOCK.get_or_init(|| Clock::new(device).inspect_err(|why| tracing::warn!(why, "PC renderer: no clock of the card's")).ok()).as_ref()
}

/// Starts the clock, if one is wanted from the start. (The profiler's starts at a frame's end.)
pub(crate) fn start(device: &ID3D12Device) {
    if wanted() > 0 && made_with(device).is_some() {
        ON.store(true, Relaxed);
    }
}

/// A frame ended: here the profiler turns the clock on and off.
pub(crate) fn ended(device: &ID3D12Device) {
    let profiling = profiling();
    if PROFILING.swap(profiling, Relaxed) != profiling && profiling {
        tracing::info!("PC renderer: pass profiler on");
        if let Some(clock) = made() {
            *lock(&clock.live) = Live::default();
        }
    }
    if !profiling && wanted() == 0 {
        ON.store(false, Relaxed);
        return;
    }
    if let Some(clock) = made_with(device) {
        ON.store(true, Relaxed);
        clock.frame();
    }
}

/// The clock, if lists take timestamps now.
#[inline]
pub(crate) fn running() -> Option<&'static Clock> {
    if ON.load(Relaxed) { made() } else { None }
}

/// The clock, also while it rests: for the ends of lists that took timestamps before it did.
#[inline]
pub(crate) fn made() -> Option<&'static Clock> {
    CLOCK.get()?.as_ref()
}

/// The profiler's figures since it last asked.
pub(crate) fn passes() -> Option<Passes> {
    running()?.since_looked()
}

#[cfg(test)]
mod tests {
    use super::super::testgpu::Gpu;
    use super::*;
    use windows::core::Interface;

    /// Lists with work of two kinds: each has its time, the queue's is no more than from the first list's beginning to the last one's end, and a report
    /// begins anew.
    #[test]
    fn a_list_says_how_long_the_card_took_for_each_kind_of_work() {
        let Some(gpu) = Gpu::get() else { return };
        let clock = Clock::new(&gpu.device).expect("a clock");
        let bytes = 32 << 20;
        let made = |n: u8| super::super::testgpu::committed(&gpu.device, D3D12_HEAP_TYPE_DEFAULT, bytes, [D3D12_RESOURCE_FLAG_NONE; 2][usize::from(n)]);
        let (from, to) = (made(0), made(1));
        for number in [3usize, 7] {
            let mut marks = Vec::new();
            gpu.run(|list| {
                let mut open = Open { list: list.cast().unwrap(), number, name: 0, marks: Vec::new(), crumbs: Vec::new() };
                clock.mark(&mut open, 11, || "a large copy".into());
                // SAFETY: buffers of this size; nobody else uses them.
                unsafe { open.list.CopyBufferRegion(&to, 0, &from, 0, bytes) };
                clock.mark(&mut open, 11, || unreachable!("it is the same kind"));
                clock.mark(&mut open, 12, || "a small one".into());
                // SAFETY: as above.
                unsafe { open.list.CopyBufferRegion(&to, 0, &from, 0, 256) };
                clock.close(&mut open);
                marks = open.marks;
            });
            assert_eq!(marks, [11, 12]);
            clock.landed(0, number, &marks);
        }
        clock.landed(1, LISTS, &[11]);
        (0..2).for_each(|_| clock.frame());
        {
            let s = lock(&clock.sums);
            let (large, small, q) = (s.kinds[&(0, 11)], s.kinds[&(0, 12)], s.queues[0]);
            assert_eq!((large.1, small.1, q.lists, s.without), (2, 2, 2, 1));
            assert!(large.0 > small.0, "{large:?} {small:?}");
            assert!(q.busy >= large.0 && q.busy <= q.last - q.first, "{} of {}", q.busy, q.last - q.first);
        }
        let line = clock.line();
        assert!(line.contains("over 2 frames") && line.contains("a large copy") && line.contains("a small one"), "{line}");
        assert!(clock.line().contains("over 0 frames") && lock(&clock.sums).kinds.is_empty());
        let said = gpu.complaints();
        assert!(said.is_empty(), "{}", said.join(" | "));
    }

    #[test]
    fn a_kind_is_grouped_by_what_its_name_says() {
        let of = |name| GROUPS[group(name)];
        assert_eq!(of("cs=a1b20bc47e3c9597"), "Shadows");
        assert_eq!(of("cs=5dc3b25986622949"), "Volumetrics");
        assert_eq!(of("draws vs=0000000000000001 ps=b40b64d97932f31d to [tex1:Target]"), "Reflections");
        assert_eq!(of("mirrored light, ours"), "Reflections");
        assert_eq!(of("Ares lighting"), "Ares lighting");
        assert_eq!(of("upscaling"), "Post-process");
        assert_eq!(of("cs=731a39171b568298"), "Post-process");
        for unknown in ["cs=0000000000000001", "draws  to [tex1:Target]", "copies", "structures for rays", "?"] {
            assert_eq!(of(unknown), "Other", "{unknown}");
        }
        assert!(KNOWN.iter().all(|(sum, at)| sum.len() == 16 && *at < GROUPS.len()));
        assert_eq!([short("cs=5dc3b25986622949"), short("copies")], ["cs 5dc3b259", "copies"]);
    }
}
