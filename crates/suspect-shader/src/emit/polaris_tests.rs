//! Tests of the Polaris translation axes: host minimum wave, emulated barycentrics and the emulated mesh path (`super::mesh_emu`).

use super::container::{self, SigElement};
use super::{lower, mesh_emu, signature};
use crate::dxbc::{Container, FourCC, Part};
use crate::native::{ComputeIo, HwStage, MeshIo, NativeProgram, RootParam, RootType, StageIo};
use crate::{ShaderError, io, ir, resource, structure};

const S_ENDPGM: u32 = 0xBF81_0000;

/// VOP1 `op vdst, src0` (`src0`: 0..105 = SGPR, 256..511 = VGPR).
const fn vop1(op: u16, vdst: u8, src0: u16) -> u32 {
    0x7E00_0000 | (vdst as u32) << 17 | (op as u32) << 9 | (src0 as u32 & 0x1FF)
}

fn program(stage: HwStage, words: &[u32], wave64: bool, layout: Vec<RootParam>, io_stage: StageIo) -> NativeProgram {
    NativeProgram {
        stage,
        wave64,
        vgprs: 8,
        layout,
        used: Vec::new(),
        io: io_stage,
        code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
    }
}

fn lower_program(native: &NativeProgram, inputs: Vec<SigElement>, outputs: Vec<SigElement>, prims: Vec<SigElement>, mesh_stride: u32) -> Result<lower::Lowered, ShaderError> {
    let p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir::build");
    let st = structure::structure(&p).expect("structure");
    let res = resource::track(&p, &native.layout, native.stage, Some(&st)).expect("resource::track");
    let stage_io = io::raise(&p, native).expect("io::raise");
    lower::lower(&lower::Parts { native, p: &p, st: &st, io: &stage_io, res: &res, inputs, outputs, prims, mesh_stride })
}

fn elements(dxil: &[u8], fourcc: FourCC) -> Vec<SigElement> {
    let c = Container::parse(dxil).expect("container");
    match c.part(fourcc) {
        Some(part) => signature(part.data).expect("signature"),
        None => Vec::new(),
    }
}

fn position() -> SigElement {
    SigElement { name: "SV_Position".into(), index: 0, kind: 3, comp: 9, interp: 4, row: Some(0), col: 0, cols: 4, usage: 0, half: false }
}

fn texcoord(index: u32, row: u32, cols: u8) -> SigElement {
    SigElement { name: "TEXCOORD".into(), index, kind: 0, comp: 9, interp: 2, row: Some(row), col: 0, cols, usage: 0, half: false }
}

/// A console mesh program of 32 threads, at most `max_v` vertices and `max_p` primitives, with no exports.
fn mesh_program(max_v: u32, max_p: u32) -> NativeProgram {
    let words = [vop1(0x001, 0, 256 + 1), S_ENDPGM];
    program(
        HwStage::Ms,
        &words,
        false,
        Vec::new(),
        StageIo::Ms(MeshIo { outputs: Vec::new(), clip_cntl: 0, threads: 32, max_vertices: max_v, max_primitives: max_p, topology: 2, lds_bytes: 0 }),
    )
}

/// The emulated mesh path: the console mesh program becomes a compute program that writes its records to the pool, and the unpack vertex program draws them.
#[test]
fn emulated_mesh_writes_a_pool_and_the_vertex_program_draws_it() {
    let outputs = vec![position(), texcoord(0, 1, 2)];
    let prims = vec![texcoord(1, 0, 1)];
    let osg1 = container::signature(&outputs, false);
    let psg1 = container::signature(&prims, false);
    let native = mesh_program(3, 1);
    let p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir::build");
    let st = structure::structure(&p).expect("structure");
    let res = resource::track(&p, &native.layout, native.stage, Some(&st)).expect("resource::track");
    let stage_io = io::raise(&p, &native).expect("io::raise");
    let c = Container {
        digest: [0; 16],
        version: (0, 0),
        size: 0,
        parts: vec![
            Part { fourcc: FourCC::OSG1, offset: 0, data: &osg1 },
            Part { fourcc: FourCC::PSG1, offset: 0, data: &psg1 },
        ],
        raw: &[],
    };
    mesh_emu::take_last();
    let compute = lower::with_mesh_emulation(|| super::emit(&c, &native, &p, &st, &stage_io, &res)).expect("emit");
    let emu = mesh_emu::take_last().expect("emulated mesh data");
    assert_eq!((emu.threads, emu.max_vertices, emu.max_primitives), (32, 3, 1));
    assert_eq!((emu.vertex_dwords, emu.prim_dwords), (6, 1));
    assert_eq!((emu.vertex_outputs.len(), emu.prim_outputs.len()), (2, 1));
    assert_eq!([emu.vertex_outputs[0].dword_offset, emu.vertex_outputs[1].dword_offset, emu.prim_outputs[0].dword_offset], [0, 4, 0]);
    assert_eq!(emu.index_bytes(), 4);
    assert_eq!(emu.vertex_stride_bytes(), 24);
    assert_eq!(emu.prim_offset_bytes(), 4 + 3 * 24);
    assert_eq!(emu.prim_stride_bytes(), 4);
    assert_eq!(emu.group_bytes(), 4 + 72 + 4);
    // The compute program: no graphics signatures, the pool as a root UAV, the group-base host word, no WaveSize.
    assert_eq!(compute.root_uavs, vec![mesh_emu::MESH_EMU_UAV]);
    assert!(compute.user_data.iter().any(|u| u.root == RootType::Other(super::USER_GROUP_BASE)), "{:?}", compute.user_data);
    assert!(elements(&compute.dxil, FourCC::OSG1).is_empty());
    assert!(elements(&compute.dxil, FourCC::ISG1).is_empty());
    let c = Container::parse(&compute.dxil).expect("compute container");
    let dxil = c.part(FourCC::DXIL).expect("DXIL part");
    assert!(!dxil.data.is_empty());

    // The unpack vertex program.
    let vertex = mesh_emu::unpack_vertex_shader(&emu).expect("unpack vertex program");
    assert_eq!(vertex.stage, HwStage::Vs);
    assert_eq!(vertex.root_srvs, vec![mesh_emu::MESH_EMU_SRV]);
    assert!(vertex.root_uavs.is_empty());
    let inputs = elements(&vertex.dxil, FourCC::ISG1);
    assert_eq!(inputs.len(), 1);
    assert_eq!((inputs[0].name.as_str(), inputs[0].kind), ("SV_VertexID", 1));
    let outs = elements(&vertex.dxil, FourCC::OSG1);
    let named = |name: &str, index: u32| outs.iter().filter(|e| e.name == name && e.index == index).collect::<Vec<_>>();
    assert_eq!(named("SV_Position", 0).len(), 1);
    assert_eq!(named("TEXCOORD", 0).len(), 1);
    assert_eq!(named("TEXCOORD", 1).len(), 1);
    for mode in 2..=7u32 {
        let e = named(mesh_emu::BARYCENTRICS_SEMANTIC, mode);
        assert_eq!(e.len(), 1, "barycentric mode {mode}");
        assert_eq!((e[0].cols, e[0].comp, e[0].kind), (3, 9, 0));
    }
    assert_eq!(outs.len(), 3 + 6);
    // Rows are packed within the vertex shader's 32 registers without overlap.
    let mut used = [0u8; 32];
    for e in &outs {
        let row = e.row.expect("row") as usize;
        assert!(row < 32);
        let bits = ((1u8 << e.cols) - 1) << e.col;
        assert_eq!(used[row] & bits, 0, "overlap at row {row}");
        used[row] |= bits;
    }
    assert!(!super::needs_emulated_barycentrics(&vertex.dxil));
}

/// Without the emulated path the same mesh program is a host mesh program: no pool, a mesh output signature.
#[test]
fn a_mesh_program_without_emulation_is_not_emulated() {
    let outputs = vec![position()];
    let osg1 = container::signature(&outputs, false);
    let native = mesh_program(3, 1);
    let p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir::build");
    let st = structure::structure(&p).expect("structure");
    let res = resource::track(&p, &native.layout, native.stage, Some(&st)).expect("resource::track");
    let stage_io = io::raise(&p, &native).expect("io::raise");
    let c = Container {
        digest: [0; 16],
        version: (0, 0),
        size: 0,
        parts: vec![Part { fourcc: FourCC::OSG1, offset: 0, data: &osg1 }],
        raw: &[],
    };
    mesh_emu::take_last();
    let shader = super::emit(&c, &native, &p, &st, &stage_io, &res).expect("emit");
    assert!(mesh_emu::take_last().is_none());
    assert_eq!(shader.stage, HwStage::Ms);
    assert!(!shader.root_uavs.contains(&mesh_emu::MESH_EMU_UAV));
    assert_eq!(elements(&shader.dxil, FourCC::OSG1).len(), 1);
}

/// A pixel program whose console signature declares `SV_Barycentrics`: on a host without it, the element becomes an ordinary `MARS_BARYCENTRICS` input in a register of its own.
#[test]
fn a_host_without_barycentrics_reads_them_as_an_ordinary_input() {
    let words: Vec<u32> = (0..4u8).map(|i| vop1(0x001, 4 + i, i as u16)).chain([0xF800_180F, 0x0706_0504, S_ENDPGM]).collect();
    let native = program(
        HwStage::Ps,
        &words,
        false,
        vec![RootParam { root: RootType::Constants, table_offset_dwords: 0, sgprs: 4, base_register: 0, user_data: 0, slot: 0 }],
        StageIo::Ps { inputs: Vec::new(), input_addr: 0, db_shader_control: 0, cb_shader_mask: 0, patches: Vec::new() },
    );
    let inputs = vec![SigElement { name: "SV_Barycentrics".into(), index: 0, kind: 28, comp: 9, interp: 2, row: None, col: 0, cols: 3, usage: 0, half: false }];
    let target = SigElement { name: "SV_Target".into(), index: 0, kind: 16, comp: 9, interp: 0, row: Some(0), col: 0, cols: 4, usage: 15, half: false };

    super::lower::TEST_HOST_BARYCENTRICS.set(Some(false));
    let emulated = lower_program(&native, inputs.clone(), vec![target.clone()], Vec::new(), 0).expect("lower");
    super::lower::TEST_HOST_BARYCENTRICS.set(Some(true));
    let native_bary = lower_program(&native, inputs, vec![target], Vec::new(), 0).expect("lower");
    super::lower::TEST_HOST_BARYCENTRICS.set(None);

    let ins = elements(&emulated.dxil, FourCC::ISG1);
    let ours: Vec<_> = ins.iter().filter(|e| e.name == mesh_emu::BARYCENTRICS_SEMANTIC).collect();
    assert_eq!(ours.len(), 1, "{ins:?}");
    assert_eq!((ours[0].index, ours[0].kind, ours[0].comp, ours[0].cols), (2, 0, 9, 3));
    assert!(ours[0].row.is_some(), "a register of its own");
    assert!(ins.iter().all(|e| e.kind != 28), "{ins:?}");
    assert!(super::needs_emulated_barycentrics(&emulated.dxil));
    // The host with `SV_Barycentrics` keeps the system value.
    let ins = elements(&native_bary.dxil, FourCC::ISG1);
    assert!(ins.iter().any(|e| e.kind == 28), "{ins:?}");
    assert!(ins.iter().all(|e| e.name != mesh_emu::BARYCENTRICS_SEMANTIC));
    assert!(!super::needs_emulated_barycentrics(&native_bary.dxil));
}

fn console_lane_cs(threads: [u32; 3]) -> NativeProgram {
    // v_mbcnt_lo_u32_b32 v0, -1, 0: reads the lane's number, which needs the console's lanes.
    let words = [0xD765_0000, 193 | 128 << 9, S_ENDPGM];
    program(HwStage::Cs, &words, false, Vec::new(), StageIo::Cs(ComputeIo { rsrc2: 0, threads }))
}

/// A console wave32 compute program that reads lanes: `WaveSize(32)` on a host that runs waves of 32, none on a host of 64-lane waves only when the group is one console wave.
#[test]
fn wave_size_32_is_gated_on_the_host_minimum_wave() {
    let cs = console_lane_cs([32, 1, 1]);
    super::lower::TEST_HOST_MIN_WAVE.set(None);
    let lowered = lower_program(&cs, Vec::new(), Vec::new(), Vec::new(), 0).expect("lower");
    assert_eq!(lowered.wave_size, Some(32));
    super::lower::TEST_HOST_MIN_WAVE.set(Some(64));
    let lowered = lower_program(&cs, Vec::new(), Vec::new(), Vec::new(), 0).expect("lower");
    assert_eq!(lowered.wave_size, None, "no WaveSize(32) on a host of 64-lane waves");
    super::lower::TEST_HOST_MIN_WAVE.set(Some(32));
    let lowered = lower_program(&cs, Vec::new(), Vec::new(), Vec::new(), 0).expect("lower");
    assert_eq!(lowered.wave_size, Some(32));
    super::lower::TEST_HOST_MIN_WAVE.set(None);
}

/// A console wave32 group of two console waves on a host of 64-lane waves only is refused (twin32 is not implemented), naming what is missing.
#[test]
fn a_multi_wave_console_wave32_group_is_refused_on_a_wave64_only_host() {
    let cs = console_lane_cs([64, 1, 1]);
    super::lower::TEST_HOST_MIN_WAVE.set(None);
    let lowered = lower_program(&cs, Vec::new(), Vec::new(), Vec::new(), 0).expect("lower");
    assert_eq!(lowered.wave_size, Some(32));
    super::lower::TEST_HOST_MIN_WAVE.set(Some(64));
    let refused = lower_program(&cs, Vec::new(), Vec::new(), Vec::new(), 0);
    super::lower::TEST_HOST_MIN_WAVE.set(None);
    match refused {
        Err(ShaderError::Unsupported { what, .. }) => assert!(what.contains("wave64-only"), "{what}"),
        Err(other) => panic!("expected an unsupported refusal, got {other:?}"),
        Ok(_) => panic!("expected an unsupported refusal"),
    }
}
