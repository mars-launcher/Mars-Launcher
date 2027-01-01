//! The emulated mesh path (`super::translate_mesh_emu`): a console mesh program
//! as a compute program that writes its vertices, its per-primitive values and
//! its packed primitive indices into a raw buffer, and a vertex program that
//! draws that buffer as ordinary triangles.
//!
//! The pool is a raw buffer (`u<MESH_EMU_UAV>, space 1` written by the compute
//! program, `t<MESH_EMU_SRV>, space 1` read by the vertex program). Its first
//! [`SLOT_MAP_BYTES`] bytes are the indirect slot map: a dispatch whose groups
//! are numbered by an indirect argument reads there the group's place in the
//! pool (`INDIRECT_SLOT_MAP_FLAG` in the host's group-base word). After the
//! slot map, group `g` owns one slice of [`MeshEmu::group_bytes`] bytes:
//! `max_primitives` packed index words (9 bits a vertex, bit 31 culled), then
//! `max_vertices` vertex records, then `max_primitives` primitive records.
//!
//! The unpack vertex program draws `max_primitives * 3` vertices for each group
//! of the pool: `SV_VertexID / 3` is the primitive, `% 3` the corner. It reads
//! the packed index of its corner, the vertex record that names and, for
//! per-primitive outputs, the primitive record; a culled primitive (or one
//! naming a vertex past the declared count) writes a quiet NaN position, which
//! the rasterizer drops. It also writes the emulated barycentrics
//! ([`BARYCENTRICS_SEMANTIC`]) of every interpolation mode: the weights of the
//! three corners as unit vectors, interpolated by the rasterizer into the
//! weights a pixel program without `SV_Barycentrics` reads.

use super::bitcode::{Attr, Bin, Cast, Term, V, pred};
use super::container::SigElement;
use super::shader::Shader;
use super::{HostShader, UserData};
use crate::ShaderError;
use crate::native::HwStage;

/// The root UAV (`u<slot>, space 1`) of the emulated compute program's output
/// pool. Below `FIRST_TAKEN_OUT` (128), where a root register is the title's
/// own root parameter; no root signature of the title reaches it.
pub const MESH_EMU_UAV: u8 = 127;
/// The root SRV (`t<slot>, space 1`) of the unpack vertex program's read of
/// the pool: the system view slot every root signature of the renderer has
/// (`plan::SYSTEM_VIEWS`), unused before the emulated path.
pub const MESH_EMU_SRV: u8 = 254;
/// Bytes at the front of the pool for the indirect slot map.
pub const SLOT_MAP_BYTES: u32 = 64 * 1024;
/// The host's group-base word (`USER_GROUP_BASE`) that says the group's place
/// comes from the slot map rather than from the word itself.
pub const INDIRECT_SLOT_MAP_FLAG: u32 = u32::MAX;
/// The semantic of emulated barycentrics, as an ordinary input of a pixel
/// program and an output of the vertex program that writes them: index = the
/// interpolation mode (2 to 7), three columns (the weights of corners 0, 1
/// and 2).
pub const BARYCENTRICS_SEMANTIC: &str = "MARS_BARYCENTRICS";

/// One vertex or per-primitive output of the emulated mesh program, at its
/// dword offset in the group's record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeshOutput {
    pub name: String,
    pub index: u32,
    pub kind: u8,
    pub comp: u8,
    pub interp: u8,
    pub row: Option<u32>,
    pub col: u8,
    pub cols: u8,
    pub usage: u8,
    pub half: bool,
    pub dword_offset: u32,
}

/// What the host needs to lay out the pool and draw it: the group's records.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeshEmu {
    pub threads: u32,
    pub max_vertices: u32,
    pub max_primitives: u32,
    pub vertex_dwords: u32,
    pub prim_dwords: u32,
    pub vertex_outputs: Vec<MeshOutput>,
    pub prim_outputs: Vec<MeshOutput>,
}

impl MeshEmu {
    /// Bytes of one group's packed index words.
    pub fn index_bytes(&self) -> u32 {
        self.max_primitives * 4
    }

    /// Byte offset of the group's vertex records.
    pub fn vertex_offset_bytes(&self) -> u32 {
        self.index_bytes()
    }

    /// Bytes of one vertex record.
    pub fn vertex_stride_bytes(&self) -> u32 {
        self.vertex_dwords * 4
    }

    /// Byte offset of the group's primitive records.
    pub fn prim_offset_bytes(&self) -> u32 {
        self.vertex_offset_bytes() + self.max_vertices * self.vertex_stride_bytes()
    }

    /// Bytes of one primitive record.
    pub fn prim_stride_bytes(&self) -> u32 {
        self.prim_dwords * 4
    }

    /// Bytes of one group's slice of the pool.
    pub fn group_bytes(&self) -> u32 {
        self.prim_offset_bytes() + self.max_primitives * self.prim_stride_bytes()
    }
}

thread_local! {
    /// The emulated mesh data of the last translation on this thread
    /// ([`super::translate_mesh_emu`]).
    static LAST: std::cell::RefCell<Option<MeshEmu>> = const { std::cell::RefCell::new(None) };
}

/// Keeps the emulated mesh data of a translation that succeeded.
pub(super) fn set_last(emu: Option<MeshEmu>) {
    LAST.with(|l| *l.borrow_mut() = emu);
}

/// Takes the emulated mesh data of the last translation on this thread.
pub(super) fn take_last() -> Option<MeshEmu> {
    LAST.with(|l| l.borrow_mut().take())
}

/// What the unpack vertex program reads for one output element.
#[derive(Clone, Copy)]
enum Source {
    /// `dword` of the vertex record.
    Vertex(u32),
    /// `dword` of the primitive record.
    Prim(u32),
    /// The weights of the three corners (emulated barycentrics).
    Weight,
    /// A constant nought (a position the mesh program does not write).
    Zero,
}

/// The vertex program that draws the pool of an emulated mesh program: reads
/// `t<MESH_EMU_SRV>, space 1` at `SV_VertexID` and writes the mesh program's
/// vertex and per-primitive outputs plus [`BARYCENTRICS_SEMANTIC`] for every
/// interpolation mode.
pub fn unpack_vertex_shader(emu: &MeshEmu) -> Result<HostShader, ShaderError> {
    let unsupported = |what| ShaderError::Unsupported { offset: 0, what };
    if emu.max_primitives == 0 || emu.max_vertices == 0 {
        return Err(unsupported("an emulated mesh program without vertices or primitives"));
    }
    let mut s = Shader::new(false);
    s.inputs = vec![SigElement {
        name: "SV_VertexID".into(),
        index: 0,
        kind: 1,
        comp: 5,
        interp: 0,
        row: Some(0),
        col: 0,
        cols: 1,
        usage: 1,
        half: false,
    }];
    // Output elements packed into the 32 rows of a vertex shader's outputs.
    let mut used: Vec<u8> = Vec::new();
    let mut outs: Vec<(SigElement, Source)> = Vec::new();
    let mut push = |s: &mut Shader, used: &mut Vec<u8>, mut e: SigElement, src: Source| -> Result<(), ShaderError> {
        if e.cols == 0 || e.cols > 4 {
            return Err(unsupported("a mesh output of more than four components"));
        }
        let (row, col) = {
            let mut got = None;
            for (r, m) in used.iter_mut().enumerate() {
                for c in 0..=(4u8.saturating_sub(e.cols)) {
                    let bits = ((1u8 << e.cols) - 1) << c;
                    if *m & bits == 0 {
                        *m |= bits;
                        got = Some((r as u32, c));
                        break;
                    }
                }
                if got.is_some() {
                    break;
                }
            }
            match got {
                Some(g) => g,
                None => {
                    if used.len() >= 32 {
                        return Err(unsupported("a mesh output signature beyond the vertex shader's 32 registers"));
                    }
                    let row = used.len() as u32;
                    used.push((1u8 << e.cols) - 1);
                    (row, 0)
                }
            }
        };
        e.row = Some(row);
        e.col = col;
        e.usage = 0;
        e.half = false;
        s.outputs.push(e.clone());
        outs.push((e, src));
        Ok(())
    };
    for o in &emu.vertex_outputs {
        let e = SigElement {
            name: o.name.clone(),
            index: o.index,
            kind: o.kind,
            comp: o.comp,
            interp: o.interp,
            row: None,
            col: 0,
            cols: o.cols,
            usage: 0,
            half: false,
        };
        push(&mut s, &mut used, e, Source::Vertex(o.dword_offset))?;
    }
    for o in &emu.prim_outputs {
        let e = SigElement {
            name: o.name.clone(),
            index: o.index,
            kind: o.kind,
            comp: o.comp,
            interp: o.interp,
            row: None,
            col: 0,
            cols: o.cols,
            usage: 0,
            half: false,
        };
        push(&mut s, &mut used, e, Source::Prim(o.dword_offset))?;
    }
    for mode in 2u32..=7 {
        let e = SigElement {
            name: BARYCENTRICS_SEMANTIC.into(),
            index: mode,
            kind: 0,
            comp: 9,
            interp: 0,
            row: None,
            col: 0,
            cols: 3,
            usage: 0,
            half: false,
        };
        push(&mut s, &mut used, e, Source::Weight)?;
    }
    if !emu.vertex_outputs.iter().any(|o| o.kind == 3) {
        let e = SigElement {
            name: "SV_Position".into(),
            index: 0,
            kind: 3,
            comp: 9,
            interp: 4,
            row: None,
            col: 0,
            cols: 4,
            usage: 0,
            half: false,
        };
        push(&mut s, &mut used, e, Source::Zero)?;
    }

    let b = s.entry;
    let i32t = s.t.i32;
    let f32t = s.t.f32;
    let k0 = s.m.i32(0);
    let undef = s.m.undef(i32t);
    let srv = s.root_srv_handle(MESH_EMU_SRV);
    let load = |s: &mut Shader, block: usize, addr: V| -> V {
        let args = [srv, addr, undef, s.m.i8(1), s.m.i32(4)];
        let r = s.op(block, "rawBufferLoad.i32", Attr::ReadOnly, s.t.res_ret, 139, &args);
        let f = s.m.extract(block, r, 0);
        s.m.cast(block, Cast::Bitcast, f, i32t)
    };
    let vid_args = [s.m.i32(0), s.m.i32(0), s.m.i8(0), undef];
    let vid = s.op(b, "loadInput.i32", Attr::ReadNone, i32t, 4, &vid_args);
    let k3 = s.m.i32(3);
    let tri = s.m.bin(b, Bin::UDiv, vid, k3);
    let corner = s.m.bin(b, Bin::URem, vid, k3);
    let mp = s.m.i32(emu.max_primitives);
    let group = s.m.bin(b, Bin::UDiv, tri, mp);
    let prim = s.m.bin(b, Bin::URem, tri, mp);
    let group_bytes = s.m.i32(emu.group_bytes());
    let slice = s.m.bin(b, Bin::Mul, group, group_bytes);
    let map_bytes = s.m.i32(SLOT_MAP_BYTES);
    let gbase = s.m.bin(b, Bin::Add, slice, map_bytes);
    let k2 = s.m.i32(2);
    let prim_off = s.m.bin(b, Bin::Shl, prim, k2);
    let idx_addr = s.m.bin(b, Bin::Add, gbase, prim_off);
    let word = load(&mut s, b, idx_addr);
    let mut culled = s.m.cmp(b, pred::SLT, word, k0);
    let k10 = s.m.i32(10);
    let shift = s.m.bin(b, Bin::Mul, corner, k10);
    let mask9 = s.m.i32(0x1ff);
    let shifted = s.m.bin(b, Bin::LShr, word, shift);
    let raw_idx = s.m.bin(b, Bin::And, shifted, mask9);
    let max_v = s.m.i32(emu.max_vertices);
    let past = s.m.cmp(b, pred::IUGE, raw_idx, max_v);
    culled = s.m.bin(b, Bin::Or, culled, past);
    let idx = s.m.select(b, culled, k0, raw_idx);
    let v_off = s.m.i32(emu.vertex_offset_bytes());
    let v_stride = s.m.i32(emu.vertex_stride_bytes());
    let v_rel = s.m.bin(b, Bin::Mul, idx, v_stride);
    let v_off2 = s.m.bin(b, Bin::Add, v_off, v_rel);
    let vbase = s.m.bin(b, Bin::Add, gbase, v_off2);
    let p_off = s.m.i32(emu.prim_offset_bytes());
    let p_stride = s.m.i32(emu.prim_stride_bytes());
    let p_rel = s.m.bin(b, Bin::Mul, prim, p_stride);
    let p_off2 = s.m.bin(b, Bin::Add, p_off, p_rel);
    let pbase = s.m.bin(b, Bin::Add, gbase, p_off2);
    let nan = s.m.f32(0x7fc0_0000);
    let zero_f = s.m.f32(0);
    let one_f = s.m.f32(0x3f80_0000);

    for (id, (el, src)) in outs.iter().enumerate() {
        let base = match src {
            Source::Vertex(_) => vbase,
            Source::Prim(_) => pbase,
            _ => vbase,
        };
        let base_dword = match src {
            Source::Vertex(d) | Source::Prim(d) => *d,
            _ => 0,
        };
        let is_pos = el.kind == 3;
        for c in 0..el.cols {
            let col = el.col + c;
            let (suffix, x) = match src {
                Source::Weight => {
                    let kc = s.m.i32(u32::from(c));
                    let is_corner = s.m.cmp(b, pred::EQ, corner, kc);
                    let v = s.m.select(b, is_corner, one_f, zero_f);
                    (".f32", v)
                }
                Source::Zero => {
                    let v = if is_pos { nan } else { zero_f };
                    (".f32", v)
                }
                Source::Vertex(_) | Source::Prim(_) => {
                    let dword = base_dword + u32::from(c);
                    let disp = s.m.i32(dword * 4);
                    let addr = s.m.bin(b, Bin::Add, base, disp);
                    let x = load(&mut s, b, addr);
                    if el.comp == 9 {
                        let xf = s.m.cast(b, Cast::Bitcast, x, f32t);
                        let fallback = if is_pos { nan } else { zero_f };
                        let v = s.m.select(b, culled, fallback, xf);
                        (".f32", v)
                    } else {
                        let v = s.m.select(b, culled, k0, x);
                        (".i32", v)
                    }
                }
            };
            s.outputs[id].usage |= 1 << col;
            let args = [s.m.i32(id as u32), s.m.i32(0), s.m.i8(col), x];
            s.op(b, &format!("storeOutput{suffix}"), Attr::NoUnwind, s.t.void, 5, &args);
        }
    }
    s.m.terminate(b, Term::Ret);
    let root_srvs = s.root_srvs.iter().map(|r| r.0).collect();
    let root_uavs = s.root_uavs.iter().map(|r| r.0).collect();
    let dxil = s.finish();
    Ok(HostShader {
        stage: HwStage::Vs,
        dxil,
        user_data: Vec::<UserData>::new(),
        samplers: Vec::new(),
        static_samplers: Vec::new(),
        root_cbvs: Vec::new(),
        root_srvs,
        root_uavs,
        root_indexed_views: Vec::new(),
        half_views: Vec::new(),
        half_accesses: 0,
        lds_meetings: [0; 2],
        constant_reads: Vec::new(),
        slot_views: Vec::new(),
        rooted: Vec::new(),
        tables: Default::default(),
    })
}
