//! Ares on the card, in rooms worked out here: a floor, a wall that sends out light, a box, and a camera that moves.
use std::sync::{Mutex, MutexGuard};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use super::super::testgpu::{Gpu, committed};
use super::*;

const EYE: Eye = Eye { axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], at: [0.0, 1.6, 0.0], scale: [1.25, 2.2222], near: 0.1, bias: 0.0, moved: [0.0; 2] };
const AT_ITS_BEST: Wanted = Wanted { tier: Tier::Quality, share: 1.0, bounce: 1.0, contact: 1.0, directed: false };
const DIRECTED: Wanted = Wanted { directed: true, ..AT_ITS_BEST };

// ---- What needs no card -------------------------------------------------------------------------------------------------------------------

#[test]
fn a_tier_costs_more_than_the_one_below() {
    let all = [Tier::Performance, Tier::Balanced, Tier::Quality, Tier::Mock].map(|t| t.does().expect("it does something"));
    assert!(all.windows(2).all(|w| w[0].slices * w[0].steps < w[1].slices * w[1].steps && w[0].smooths <= w[1].smooths));
    assert_eq!([all[0].wide, all[2].wide, all[3].wide], [false, true, true], "only the best ones look at more points for each pixel");
    assert!(Tier::Off.does().is_none());
}

#[test]
fn the_choice_is_read_and_what_is_no_choice_is_the_nearest() {
    assert_eq!([0.0, 1.0, 2.0, 3.0, 4.0].map(Tier::of), [Tier::Off, Tier::Performance, Tier::Balanced, Tier::Quality, Tier::Mock]);
    assert_eq!([-1.0, 9.0, f64::NAN].map(Tier::of), [Tier::Off, Tier::Mock, Tier::Off]);
}

#[test]
fn a_cut_forgets_and_a_walk_does_not() {
    let moved = |by: [f32; 3]| Eye { at: [0, 1, 2].map(|i| EYE.at[i] + by[i]), ..EYE };
    let turned = |degrees: f32| {
        let (s, c) = degrees.to_radians().sin_cos();
        Eye { axes: [[c, 0.0, -s], [0.0, 1.0, 0.0], [s, 0.0, c]], ..EYE }
    };
    // On foot, and in a jet at 40 frames a second.
    for still in [EYE, moved([0.1, 0.0, 0.2]), moved([0.0, 0.0, -5.0]), turned(15.0)] {
        assert!(!cut(&still, &EYE), "{still:?}");
    }
    for other in [moved([0.0, 0.0, 40.0]), turned(90.0), turned(180.0), Eye { scale: [2.5, 4.4444], ..EYE }] {
        assert!(cut(&other, &EYE), "{other:?}");
    }
}

#[test]
fn history_is_of_the_same_picture_and_of_the_frame_before() {
    let mut held = Held::default();
    let next = |held: &mut Held, size: [u32; 2], eye: Eye, frame: u64| held.next(size, eye, frame).map(|s| s.history);
    assert_eq!(next(&mut held, [64, 32], EYE, 10), Some(false), "the first has none");
    assert_eq!(next(&mut held, [64, 32], EYE, 11), Some(true));
    // A smaller view in the same frame (a phone's, a mirror's) goes without, and does not take the history away.
    assert_eq!(next(&mut held, [32, 32], EYE, 11), None);
    assert_eq!(next(&mut held, [64, 32], EYE, 12), Some(true));
    // Behind a menu or a loading screen it is old.
    assert_eq!(next(&mut held, [64, 32], EYE, 60), Some(false));
    // The player chose another resolution: what was larger is over after a while.
    assert_eq!(next(&mut held, [32, 32], EYE, 80), Some(false));
    assert_eq!(next(&mut held, [32, 32], EYE, 81), Some(true));
    // It changes sides each time, so that what is written is not what is read.
    let sides: Vec<u32> = (82..86).map(|f| held.next([32, 32], EYE, f).unwrap().turn).collect();
    assert!(sides.windows(2).all(|w| w[0] != w[1]), "{sides:?}");
}

#[test]
fn where_a_point_was_before() {
    // The camera steps a metre to the right and one ahead: what was ten metres ahead is nine away, and was in the middle.
    let now = Eye { at: [1.0, 1.6, -1.0], ..EYE };
    let rows = to_before(&now, &EYE);
    let was = rows.map(|r| r[0] * -1.0 + r[1] * 0.0 + r[2] * 9.0 + r[3]);
    assert!(was.iter().zip([0.0, 0.0, 10.0]).all(|(a, b)| (a - b).abs() < 1e-5), "{was:?}");
}

/// Which way a point is open lies behind all that was there before, so that memory without it is as it was.
#[test]
fn only_directional_shade_takes_more_memory() {
    let size = [1707, 960];
    assert_eq!(bytes_for(size, false), 107 * 60 * 64 * 12 * 4);
    assert_eq!(bytes_for(size, true) * 3, bytes_for(size, false) * 4);
    // And without it the programs are those of before.
    let same = |a: &[&[u8]; 6], b: &[&[u8]; 6]| [0, 1, 2, 3, 4, 5].map(|i| a[i] == b[i]);
    assert_eq!(same(&CODE, &CODE_DIRECTED), [true, false, false, false, false, true]);
    assert_eq!(same(&CODE_32, &CODE_DIRECTED_32), [true, false, false, false, false, true]);
}

/// The words of `estimate.hlsl` for what both use of its memory are the same here.
#[test]
fn both_programs_know_the_same_memory() {
    let [estimate, ares] = [include_str!("../../shaders/estimate.hlsl"), include_str!("../../shaders/ares.hlsl")];
    let of = |text: &'static str| move |name: &str| text.lines().find(|l| l.starts_with(&format!("#define {name} "))).unwrap_or_else(|| panic!("no {name}")).split_whitespace().skip(2).collect::<String>();
    for name in ["CX", "CY", "CELLS", "PX", "PY", "WHERE", "DEPTHS", "WHOLE", "POINTS_READY", "OTHERS", "OTHER_Z"] {
        assert_eq!(of(estimate)(name), of(ares)(name), "{name}");
    }
}

// ---- Rooms --------------------------------------------------------------------------------------------------------------------------------

const CELLS: usize = 64 * 36;
const POINTS: usize = 160 * 90;
const CELL_ELEMENTS: usize = 79 * CELLS + 2;
const POINT_ELEMENTS: usize = POINTS * 16 + 2;

/// One card test at a time: they measure light, and share the card's memory.
static ONE: Mutex<()> = Mutex::new(());

struct Stage {
    gpu: Gpu,
    ares: Ares,
    size: [u32; 2],
    heap: ID3D12DescriptorHeap,
    depth: ID3D12Resource,
    light: ID3D12Resource,
    sent: ID3D12Resource,
    cells: ID3D12Resource,
    points: ID3D12Resource,
    frame: u64,
    _one: MutexGuard<'static, ()>,
}

/// What a ray from the eye finds: how far away along the view, and the light it sends out.
type Room<'a> = dyn Fn([f32; 3], [f32; 3]) -> (f32, [f32; 3]) + 'a;

fn texture(gpu: &Gpu, format: DXGI_FORMAT, size: [u32; 2], flags: D3D12_RESOURCE_FLAGS) -> ID3D12Resource {
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: size[0].into(),
        Height: size[1],
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Flags: flags | D3D12_RESOURCE_FLAG_ALLOW_SIMULTANEOUS_ACCESS,
        ..Default::default()
    };
    let mut r: Option<ID3D12Resource> = None;
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    // SAFETY: a plain creation.
    unsafe { gpu.device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut r) }.expect("a texture");
    r.expect("a texture")
}

fn bytes<T: Copy>(of: &[T]) -> &[u8] {
    // SAFETY: plain numbers.
    unsafe { std::slice::from_raw_parts(of.as_ptr().cast(), size_of_val(of)) }
}

impl Stage {
    fn new(size: [u32; 2]) -> Option<Stage> {
        let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let gpu = Gpu::get()?;
        let unordered = D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
        let depth = texture(&gpu, DXGI_FORMAT_R32_FLOAT, size, D3D12_RESOURCE_FLAG_NONE);
        let light = texture(&gpu, DXGI_FORMAT_R32_UINT, size, unordered);
        let sent = texture(&gpu, DXGI_FORMAT_R32G32B32A32_FLOAT, size, unordered);
        let desc = D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, NumDescriptors: 3, Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE, NodeMask: 0 };
        let [cells, points] = [CELL_ELEMENTS, POINT_ELEMENTS].map(|n| super::super::rays::own_buffer(&gpu.device, n as u64 * 16).expect("a buffer"));
        // SAFETY: plain creations.
        let heap = unsafe {
            let heap: ID3D12DescriptorHeap = gpu.device.CreateDescriptorHeap(&desc).expect("a heap");
            let step = gpu.device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize;
            let at = |n: usize| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: heap.GetCPUDescriptorHandleForHeapStart().ptr + n * step };
            gpu.device.CreateShaderResourceView(&depth, None, at(0));
            gpu.device.CreateUnorderedAccessView(&light, None, None, at(1));
            gpu.device.CreateUnorderedAccessView(&sent, None, None, at(2));
            heap
        };
        Some(Stage { gpu, ares: Ares::default(), size, heap, depth, light, sent, cells, points, frame: 100, _one: one })
    }

    fn slot(&self, n: u64) -> D3D12_GPU_DESCRIPTOR_HANDLE {
        // SAFETY: plain questions.
        unsafe {
            let step = self.gpu.device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
            D3D12_GPU_DESCRIPTOR_HANDLE { ptr: self.heap.GetGPUDescriptorHandleForHeapStart().ptr + n * u64::from(step) }
        }
    }

    fn fill(&self, to: &ID3D12Resource, format: DXGI_FORMAT, texel: usize, of: &[u8]) {
        let row = self.size[0] as usize * texel;
        let pitch = row.next_multiple_of(256);
        let from = committed(&self.gpu.device, D3D12_HEAP_TYPE_UPLOAD, (pitch * self.size[1] as usize) as u64, D3D12_RESOURCE_FLAG_NONE);
        // SAFETY: rows inside the buffer made for them.
        unsafe {
            let mut p = std::ptr::null_mut();
            from.Map(0, None, Some(&mut p)).expect("mapped");
            for y in 0..self.size[1] as usize {
                std::ptr::copy_nonoverlapping(of[y * row..].as_ptr(), p.cast::<u8>().add(y * pitch), row);
            }
        }
        self.gpu.copy_rows(to, &from, format, self.size, pitch as u32, true);
    }

    /// The light around: the same from everywhere for each point, and the picture's mean, slow and of this frame.
    fn around(&self, at_points: f32, mean: f32) {
        self.around_after(at_points, mean, mean, mean);
    }

    /// The same where the picture was of another brightness before: `whole` is its slow mean with all the light of the lamps, `now` the same of this frame alone.
    fn around_after(&self, at_points: f32, mean: f32, whole: f32, now: f32) {
        let mut cells = vec![[0f32; 4]; CELL_ELEMENTS];
        cells[..CELLS].fill([mean, mean, mean, 1.0]);
        cells[CELLS] = [mean, mean, mean, now];
        cells[78 * CELLS + CELLS / CELLS] = [0.0; 4];
        let at_whole = 2 * CELLS + 1 + CELLS + 75 * CELLS;
        cells[at_whole] = [whole, whole, whole, 0.05];
        self.gpu.write_buffer(&self.cells, 0, bytes(&cells));
        let mut points = vec![[0f32; 4]; POINT_ELEMENTS];
        points[..3 * POINTS].fill([0.0, 0.0, 0.0, at_points]);
        points[3 * POINTS] = [1.0, 0.0, 0.0, 0.0];
        let own = 3 * POINTS + 1 + 9 * POINTS;
        points[own..own + POINTS].fill([5.0, 0.0, 0.0, 0.0]);
        self.gpu.write_buffer(&self.points, 0, bytes(&points));
    }

    /// As [`Self::around`] with 1 and 1, but more of it comes from one side: `from` is how much more (x to the right, y up, z away).
    fn around_from(&self, from: [f32; 3]) {
        self.around(1.0, 1.0);
        let points = vec![[from[0], from[1], from[2], 1.0]; 3 * POINTS];
        self.gpu.write_buffer(&self.points, 0, bytes(&points));
    }

    /// One frame of the room as `eye` sees it: the light is resolved, then what surfaces send out is kept.
    fn show(&mut self, room: &Room<'_>, eye: Eye, wanted: Wanted) {
        let [w, h] = self.size;
        let (mut depth, mut sent) = (vec![0f32; (w * h) as usize], vec![[0f32; 4]; (w * h) as usize]);
        for y in 0..h {
            for x in 0..w {
                let ndc = [(x as f32 + 0.5) / w as f32 * 2.0 - 1.0, 1.0 - (y as f32 + 0.5) / h as f32 * 2.0];
                let v = [(ndc[0] + eye.moved[0]) / eye.scale[0], (ndc[1] + eye.moved[1]) / eye.scale[1], -1.0];
                let ray = [0, 1, 2].map(|i| (0..3).map(|k| v[k] * eye.axes[k][i]).sum::<f32>());
                let (z, light) = room(eye.at, ray);
                depth[(y * w + x) as usize] = if z.is_finite() { eye.near / z } else { 0.0 };
                sent[(y * w + x) as usize] = [light[0], light[1], light[2], 1.0];
            }
        }
        self.fill(&self.depth, DXGI_FORMAT_R32_FLOAT, 4, bytes(&depth));
        self.fill(&self.sent, DXGI_FORMAT_R32G32B32A32_FLOAT, 16, bytes(&sent));
        self.frame += 1;
        self.record(eye, wanted);
    }

    fn record(&self, eye: Eye, wanted: Wanted) {
        let bound = Bound { depth: self.slot(0), light: self.slot(1), cells: address(&self.cells), points: address(&self.points) };
        self.gpu.run(|l| {
            // SAFETY: an open list; the heap lives as long as the stage.
            unsafe { l.SetDescriptorHeaps(&[Some(self.heap.clone())]) };
            self.ares.light(&self.gpu.device, l, &bound, self.size, eye, self.frame, &wanted).expect("recorded");
            self.ares.keep(l, self.slot(2), &wanted);
        });
    }

    /// The light written for each pixel.
    fn light(&self) -> Vec<[f32; 3]> {
        let pitch = (self.size[0] as usize * 4).next_multiple_of(256);
        let to = committed(&self.gpu.device, D3D12_HEAP_TYPE_READBACK, (pitch * self.size[1] as usize) as u64, D3D12_RESOURCE_FLAG_NONE);
        self.gpu.copy_rows(&self.light, &to, DXGI_FORMAT_R32_UINT, self.size, pitch as u32, false);
        let mut all = Vec::new();
        // SAFETY: rows inside the buffer made for them.
        unsafe {
            let mut p = std::ptr::null_mut();
            to.Map(0, None, Some(&mut p)).expect("mapped");
            for y in 0..self.size[1] as usize {
                let row = std::slice::from_raw_parts(p.cast::<u8>().add(y * pitch).cast::<u32>(), self.size[0] as usize);
                all.extend(row.iter().map(|&v| {
                    let by = ((v >> 27) as f32 - 24.0).exp2();
                    [0, 9, 18].map(|at| (v >> at & 511) as f32 * by)
                }));
            }
        }
        all
    }

    fn mean(&self, x: std::ops::Range<f32>, y: std::ops::Range<f32>) -> [f32; 3] {
        let all = self.part(x, y);
        [0, 1, 2].map(|c| all.iter().map(|p| p[c]).sum::<f32>() / all.len() as f32)
    }

    /// The pixels of a part of the picture, whose sides are 1 long.
    fn part(&self, x: std::ops::Range<f32>, y: std::ops::Range<f32>) -> Vec<[f32; 3]> {
        let [w, h] = self.size.map(|s| s as f32);
        let all = self.light();
        let mut out = Vec::new();
        for py in (y.start * h) as usize..(y.end * h) as usize {
            for px in (x.start * w) as usize..(x.end * w) as usize {
                out.push(all[py * self.size[0] as usize + px]);
            }
        }
        out
    }
}

fn address(of: &ID3D12Resource) -> u64 {
    // SAFETY: a plain question.
    unsafe { of.GetGPUVirtualAddress() }
}

/// Distance along `ray` (whose part along the view is 1) to a plane.
fn plane(at: [f32; 3], ray: [f32; 3], axis: usize, place: f32) -> f32 {
    let t = (place - at[axis]) / ray[axis];
    if t > 0.0 { t } else { f32::INFINITY }
}

/// Only a floor, of no light of its own.
fn floor(at: [f32; 3], ray: [f32; 3]) -> (f32, [f32; 3]) {
    (plane(at, ray, 1, 0.0), [0.0; 3])
}

/// A floor, and four metres ahead a wall that sends out `light`.
fn with_wall(light: [f32; 3]) -> impl Fn([f32; 3], [f32; 3]) -> (f32, [f32; 3]) {
    move |at, ray| {
        let (floor, wall) = (plane(at, ray, 1, 0.0), plane(at, ray, 2, -4.0));
        if floor < wall { (floor, [0.0; 3]) } else { (wall, light) }
    }
}

// Where the floor meets the wall in the picture: 1.6 m below the eye at 4 m, which is 0.944 of the way from the middle to the bottom.
const JUST_BEFORE_THE_WALL: std::ops::Range<f32> = 0.955..0.985;

// ---- On the card ----------------------------------------------------------------------------------------------------------------------------

#[test]
fn an_open_floor_has_all_of_the_light_around() {
    let Some(mut s) = Stage::new([320, 180]) else { return };
    s.around(1.0, 1.0);
    // It looks down, so that the floor fills the lower half.
    for tier in [Tier::Performance, Tier::Balanced, Tier::Quality] {
        (0..4).for_each(|_| s.show(&floor, EYE, Wanted { tier, ..AT_ITS_BEST }));
        let light = s.mean(0.1..0.9, 0.6..0.9);
        assert!((0.93..=1.03).contains(&light[1]), "{tier:?}: {light:?}");
        let least = s.part(0.1..0.9, 0.6..0.9).iter().map(|p| p[1]).fold(f32::MAX, f32::min);
        assert!(least > 0.8, "{tier:?}: a spot has {least}");
    }
    assert!(s.gpu.complaints().is_empty());
}

/// Where everything sends out as much light as there is around, nothing is darker or brighter for standing close by.
#[test]
fn in_even_light_a_corner_is_as_bright_as_the_rest() {
    let Some(mut s) = Stage::new([320, 180]) else { return };
    s.around(1.0, 1.0);
    let room = |at: [f32; 3], ray: [f32; 3]| (with_wall([1.0; 3])(at, ray).0, [1.0; 3]);
    for tier in [Tier::Performance, Tier::Balanced, Tier::Quality] {
        (0..6).for_each(|_| s.show(&room, EYE, Wanted { tier, ..AT_ITS_BEST }));
        let all = s.part(0.0..1.0, 0.0..1.0);
        assert!(all.iter().flatten().all(|v| (v - 1.0).abs() < 0.03), "{tier:?}: {:?}", all.iter().find(|p| p.iter().any(|v| (v - 1.0).abs() >= 0.03)));
    }
}

#[test]
fn where_floor_and_wall_meet_it_is_darker() {
    let Some(mut s) = Stage::new([320, 180]) else { return };
    s.around(1.0, 1.0);
    let room = with_wall([0.0; 3]);
    (0..12).for_each(|_| s.show(&room, EYE, AT_ITS_BEST));
    let corner = s.mean(0.2..0.8, JUST_BEFORE_THE_WALL)[1];
    // High on the wall there is nothing near.
    let open = s.mean(0.2..0.8, 0.1..0.3)[1];
    assert!(corner < 0.75 && corner > 0.3 && open > 0.9, "{corner} in the corner, {open} on the wall");
    // Half of the strength takes half of it away; without any it is as open everywhere.
    (0..12).for_each(|_| s.show(&room, EYE, Wanted { contact: 0.5, ..AT_ITS_BEST }));
    let half = s.mean(0.2..0.8, JUST_BEFORE_THE_WALL)[1];
    assert!(((1.0 - half) / (1.0 - corner) - 0.5).abs() < 0.12, "{half} of {corner}");
    // More than all of it is darker still, and never less than none.
    (0..12).for_each(|_| s.show(&room, EYE, Wanted { contact: 1.5, ..AT_ITS_BEST }));
    let more = s.mean(0.2..0.8, JUST_BEFORE_THE_WALL)[1];
    assert!(more > 0.0 && ((1.0 - more) / (1.0 - corner) - 1.5).abs() < 0.12, "{more} of {corner}");
    (0..12).for_each(|_| s.show(&room, EYE, Wanted { contact: 0.0, ..AT_ITS_BEST }));
    assert!(s.mean(0.2..0.8, JUST_BEFORE_THE_WALL)[1] > 0.95);
}

/// A black wall three metres high, six metres ahead: how much of the light it takes from the floor at some distance from it can be worked out, and that is
/// what is found. (With gaps between the places looked at, or a reach too short, it takes less: the cheaper tiers may, a little.)
#[test]
fn a_wall_takes_as_much_light_as_it_covers() {
    let Some(mut s) = Stage::new([640, 360]) else { return };
    s.around(1.0, 1.0);
    let room = |at: [f32; 3], ray: [f32; 3]| {
        let (floor, wall) = (plane(at, ray, 1, 0.0), plane(at, ray, 2, -6.0));
        let wall = if at[1] + wall * ray[1] < 3.0 { wall } else { f32::INFINITY };
        (floor.min(wall), [0.0; 3])
    };
    let mut wrong = Vec::new();
    for (tier, most) in [(Tier::Performance, 0.14), (Tier::Balanced, 0.08), (Tier::Quality, 0.05)] {
        (0..30).for_each(|_| s.show(&room, EYE, Wanted { tier, ..AT_ITS_BEST }));
        for away in [0.25f32, 0.5, 1.0, 2.0] {
            let y = 0.5 + 0.5 * EYE.at[1] * EYE.scale[1] / (6.0 - away);
            let found = 1.0 - s.mean(0.3..0.7, y - 0.003..y + 0.003)[1];
            let covers = 0.5 * (1.0 - away / away.hypot(3.0));
            println!("{tier:?}, {away} m away: takes {found:.3} of {covers:.3}");
            if (found - covers).abs() > most {
                wrong.push(format!("{tier:?} at {away} m: {found:.3}, not {covers:.3}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_red_wall_tints_the_floor_before_it() {
    let Some(mut s) = Stage::new([320, 180]) else { return };
    s.around(0.2, 0.5);
    let room = with_wall([1.0, 0.1, 0.1]);
    (0..12).for_each(|_| s.show(&room, EYE, AT_ITS_BEST));
    let near = s.mean(0.2..0.8, JUST_BEFORE_THE_WALL);
    assert!(near[0] > near[1] * 1.6 && near[0] > 0.3, "{near:?}");
    // The wall itself, which sees no red, is not tinted.
    let wall = s.mean(0.2..0.8, 0.1..0.3);
    assert!((wall[0] / wall[1] - 1.0).abs() < 0.05, "{wall:?}");
    // Without the bounce there is none on the floor either.
    (0..12).for_each(|_| s.show(&room, EYE, Wanted { bounce: 0.0, ..AT_ITS_BEST }));
    let without = s.mean(0.2..0.8, JUST_BEFORE_THE_WALL);
    assert!((without[0] / without[1] - 1.0).abs() < 0.02, "{without:?}");
}

/// Before a black wall the floor is open to the eye's side only. With directional shade it has more of a light that comes from there and less of one that
/// comes from behind the wall; without, it has as much of either.
#[test]
fn a_covered_place_has_the_light_of_its_open_side() {
    let Some(mut s) = Stage::new([320, 180]) else { return };
    let room = with_wall([0.0; 3]);
    let mut corner = |z: f32, wanted: Wanted| {
        s.around_from([0.0, 0.0, z]);
        (0..12).for_each(|_| s.show(&room, EYE, wanted));
        s.mean(0.2..0.8, JUST_BEFORE_THE_WALL)[1]
    };
    let [open, walled] = [-0.5, 0.5].map(|z| corner(z, AT_ITS_BEST));
    assert!((open / walled - 1.0).abs() < 0.05, "{open} and {walled} without");
    let [open_directed, walled_directed] = [-0.5, 0.5].map(|z| corner(z, DIRECTED));
    println!("without {open} and {walled}, with {open_directed} and {walled_directed}");
    assert!(open_directed > open * 1.05 && walled_directed < walled * 0.95, "{open_directed} of {open}, {walled_directed} of {walled}");
    // With no shade wanted there is no side to it either.
    let [open, walled] = [-0.5, 0.5].map(|z| corner(z, Wanted { contact: 0.0, ..DIRECTED }));
    assert!((open / walled - 1.0).abs() < 0.05, "{open} and {walled} without shade");
}

/// Where nothing is covered, and where the light is the same from everywhere, directional shade changes nothing.
#[test]
fn directional_shade_leaves_open_places_and_even_light_alone() {
    let Some(mut s) = Stage::new([320, 180]) else { return };
    let mut open = |wanted: Wanted| {
        s.around_from([0.0, 0.3, 0.3]);
        (0..6).for_each(|_| s.show(&floor, EYE, wanted));
        s.mean(0.1..0.9, 0.6..0.9)[1]
    };
    let (without, with) = (open(AT_ITS_BEST), open(DIRECTED));
    assert!((with / without - 1.0).abs() < 0.03, "{with}, and {without} without");
    s.around(1.0, 1.0);
    let dark = with_wall([0.0; 3]);
    let mut corner = |wanted: Wanted| {
        (0..12).for_each(|_| s.show(&dark, EYE, wanted));
        s.mean(0.2..0.8, JUST_BEFORE_THE_WALL)[1]
    };
    let (without, with) = (corner(AT_ITS_BEST), corner(DIRECTED));
    assert!((with / without - 1.0).abs() < 0.03, "{with}, and {without} without");
    assert!(s.gpu.complaints().is_empty());
}

/// Switched on and off as one plays: nothing of one is taken for the other's, and the light comes to rest.
#[test]
fn directional_shade_can_be_switched_while_it_runs() {
    let Some(mut s) = Stage::new([321, 181]) else { return };
    s.around_from([0.0, 0.0, -0.5]);
    let room = with_wall([0.5; 3]);
    for wanted in [AT_ITS_BEST, DIRECTED, AT_ITS_BEST, DIRECTED] {
        // (The camera turns: which way a place was open then has to be turned with it.)
        for i in 0..6 {
            let (sin, cos) = (0.02 * i as f32).sin_cos();
            s.show(&room, Eye { axes: [[cos, 0.0, -sin], [0.0, 1.0, 0.0], [sin, 0.0, cos]], ..EYE }, wanted);
        }
        let all = s.light();
        assert!(all.iter().flatten().all(|v| v.is_finite() && *v > 0.05 && *v < 4.0), "{wanted:?}: {:?}", all.iter().find(|p| p.iter().any(|v| !(*v > 0.05 && *v < 4.0))));
    }
    // (What the first one needs is less, so the memory of the second does for all that follow.)
    assert_eq!(s.ares.memory.lock().unwrap().all.len(), 2);
}

/// How much the pixels of a part change from one frame to the next, as a share of their light.
fn flicker(a: &[[f32; 3]], b: &[[f32; 3]]) -> f32 {
    let green = |of: &[[f32; 3]]| of.iter().map(|p| p[1]).sum::<f32>();
    a.iter().zip(b).map(|(a, b)| (a[1] - b[1]).abs()).sum::<f32>() / green(a)
}

#[test]
fn it_comes_to_rest_and_stays_so_as_one_walks() {
    let Some(mut s) = Stage::new([320, 180]) else { return };
    s.around(0.5, 0.5);
    let room = with_wall([0.0; 3]);
    let part = |s: &Stage| s.part(0.2..0.8, 0.9..0.985);
    for tier in [Tier::Performance, Tier::Balanced, Tier::Quality] {
        // (The shade alone: what near things send makes up for a part of it, and hides how restless it is.)
        let wanted = Wanted { tier, bounce: 0.0, ..AT_ITS_BEST };
        // Each frame by itself (all are cuts), then with those before, and then a step of 3 cm sideways in each.
        let mut each = |step: f32, cuts: bool| {
            let mut frames = Vec::new();
            for i in 0..24 {
                if cuts {
                    s.show(&room, Eye { at: [60.0, 1.6, 0.0], ..EYE }, wanted);
                }
                s.show(&room, Eye { at: [step * i as f32, 1.6, 0.0], ..EYE }, wanted);
                frames.push(part(&s));
            }
            frames[20..].windows(2).map(|w| flicker(&w[0], &w[1])).sum::<f32>() / 3.0
        };
        let (alone, still, walking) = (each(0.0, true), each(0.0, false), each(0.03, false));
        println!("{tier:?}: a frame alone flickers by {alone:.4}, with those before {still:.4}, walking {walking:.4}");
        // (The engine's light has 512 steps for each doubling at the least: what is under two of them is none.)
        const STEPS: f32 = 2.0 / 512.0;
        assert!(still < (0.35 * alone).max(STEPS) && walking < (0.5 * alone).max(STEPS), "{tier:?}: {still} and {walking} of {alone}");
    }
}

/// Ghosts without a cut: something stands before the wall and is gone in the next frame. What it hid has the light it always had.
#[test]
fn what_something_hid_has_none_of_its_light() {
    let Some(mut s) = Stage::new([320, 180]) else { return };
    s.around(0.5, 0.5);
    let empty = with_wall([0.2; 3]);
    // A bright red board two metres wide, a metre and a half away, with its foot on the floor.
    let board = |at: [f32; 3], ray: [f32; 3]| {
        let z = plane(at, ray, 2, -1.5);
        let x = at[0] + ray[0] * z;
        if z < empty(at, ray).0 && x.abs() < 1.0 { (z, [4.0, 0.0, 0.0]) } else { empty(at, ray) }
    };
    (0..12).for_each(|_| s.show(&empty, EYE, AT_ITS_BEST));
    let (floor, hidden) = (0.955..0.985, 0.3..0.7);
    let want = s.mean(hidden.clone(), floor.clone());
    (0..12).for_each(|_| s.show(&board, EYE, AT_ITS_BEST));
    s.show(&empty, EYE, AT_ITS_BEST);
    // (In the first frame the bounce still is of what was there; from the second on there is nothing red left to send any.)
    s.show(&empty, EYE, AT_ITS_BEST);
    let got = s.mean(hidden, floor);
    println!("{want:?} before the board stood there, {got:?} two frames after it went");
    assert!(got.iter().zip(want).all(|(g, w)| (g / w - 1.0).abs() < 0.08), "{got:?}, and it was {want:?}");
}

/// Ghosts: what was lit by a wall that is not there any more.
#[test]
fn behind_a_cut_nothing_of_the_picture_before_is_left() {
    let Some(mut s) = Stage::new([320, 180]) else { return };
    s.around(0.5, 0.5);
    let (red, plain) = (with_wall([3.0, 0.0, 0.0]), with_wall([0.0; 3]));
    let there = Eye { at: [0.0, 1.6, 500.0], ..EYE };
    (0..12).for_each(|_| s.show(&red, EYE, AT_ITS_BEST));
    // (What surfaces send out is of the frame before, so the first frame behind a cut has none of its own.)
    let far = move |at: [f32; 3], ray: [f32; 3]| plain([at[0], at[1], at[2] - 500.0], ray);
    s.show(&far, there, AT_ITS_BEST);
    let after = s.mean(0.2..0.8, JUST_BEFORE_THE_WALL);
    assert!((after[0] / after[1] - 1.0).abs() < 0.02, "{after:?}");
}

/// From daylight into a dark room: the picture's slow mean is still bright, the room is not.
#[test]
fn a_dark_room_is_not_lit_by_the_daylight_left_behind() {
    let Some(mut s) = Stage::new([320, 180]) else { return };
    s.around_after(0.05, 5.0, 5.0, 0.05);
    (0..4).for_each(|_| s.show(&floor, EYE, AT_ITS_BEST));
    let dark = s.mean(0.1..0.9, 0.6..0.9)[1];
    assert!(dark < 0.2, "{dark}");
    // Under an even sky the mean counts as it did.
    s.around(1.0, 1.0);
    (0..4).for_each(|_| s.show(&floor, EYE, AT_ITS_BEST));
    assert!(s.mean(0.1..0.9, 0.6..0.9)[1] > 0.93);
}

/// A dark corner of a lit room, as a car dealer's hall has them: a part of the picture's light is there too. It had next to none, sent out less for that,
/// and so on until the hall was black.
#[test]
fn a_dark_corner_of_a_lit_room_is_not_black() {
    let Some(mut s) = Stage::new([320, 180]) else { return };
    s.around(0.01, 1.0);
    (0..4).for_each(|_| s.show(&floor, EYE, AT_ITS_BEST));
    let corner = s.mean(0.1..0.9, 0.6..0.9)[1];
    assert!(corner > 0.4 && corner < 0.6, "{corner}");
    // The same as one has just come in from the sun, and the hall has lamps: it has their light at once, and was black for seconds.
    s.around_after(0.01, 5.0, 7.0, 0.6);
    (0..4).for_each(|_| s.show(&floor, EYE, AT_ITS_BEST));
    let entered = s.mean(0.1..0.9, 0.6..0.9)[1];
    assert!(entered > 0.4 && entered < 1.2, "{entered}");
}

/// Sizes that are no multiple of anything, a picture that is moved by part of a pixel, and the sky: light everywhere, and a number.
#[test]
fn it_knows_what_it_takes_once_the_card_has_said_so() {
    let Some(mut s) = Stage::new([640, 360]) else { return };
    s.around(0.5, 0.5);
    s.show(&with_wall([0.5; 3]), EYE, AT_ITS_BEST);
    assert_eq!((s.ares.cost(), s.ares.lights(s.frame), s.ares.lights(s.frame + 1000)), (None, true, false));
    for _ in 0..2 * TIMED {
        s.record(EYE, AT_ITS_BEST);
        s.frame += 1;
    }
    let cost = s.ares.cost().expect("answers of the card's clock");
    assert!(cost > 0.001 && cost < 50.0, "{cost} ms");
}

#[test]
fn every_pixel_of_odd_pictures_has_light() {
    for size in [[321, 181], [17, 9], [1, 1]] {
        let Some(mut s) = Stage::new(size) else { return };
        s.around(1.0, 1.0);
        let room = |at: [f32; 3], ray: [f32; 3]| if ray[1] > 0.1 { (f32::INFINITY, [4.0; 3]) } else { with_wall([f32::NAN, 1.0, f32::INFINITY])(at, ray) };
        for i in 0..5 {
            s.show(&room, Eye { moved: [0.3 / size[0] as f32 * (i % 2) as f32, 0.0], ..EYE }, AT_ITS_BEST);
        }
        let all = s.light();
        assert_eq!(all.len(), (size[0] * size[1]) as usize);
        assert!(all.iter().flatten().all(|v| v.is_finite() && *v > 0.1 && *v < 8.0), "{size:?}: {:?}", all.iter().find(|p| p.iter().any(|v| !(*v > 0.1 && *v < 8.0))));
    }
}

/// How long the card takes for each tier at the sizes the game draws in. `cargo test ares -- --ignored --nocapture`
#[test]
#[ignore = "a measurement"]
fn how_long_it_takes() {
    for size in [[1280, 720], [1707, 960], [2560, 1440]] {
        let Some(mut s) = Stage::new(size) else { return };
        s.around(0.5, 0.5);
        let room = with_wall([0.8; 3]);
        for tier in [Tier::Performance, Tier::Balanced, Tier::Quality] {
            let wanted = Wanted { tier, ..AT_ITS_BEST };
            s.show(&room, EYE, wanted);
            // (A card that has little to do slows its clock down: it is kept at work before and while it is measured.)
            let mut all: Vec<f64> = (0..12).map(|_| timed(&mut s, wanted)).skip(4).collect();
            all.sort_by(f64::total_cmp);
            println!("{}x{} {tier:?}: {:.2} ms a frame ({:.2} to {:.2}), {} MB", size[0], size[1], all[4], all[0], all[7], bytes_for(size, false) >> 20);
        }
    }
}

/// Milliseconds for one frame, of forty in a row.
fn timed(s: &mut Stage, wanted: Wanted) -> f64 {
    const FRAMES: u64 = 40;
    let read = committed(&s.gpu.device, D3D12_HEAP_TYPE_READBACK, 16, D3D12_RESOURCE_FLAG_NONE);
    let desc = D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: 2, NodeMask: 0 };
    let bound = Bound { depth: s.slot(0), light: s.slot(1), cells: address(&s.cells), points: address(&s.points) };
    s.frame += FRAMES;
    // SAFETY: a list of our own that has run before its queries are read.
    unsafe {
        let mut heap: Option<ID3D12QueryHeap> = None;
        s.gpu.device.CreateQueryHeap(&desc, &mut heap).expect("queries");
        let heap = heap.expect("queries");
        s.gpu.run(|l| {
            l.SetDescriptorHeaps(&[Some(s.heap.clone())]);
            l.EndQuery(&heap, D3D12_QUERY_TYPE_TIMESTAMP, 0);
            for n in 1..=FRAMES {
                s.ares.light(&s.gpu.device, l, &bound, s.size, EYE, s.frame - FRAMES + n, &wanted).expect("recorded");
                s.ares.keep(l, s.slot(2), &wanted);
            }
            l.EndQuery(&heap, D3D12_QUERY_TYPE_TIMESTAMP, 1);
            l.ResolveQueryData(&heap, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, &read, 0);
        });
        let mut p = std::ptr::null_mut();
        read.Map(0, None, Some(&mut p)).expect("mapped");
        let t = p.cast::<u64>();
        (*t.add(1) - *t) as f64 * 1000.0 / s.gpu.queue.GetTimestampFrequency().expect("a clock") as f64 / FRAMES as f64
    }
}
