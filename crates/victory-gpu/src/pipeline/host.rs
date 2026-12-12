//! Host pipelines for title pipelines (decision 0007, step 3): the
//! title's graphics state with the translated shaders, under a root
//! signature of our own that the translated shaders' bindings define
//! (`victory_shader::emit`): per stage one block of root constants for the
//! user data, root views for the title's root views, static samplers for
//! the immediate samplers, and directly indexed heaps.

use std::ffi::{CStr, CString};
use std::sync::Arc;

use victory_shader::emit::{MEMORY_SPACE, ROOT_CBV_SPACE, SAMPLER_SPACE, USER_DATA_SPACE};
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::{Interface, PCSTR};

use super::{Shader, Translated};
use crate::host::host;

/// A stream's graphics state, owned (the title's stream lives only for the
/// creation call). Subobjects the stream leaves out keep D3D12's defaults.
pub(crate) struct GraphicsState {
    blend: D3D12_BLEND_DESC,
    sample_mask: u32,
    rasterizer: D3D12_RASTERIZER_DESC,
    depth: D3D12_DEPTH_STENCIL_DESC,
    depth_bounds: bool,
    /// Input elements, their names pointing into `names`.
    inputs: Vec<D3D12_INPUT_ELEMENT_DESC>,
    names: Vec<CString>,
    strip_cut: D3D12_INDEX_BUFFER_STRIP_CUT_VALUE,
    pub(crate) topology: D3D12_PRIMITIVE_TOPOLOGY_TYPE,
    pub(crate) targets: D3D12_RT_FORMAT_ARRAY,
    depth_format: DXGI_FORMAT,
    samples: DXGI_SAMPLE_DESC,
}

impl Default for GraphicsState {
    fn default() -> Self {
        let target = D3D12_RENDER_TARGET_BLEND_DESC {
            SrcBlend: D3D12_BLEND_ONE,
            DestBlend: D3D12_BLEND_ZERO,
            BlendOp: D3D12_BLEND_OP_ADD,
            SrcBlendAlpha: D3D12_BLEND_ONE,
            DestBlendAlpha: D3D12_BLEND_ZERO,
            BlendOpAlpha: D3D12_BLEND_OP_ADD,
            LogicOp: D3D12_LOGIC_OP_NOOP,
            RenderTargetWriteMask: D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8,
            ..Default::default()
        };
        let keep = D3D12_DEPTH_STENCILOP_DESC {
            StencilFailOp: D3D12_STENCIL_OP_KEEP,
            StencilDepthFailOp: D3D12_STENCIL_OP_KEEP,
            StencilPassOp: D3D12_STENCIL_OP_KEEP,
            StencilFunc: D3D12_COMPARISON_FUNC_ALWAYS,
        };
        GraphicsState {
            blend: D3D12_BLEND_DESC {
                RenderTarget: [target; 8],
                ..Default::default()
            },
            sample_mask: u32::MAX,
            rasterizer: D3D12_RASTERIZER_DESC {
                FillMode: D3D12_FILL_MODE_SOLID,
                CullMode: D3D12_CULL_MODE_BACK,
                DepthClipEnable: true.into(),
                ..Default::default()
            },
            depth: D3D12_DEPTH_STENCIL_DESC {
                DepthEnable: true.into(),
                DepthWriteMask: D3D12_DEPTH_WRITE_MASK_ALL,
                DepthFunc: D3D12_COMPARISON_FUNC_LESS,
                StencilReadMask: 0xff,
                StencilWriteMask: 0xff,
                FrontFace: keep,
                BackFace: keep,
                ..Default::default()
            },
            depth_bounds: false,
            inputs: Vec::new(),
            names: Vec::new(),
            strip_cut: D3D12_INDEX_BUFFER_STRIP_CUT_VALUE_DISABLED,
            topology: D3D12_PRIMITIVE_TOPOLOGY_TYPE_UNDEFINED,
            targets: D3D12_RT_FORMAT_ARRAY::default(),
            depth_format: DXGI_FORMAT_UNKNOWN,
            samples: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
        }
    }
}

/// Integer render target formats: D3D12 cannot blend into them.
fn integer_format(f: DXGI_FORMAT) -> bool {
    matches!(
        f,
        DXGI_FORMAT_R32G32B32A32_UINT
            | DXGI_FORMAT_R32G32B32A32_SINT
            | DXGI_FORMAT_R32G32B32_UINT
            | DXGI_FORMAT_R32G32B32_SINT
            | DXGI_FORMAT_R16G16B16A16_UINT
            | DXGI_FORMAT_R16G16B16A16_SINT
            | DXGI_FORMAT_R32G32_UINT
            | DXGI_FORMAT_R32G32_SINT
            | DXGI_FORMAT_R10G10B10A2_UINT
            | DXGI_FORMAT_R8G8B8A8_UINT
            | DXGI_FORMAT_R8G8B8A8_SINT
            | DXGI_FORMAT_R16G16_UINT
            | DXGI_FORMAT_R16G16_SINT
            | DXGI_FORMAT_R32_UINT
            | DXGI_FORMAT_R32_SINT
            | DXGI_FORMAT_R8G8_UINT
            | DXGI_FORMAT_R8G8_SINT
            | DXGI_FORMAT_R16_UINT
            | DXGI_FORMAT_R16_SINT
            | DXGI_FORMAT_R8_UINT
            | DXGI_FORMAT_R8_SINT
    )
}

/// The title's blend state as the host takes it: blending off on integer
/// render targets. The console ignores blending there, and titles leave it
/// on (the world sets it on an `R8_UINT` target), but D3D12 does not allow
/// it: vkd3d-proton refuses such a pipeline with `E_INVALIDARG` ("using
/// integer format is not supported"), and its draws are lost. With one
/// description for every target, each target gets its own copy so the
/// others keep theirs.
fn host_blend(blend: &D3D12_BLEND_DESC, targets: &D3D12_RT_FORMAT_ARRAY) -> D3D12_BLEND_DESC {
    let count = (targets.NumRenderTargets as usize).min(8);
    let per_target = blend.IndependentBlendEnable.as_bool();
    let blends = |i: usize| {
        blend.RenderTarget[if per_target { i } else { 0 }]
            .BlendEnable
            .as_bool()
    };
    if !(0..count).any(|i| integer_format(targets.RTFormats[i]) && blends(i)) {
        return *blend;
    }
    let mut host = *blend;
    if !per_target {
        host.IndependentBlendEnable = true.into();
        host.RenderTarget = [blend.RenderTarget[0]; 8];
    }
    for i in 0..count {
        if integer_format(targets.RTFormats[i]) {
            host.RenderTarget[i].BlendEnable = false.into();
        }
    }
    host
}

impl GraphicsState {
    /// The state of a console native graphics pipeline: the description
    /// carries no separate RGBA/depth state, so start from D3D12's defaults
    /// with a color target (the console's own state blob is not decoded yet),
    /// and take the vertex layout from the input-layout blob.
    ///
    /// The input layout is the compact encoding the shader pack also uses
    /// (an unpadded NUL-terminated name, then six u32 words: semantic index,
    /// DXGI format, input slot, byte offset, slot class and step rate). It is
    /// decoded and checked by [`super::native_input`], so a malformed or
    /// truncated layout is reported rather than becoming no vertex input.
    pub(crate) fn native(
        state_a: &[u8],
        state_b: &[u8],
    ) -> Result<Self, super::native_input::Error> {
        let layout = super::native_input::decode(state_b)?;
        let mut state = Self::default();
        state.rasterizer.CullMode = D3D12_CULL_MODE_NONE;
        // A bad or missing target count must not discard an otherwise valid
        // layout: that would recreate the silent zero-input failure this
        // function now rejects. Keep D3D12 defaults and still publish inputs.
        let rt_count = state_b
            .get(0x25)
            .copied()
            .map(u32::from)
            .filter(|n| *n <= 8)
            .unwrap_or(0);
        if rt_count > 0 {
            let mut targets = D3D12_RT_FORMAT_ARRAY::default();
            targets.NumRenderTargets = rt_count;
            for i in 0..rt_count as usize {
                let format = state_b.get(0x10 + i).copied().unwrap_or(0);
                targets.RTFormats[i] = DXGI_FORMAT(crate::resource::pc_format(format as u32) as i32);
            }
            state.targets = targets;
        }
        let topology = state_b.get(0x26).copied().unwrap_or(3) & 0x0f;
        state.topology = D3D12_PRIMITIVE_TOPOLOGY_TYPE(topology as i32);
        let samples = state_b.get(0x28).copied().unwrap_or(1).max(1);
        state.samples = DXGI_SAMPLE_DESC { Count: samples as u32, Quality: 0 };
        let dsv = state_b.get(0x24).copied().unwrap_or(0);
        state.depth_format = DXGI_FORMAT(crate::resource::pc_format(dsv as u32) as i32);
        if dsv == 0 {
            state.depth.DepthEnable = false.into();
            state.depth.StencilEnable = false.into();
        }
        // State blob A's colour-target registers: CB_SHADER_MASK at +0x78,
        // CB_COLOR_CONTROL at +0x7c, CB_TARGET_MASK at +0xcc and the eight
        // CB_BLENDn_CONTROL words at +0xd0 (mesh pipelines shift by 84).
        let shift = if (380..=420).contains(&state_a.len()) && (state_a.len() - 380) % 8 == 0 {
            0
        } else if (464..=520).contains(&state_a.len()) && (state_a.len() - 464) % 8 == 0 {
            84
        } else {
            0
        };
        let state_word = |at: usize| -> u32 {
            state_a
                .get(at + shift..at + shift + 4)
                .and_then(|b| b.try_into().ok())
                .map(u32::from_le_bytes)
                .unwrap_or(0)
        };
        let shader_mask = state_word(0x78);
        let color_control = state_word(0x7c);
        let target_mask = state_word(0xcc);
        let effective = if color_control & 0x70 == 0 {
            0
        } else {
            shader_mask & target_mask
        };
        let factor = |f: u32, alpha: bool| -> Option<u8> {
            const COLOUR: [u8; 21] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 0, 0, 14, 15, 16, 17, 18, 19, 20, 21];
            let f = f as usize;
            if f >= COLOUR.len() {
                return None;
            }
            if alpha {
                match f {
                    2 => return Some(5),
                    3 => return Some(6),
                    8 => return Some(7),
                    9 => return Some(8),
                    15 => return Some(18),
                    16 => return Some(19),
                    _ => {}
                }
            }
            Some(COLOUR[f])
        };
        let op = |c: u32| -> Option<u8> {
            const OPS: [u8; 5] = [1, 2, 4, 5, 3];
            OPS.get(c as usize).copied().filter(|v| *v != 0)
        };
        let mut blend = state.blend;
        blend.IndependentBlendEnable = true.into();
        let mut any = false;
        for i in 0..8 {
            let mut target = blend.RenderTarget[i];
            target.BlendEnable = false.into();
            target.LogicOpEnable = false.into();
            target.SrcBlend = D3D12_BLEND_ONE;
            target.DestBlend = D3D12_BLEND_ZERO;
            target.BlendOp = D3D12_BLEND_OP_ADD;
            target.SrcBlendAlpha = D3D12_BLEND_ONE;
            target.DestBlendAlpha = D3D12_BLEND_ZERO;
            target.BlendOpAlpha = D3D12_BLEND_OP_ADD;
            target.LogicOp = D3D12_LOGIC_OP_NOOP;
            target.RenderTargetWriteMask = ((effective >> (4 * i)) & 0xf) as u8;
            let control = state_word(0xd0 + 4 * i);
            if control >> 30 & 1 != 0 {
                let separate = control >> 29 & 1 != 0;
                let cs = control & 31;
                let cf = control >> 5 & 7;
                let cd = control >> 8 & 31;
                let as_ = if separate { control >> 16 & 31 } else { cs };
                let af = if separate { control >> 21 & 7 } else { cf };
                let ad = if separate { control >> 24 & 31 } else { cd };
                let (Some(src), Some(dst), Some(bo), Some(srca), Some(dsta), Some(boa)) = (
                    factor(cs, false),
                    factor(cd, false),
                    op(cf),
                    factor(as_, true),
                    factor(ad, true),
                    op(af),
                ) else {
                    continue;
                };
                target.BlendEnable = true.into();
                target.SrcBlend = D3D12_BLEND(src as i32);
                target.DestBlend = D3D12_BLEND(dst as i32);
                target.BlendOp = D3D12_BLEND_OP(bo as i32);
                target.SrcBlendAlpha = D3D12_BLEND(srca as i32);
                target.DestBlendAlpha = D3D12_BLEND(dsta as i32);
                target.BlendOpAlpha = D3D12_BLEND_OP(boa as i32);
                any = true;
            }
            blend.RenderTarget[i] = target;
        }
        blend.AlphaToCoverageEnable = false.into();
        state.blend = blend;
        let _ = any;
        for input in layout {
            let name = CString::new(input.semantic)
                .map_err(|_| super::native_input::Error::SemanticInteriorNul { at: 0 })?;
            state.inputs.push(D3D12_INPUT_ELEMENT_DESC {
                SemanticName: PCSTR(name.as_ptr().cast()),
                SemanticIndex: input.index,
                Format: DXGI_FORMAT(crate::resource::pc_format(input.format) as i32),
                InputSlot: input.slot,
                AlignedByteOffset: input.offset,
                InputSlotClass: D3D12_INPUT_CLASSIFICATION(input.class as i32),
                InstanceDataStepRate: input.step_rate,
            });
            state.names.push(name);
        }
        Ok(state)
    }

    /// mac (`VICTORY_NO_DEPTH_WRITE`, `super::no_depth_write`): the
    /// depth-stencil state, to change before the pipeline is made.
    pub(super) fn depth_mut(&mut self) -> &mut D3D12_DEPTH_STENCIL_DESC {
        &mut self.depth
    }

    /// Takes in one subobject of a stream: its type, then its data at +4
    /// (+8 for those holding pointers).
    ///
    /// # Safety
    /// `at` points at a whole subobject of type `kind`.
    pub(crate) unsafe fn read(&mut self, kind: u32, at: *const u8) {
        // SAFETY: the caller passes a whole subobject.
        unsafe {
            let data = at.add(4);
            match kind {
                8 => self.blend = data.cast::<D3D12_BLEND_DESC>().read_unaligned(),
                9 => self.sample_mask = data.cast::<u32>().read_unaligned(),
                10 => self.rasterizer = data.cast::<D3D12_RASTERIZER_DESC>().read_unaligned(),
                11 => {
                    self.depth = data.cast::<D3D12_DEPTH_STENCIL_DESC>().read_unaligned();
                    self.depth_bounds = false;
                }
                21 => {
                    // As before, read this console subobject with the PC layout.
                    let d = data.cast::<D3D12_DEPTH_STENCIL_DESC1>().read_unaligned();
                    self.depth_bounds = d.DepthBoundsTestEnable.as_bool();
                    self.depth = D3D12_DEPTH_STENCIL_DESC {
                        DepthEnable: d.DepthEnable,
                        DepthWriteMask: d.DepthWriteMask,
                        DepthFunc: d.DepthFunc,
                        StencilEnable: d.StencilEnable,
                        StencilReadMask: d.StencilReadMask,
                        StencilWriteMask: d.StencilWriteMask,
                        FrontFace: d.FrontFace,
                        BackFace: d.BackFace,
                    };
                }
                12 => {
                    let layout = at.add(8).cast::<D3D12_INPUT_LAYOUT_DESC>().read_unaligned();
                    if layout.pInputElementDescs.is_null() {
                        return;
                    }
                    let elements = std::slice::from_raw_parts(
                        layout.pInputElementDescs,
                        layout.NumElements as usize,
                    );
                    self.names = elements
                        .iter()
                        .map(|e| CStr::from_ptr(e.SemanticName.0.cast()).to_owned())
                        .collect();
                    self.inputs = elements
                        .iter()
                        .zip(&self.names)
                        .map(|(e, name)| D3D12_INPUT_ELEMENT_DESC {
                            SemanticName: PCSTR(name.as_ptr().cast()),
                            Format: DXGI_FORMAT(
                                crate::resource::pc_format(e.Format.0 as u32) as i32
                            ),
                            ..*e
                        })
                        .collect();
                }
                13 => {
                    self.strip_cut =
                        D3D12_INDEX_BUFFER_STRIP_CUT_VALUE(data.cast::<i32>().read_unaligned())
                }
                14 => {
                    self.topology =
                        D3D12_PRIMITIVE_TOPOLOGY_TYPE(data.cast::<i32>().read_unaligned())
                }
                15 => {
                    self.targets = data.cast::<D3D12_RT_FORMAT_ARRAY>().read_unaligned();
                    for f in &mut self.targets.RTFormats {
                        f.0 = crate::resource::target_format(f.0 as u32) as i32;
                    }
                }
                16 => {
                    let f = data.cast::<u32>().read_unaligned();
                    self.depth_format = DXGI_FORMAT(crate::resource::pc_format(f) as i32);
                }
                17 => self.samples = data.cast::<DXGI_SAMPLE_DESC>().read_unaligned(),
                _ => {}
            }
        }
    }

    /// Everything the state holds, as text: part of a pipeline's name in
    /// the library and of the key a title pipeline is started early by.
    pub(crate) fn describe(&self) -> String {
        let inputs: Vec<String> = self
            .inputs
            .iter()
            .zip(&self.names)
            .map(|(e, name)| {
                format!(
                    "{name:?} {} {} {} {} {} {}",
                    e.SemanticIndex,
                    e.Format.0,
                    e.InputSlot,
                    e.AlignedByteOffset,
                    e.InputSlotClass.0,
                    e.InstanceDataStepRate
                )
            })
            .collect();
        let depth_bounds = if self.depth_bounds { " depth bounds" } else { "" };
        format!(
            "{:?} {} {:?} {:?} {inputs:?} {} {} {:?} {} {:?}{depth_bounds}",
            self.blend,
            self.sample_mask,
            self.rasterizer,
            self.depth,
            self.strip_cut.0,
            self.topology.0,
            self.targets,
            self.depth_format.0,
            self.samples
        )
    }

    fn depth_with_bounds(&self, host: &crate::host::Host) -> Option<D3D12_DEPTH_STENCIL_DESC1> {
        if !self.depth_bounds {
            return None;
        }
        if !host.depth_bounds_supported {
            crate::host::warn_depth_bounds();
            return None;
        }
        let d = self.depth;
        Some(D3D12_DEPTH_STENCIL_DESC1 {
            DepthEnable: d.DepthEnable,
            DepthWriteMask: d.DepthWriteMask,
            DepthFunc: d.DepthFunc,
            StencilEnable: d.StencilEnable,
            StencilReadMask: d.StencilReadMask,
            StencilWriteMask: d.StencilWriteMask,
            FrontFace: d.FrontFace,
            BackFace: d.BackFace,
            DepthBoundsTestEnable: true.into(),
        })
    }

    /// Whether these are a pass over the screen's draws: no vertex input, no
    /// depth or stencil. Such passes fill tables once; their shaders are few.
    pub(crate) fn screen_pass(&self) -> bool {
        self.inputs.is_empty()
            && (self.depth_format == DXGI_FORMAT_UNKNOWN
                || !self.depth.DepthEnable.as_bool() && !self.depth.StencilEnable.as_bool())
            && self.topology == D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE
    }

    /// The vertex buffer slots the input layout reads.
    fn slots(&self) -> u32 {
        self.inputs
            .iter()
            .fold(0, |m, e| m | 1 << e.InputSlot.min(31))
    }

    /// The input elements with their byte offsets worked out.
    fn elements(&self) -> Vec<Input> {
        let mut next = [0u32; 32];
        self.inputs
            .iter()
            .map(|e| {
                let slot = e.InputSlot.min(31) as usize;
                let format = e.Format.0 as u32;
                let bytes = crate::resource::element(format).map_or(0, |(b, _)| b as u32);
                // An appended element starts at the next multiple of
                // min(4, its size) after the previous one, where D3D12 (and
                // vkd3d) place it; the host pipeline gets the title's
                // descriptions, so the offsets read here must match.
                let offset = if e.AlignedByteOffset == D3D12_APPEND_ALIGNED_ELEMENT {
                    next[slot]
                        .checked_next_multiple_of(bytes.clamp(1, 4))
                        .unwrap_or(u32::MAX)
                } else {
                    e.AlignedByteOffset
                };
                next[slot] = offset.saturating_add(bytes);
                Input {
                    slot: slot as u32,
                    offset,
                    format,
                    per_instance: e.InputSlotClass == D3D12_INPUT_CLASSIFICATION_PER_INSTANCE_DATA,
                }
            })
            .collect()
    }
}

/// One input element: vertex buffer slot, byte offset, format.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Input {
    pub(crate) slot: u32,
    pub(crate) offset: u32,
    pub(crate) format: u32,
    pub(crate) per_instance: bool,
}

/// The console's own primitive topology types.
const RECTANGLES: i32 = 19;
const QUADS: i32 = 32;

/// One stage of a host pipeline and where its bindings go.
pub(crate) struct Stage {
    pub(crate) shader: Arc<Shader>,
    /// The root parameter of its user data, and its size in dwords.
    pub(crate) user_data: Option<(u32, u32)>,
    /// Root parameters of its root views: (title root parameter, ours).
    pub(crate) root_cbvs: Vec<(u8, u32)>,
    pub(crate) root_srvs: Vec<(u8, u32)>,
    pub(crate) root_uavs: Vec<(u8, u32)>,
    /// Our root parameters of the title-memory page table and of the
    /// written-pages bitmap (`crate::memory`), if it reads or writes there.
    pub(crate) memory: Option<u32>,
    pub(crate) memory_dirty: Option<u32>,
    /// Our root parameter of the heap's view addresses (`crate::memory`).
    pub(crate) view_addresses: Option<u32>,
}

impl Stage {
    pub(crate) fn translated(&self) -> &Translated {
        self.shader
            .translated()
            .expect("host pipelines are made from translated shaders")
    }
}

pub(crate) struct HostPipeline {
    /// A compute pipeline (else graphics).
    pub(crate) compute: bool,
    /// A mesh pipeline (graphics without vertex input).
    pub(crate) mesh: bool,
    pub(crate) pso: ID3D12PipelineState,
    pub(crate) root: ID3D12RootSignature,
    /// Vertex, then pixel stage, or the compute stage.
    pub(crate) stages: Vec<Stage>,
    /// A graphics pipeline of the console's rectangle lists whose geometry
    /// shader completes each rectangle (`victory_shader::emit::rectangle_gs`):
    /// it draws them as triangles, one per rectangle.
    pub(crate) rectangles: bool,
    /// The vertex buffer slots it reads (bit per slot).
    pub(crate) slots: u32,
    pub(crate) inputs: Vec<Input>,
    /// Its shaders, for reports of slow submissions.
    pub(crate) name: String,
    /// Our root parameters of the view-mark table and the buffer views'
    /// written-pages bitmap, if a stage marks its writes through views
    /// (`victory_shader::emit`, "Write marks").
    pub(crate) marks: Option<(u32, u32)>,
}

/// For `victory replay --retranslate` (`crate::replay::play::retranslate`):
/// the DXIL each stage of a pipeline of the title's containers `stages`
/// (stage and container) gets from this build with this run's switches, as
/// [`HostPipeline::new`] chooses it: the stage's own translation or, for a
/// mesh pipeline over the output mark, the one made for the pair
/// (`super::translate_linked`, with `VICTORY_MERGE_MESH_ROWS` as this run
/// has it); and whether it is one made for the pipeline alone.
pub(crate) fn retranslated(stages: &[(&'static str, &[u8])]) -> Vec<(Result<Vec<u8>, String>, bool)> {
    let shaders: Vec<Arc<Shader>> = stages
        .iter()
        .map(|(stage, bytes)| super::shader(stage, bytes))
        .collect();
    let find = |stage| shaders.iter().find(|s| s.stage == stage);
    // The same test and the same call as in `HostPipeline::new`.
    let linked = find("mesh").filter(|_| super::link_mesh_outputs()).and_then(|ms| {
        let bytes = victory_shader::emit::mesh_outputs(&ms.translated()?.host.dxil)?.bytes();
        if bytes <= super::link_mesh_over() {
            return None;
        }
        super::translate_linked(ms, find("pixel").map(Arc::as_ref))
    });
    shaders
        .iter()
        .map(|s| {
            let alone = match (&linked, s.stage) {
                (Some((ms, _)), "mesh") => Some(ms),
                (Some((_, Some(ps))), "pixel") => Some(ps),
                _ => None,
            };
            let dxil = alone.unwrap_or(s).translated().map(|t| t.host.dxil.clone());
            (
                dxil.ok_or_else(|| "it does not translate (the log says why)".to_owned()),
                alone.is_some(),
            )
        })
        .collect()
}

/// Logs a pipeline that gets no host pipeline, once per reason.
fn refuse(reason: &'static str, shaders: &[Arc<Shader>]) -> Option<HostPipeline> {
    static SEEN: std::sync::Mutex<Vec<&str>> = std::sync::Mutex::new(Vec::new());
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if !seen.contains(&reason) {
        seen.push(reason);
        tracing::warn!(?shaders, "no host pipeline: {reason} (logged once)");
    }
    None
}

impl HostPipeline {
    /// A host pipeline for vertex and pixel shaders with the graphics
    /// state `g`, or for one compute shader.
    pub(crate) fn new(shaders: &[Arc<Shader>], g: Option<&GraphicsState>) -> Option<HostPipeline> {
        let find = |stage| shaders.iter().find(|s| s.stage == stage);
        let compute = match shaders {
            [cs] if cs.stage == "compute" => Some(cs),
            _ => None,
        };
        if compute.is_none()
            && shaders.iter().any(|s| {
                !matches!(
                    s.stage,
                    "vertex" | "pixel" | "mesh" | "hull" | "domain" | "geometry"
                )
            })
        {
            return refuse(
                "only vertex, mesh, hull, domain, geometry, pixel and compute stages are translated",
                shaders,
            );
        }
        let mesh = find("mesh");
        let stages = if let Some(cs) = compute {
            vec![(cs, D3D12_SHADER_VISIBILITY_ALL)]
        } else {
            let mut stages = Vec::new();
            match (mesh, find("vertex")) {
                (Some(ms), _) => stages.push((ms, D3D12_SHADER_VISIBILITY_MESH)),
                (None, Some(vs)) => stages.push((vs, D3D12_SHADER_VISIBILITY_VERTEX)),
                (None, None) => return refuse("no vertex or mesh shader", shaders),
            }
            if mesh.is_none() {
                if let Some(hs) = find("hull") {
                    stages.push((hs, D3D12_SHADER_VISIBILITY_HULL));
                }
                if let Some(ds) = find("domain") {
                    stages.push((ds, D3D12_SHADER_VISIBILITY_DOMAIN));
                }
                if let Some(gs) = find("geometry") {
                    stages.push((gs, D3D12_SHADER_VISIBILITY_GEOMETRY));
                }
            }
            stages.extend(find("pixel").map(|ps| (ps, D3D12_SHADER_VISIBILITY_PIXEL)));
            stages
        };
        if mesh.is_some() && !host()?.mesh_support().supported() {
            return refuse(
                "the host GPU has no mesh shaders (or no shader model 6.6)",
                shaders,
            );
        }
        for (s, _) in &stages {
            s.translated()?;
        }
        // Mesh shaders whose standalone output footprint exceeds Metal's 32 KiB
        // limit are re-translated together with their paired pixel shader,
        // pruning outputs the pixel shader never reads.
        let linked = mesh.filter(|_| super::link_mesh_outputs()).and_then(|ms| {
            let bytes = victory_shader::emit::mesh_outputs(&ms.translated()?.host.dxil)?.bytes();
            if bytes <= super::link_mesh_over() {
                return None;
            }
            super::translate_linked(ms, find("pixel").map(Arc::as_ref))
        });
        let stages: Vec<(&Arc<Shader>, D3D12_SHADER_VISIBILITY)> = match &linked {
            Some((ms, ps)) => {
                let mut v = vec![(ms, D3D12_SHADER_VISIBILITY_MESH)];
                if let Some(ps) = ps {
                    v.push((ps, D3D12_SHADER_VISIBILITY_PIXEL));
                }
                v
            }
            None => stages,
        };
        if super::refuse_over_limit_mesh()
            && let Some((ms, _)) = stages.iter().find(|(_, v)| *v == D3D12_SHADER_VISIBILITY_MESH)
            && let Some(t) = ms.translated()
            // The larger of the packed count and the aligned layout: shaders
            // the packed count puts under the limit (34,816 bytes aligned,
            // #172) still hang the queue.
            // mac: where a linked pair's rows are merged
            // (`VICTORY_MERGE_MESH_ROWS`, the default under Wine), the count
            // is the measured rule's (`MeshOutputs::metal_bytes`), which
            // the rows were ordered by: the aligned layout above models the
            // clip distances differently and would refuse pairs that fit
            // and draw.
            && let Some(bytes) = victory_shader::emit::mesh_outputs(&t.host.dxil)
                .map(|o| if super::merge_mesh_rows() != 0 { o.metal_bytes() } else { o.bytes() })
                .max(metal_mesh_bytes(&t.host.dxil).filter(|_| super::merge_mesh_rows() == 0))
            && bytes > victory_shader::emit::METAL_MESH_OUTPUT_BYTES
        {
            tracing::warn!(
                ?shaders,
                bytes,
                "mesh outputs over Metal's 32 KiB after linking: pipeline refused \
                 (VICTORY_MESH_OVER_LIMIT=1 makes it)"
            );
            return refuse(
                "the mesh shader's outputs take more than the host GPU allows",
                shaders,
            );
        }
        let host = host()?;
        // `SFI0`: 64-bit atomics on typed resources and on heap resources.
        let atomics64 = stages.iter().any(|(s, _)| {
            let Some(t) = s.translated() else {
                return false;
            };
            victory_shader::Container::parse(&t.host.dxil)
                .ok()
                .and_then(|c| {
                    c.part(victory_shader::FourCC::SFI0)?
                        .data
                        .get(..4)?
                        .try_into()
                        .ok()
                })
                .is_some_and(|b: [u8; 4]| u32::from_le_bytes(b) & 0x1040_0000 != 0)
        });
        if atomics64 && !host.heap_atomics64() {
            return refuse(
                "the host GPU has no 64-bit atomics on typed heap resources",
                shaders,
            );
        }

        let aniso_point_mip_supported = crate::sampler::aniso_point_mip(&host.device);

        // The root signature the translated shaders' bindings define.
        let mut params: Vec<D3D12_ROOT_PARAMETER1> = Vec::new();
        let mut samplers = Vec::new();
        let mut bound = Vec::new();
        for &(shader, visibility) in &stages {
            let t = &shader.translated()?.host;
            let mut stage = Stage {
                shader: shader.clone(),
                user_data: None,
                root_cbvs: Vec::new(),
                root_srvs: Vec::new(),
                root_uavs: Vec::new(),
                memory: None,
                memory_dirty: None,
                view_addresses: None,
            };
            let dwords = t.user_data_dwords();
            if dwords > 0 {
                stage.user_data = Some((params.len() as u32, dwords));
                params.push(D3D12_ROOT_PARAMETER1 {
                    ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                    Anonymous: D3D12_ROOT_PARAMETER1_0 {
                        Constants: D3D12_ROOT_CONSTANTS {
                            ShaderRegister: 0,
                            RegisterSpace: USER_DATA_SPACE,
                            Num32BitValues: dwords,
                        },
                    },
                    ShaderVisibility: visibility,
                });
            }
            for (slots, kind, out) in [
                (
                    &t.root_cbvs,
                    D3D12_ROOT_PARAMETER_TYPE_CBV,
                    &mut stage.root_cbvs,
                ),
                (
                    &t.root_srvs,
                    D3D12_ROOT_PARAMETER_TYPE_SRV,
                    &mut stage.root_srvs,
                ),
                (
                    &t.root_uavs,
                    D3D12_ROOT_PARAMETER_TYPE_UAV,
                    &mut stage.root_uavs,
                ),
            ] {
                for &slot in slots {
                    out.push((slot, params.len() as u32));
                    params.push(D3D12_ROOT_PARAMETER1 {
                        ParameterType: kind,
                        Anonymous: D3D12_ROOT_PARAMETER1_0 {
                            Descriptor: D3D12_ROOT_DESCRIPTOR1 {
                                ShaderRegister: u32::from(slot),
                                RegisterSpace: ROOT_CBV_SPACE,
                                Flags: D3D12_ROOT_DESCRIPTOR_FLAG_DATA_VOLATILE,
                            },
                        },
                        ShaderVisibility: visibility,
                    });
                }
            }
            for (used, kind, register, out) in [
                (t.memory, D3D12_ROOT_PARAMETER_TYPE_SRV, 0, &mut stage.memory),
                (t.memory_writes, D3D12_ROOT_PARAMETER_TYPE_UAV, 0, &mut stage.memory_dirty),
                (t.view_addresses, D3D12_ROOT_PARAMETER_TYPE_SRV, 1, &mut stage.view_addresses),
            ] {
                if used {
                    *out = Some(params.len() as u32);
                    params.push(D3D12_ROOT_PARAMETER1 {
                        ParameterType: kind,
                        Anonymous: D3D12_ROOT_PARAMETER1_0 {
                            Descriptor: D3D12_ROOT_DESCRIPTOR1 {
                                ShaderRegister: register,
                                RegisterSpace: MEMORY_SPACE,
                                Flags: D3D12_ROOT_DESCRIPTOR_FLAG_DATA_VOLATILE,
                            },
                        },
                        ShaderVisibility: visibility,
                    });
                }
            }
            for (n, s) in t.static_samplers.iter().enumerate() {
                samplers.push(D3D12_STATIC_SAMPLER_DESC {
                    Filter: D3D12_FILTER(s.filter_for_host(aniso_point_mip_supported) as i32),
                    AddressU: D3D12_TEXTURE_ADDRESS_MODE(s.address[0] as i32),
                    AddressV: D3D12_TEXTURE_ADDRESS_MODE(s.address[1] as i32),
                    AddressW: D3D12_TEXTURE_ADDRESS_MODE(s.address[2] as i32),
                    MipLODBias: s.mip_lod_bias,
                    MaxAnisotropy: s.max_anisotropy,
                    ComparisonFunc: D3D12_COMPARISON_FUNC(s.comparison as i32),
                    BorderColor: D3D12_STATIC_BORDER_COLOR(s.border as i32),
                    MinLOD: s.min_lod,
                    MaxLOD: s.max_lod,
                    ShaderRegister: n as u32,
                    RegisterSpace: SAMPLER_SPACE,
                    ShaderVisibility: visibility,
                });
            }
            bound.push(stage);
        }
        // One pair for all stages: they share the heap and the bitmap.
        let marks = stages
            .iter()
            .any(|(s, _)| s.translated().is_some_and(|t| t.host.view_marks))
            .then(|| {
                let first = params.len() as u32;
                for (kind, register) in [
                    (D3D12_ROOT_PARAMETER_TYPE_SRV, victory_shader::emit::VIEW_MARKS),
                    (D3D12_ROOT_PARAMETER_TYPE_UAV, victory_shader::emit::VIEW_WRITES),
                ] {
                    params.push(D3D12_ROOT_PARAMETER1 {
                        ParameterType: kind,
                        Anonymous: D3D12_ROOT_PARAMETER1_0 {
                            Descriptor: D3D12_ROOT_DESCRIPTOR1 {
                                ShaderRegister: register,
                                RegisterSpace: MEMORY_SPACE,
                                Flags: D3D12_ROOT_DESCRIPTOR_FLAG_DATA_VOLATILE,
                            },
                        },
                        ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
                    });
                }
                (first, first + 1)
            });
        let (root, root_blob) = match root_signature(&host.device, &params, &samplers, compute.is_some()) {
            Ok(root) => root,
            Err(e) => {
                tracing::warn!(error = %e, ?shaders, "host root signature refused");
                return None;
            }
        };
        let code = |i: usize| {
            stages.get(i).and_then(|(s, _)| s.translated()).map_or(
                D3D12_SHADER_BYTECODE::default(),
                |t| D3D12_SHADER_BYTECODE {
                    pShaderBytecode: t.host.dxil.as_ptr().cast(),
                    BytecodeLength: t.host.dxil.len(),
                },
            )
        };
        let code_of = |stage: &str| {
            stages
                .iter()
                .find(|(s, _)| s.stage == stage)
                .and_then(|(s, _)| s.translated())
                .map_or(D3D12_SHADER_BYTECODE::default(), |t| {
                    D3D12_SHADER_BYTECODE {
                        pShaderBytecode: t.host.dxil.as_ptr().cast(),
                        BytecodeLength: t.host.dxil.len(),
                    }
                })
        };
        if compute.is_some() {
            let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                // SAFETY: a borrowed pointer the description never releases.
                pRootSignature: unsafe { std::mem::transmute_copy(&root) },
                CS: code(0),
                ..Default::default()
            };
            let name = super::library::name("compute", &root_blob, &[&code_bytes(&code(0))], "");
            let made = super::library::pipeline(
                &name,
                // SAFETY: the description points at live data.
                |library, name| unsafe { library.LoadComputePipeline(name, &desc) },
                // SAFETY: as above.
                || unsafe { host.device.CreateComputePipelineState(&desc) },
            );
            let pso = match made {
                Ok(pso) => pso,
                Err(e) => {
                    tracing::warn!(error = %e, ?shaders, "host pipeline refused");
                    host.log_messages();
                    return None;
                }
            };
            tracing::info!(?shaders, "host pipeline");
            crate::host::name(&pso, || format!("{shaders:?}"));
            return Some(HostPipeline {
                compute: true,
                mesh: false,
                pso,
                root,
                stages: bound,
                name: format!("{shaders:?}"),
                rectangles: false,
                slots: 0,
                inputs: Vec::new(),
                marks,
            });
        }
        let Some(g) = g else {
            return refuse("graphics state not kept (plain description)", shaders);
        };
        let state = g.describe();
        let depth_with_bounds = g.depth_with_bounds(host);
        // A pixel shader reading non-provoking vertex values (#203) takes
        // them from a geometry shader made for the vertex shader.
        let ps = find("pixel").and_then(|s| s.translated());
        let deltas = ps.is_some_and(|ps| victory_shader::emit::needs_vertex_deltas(&ps.host.dxil));
        if mesh.is_some() && deltas {
            return refuse("non-provoking vertex values in a mesh pipeline", shaders);
        }
        if mesh.is_some() {
            let name = super::library::name(
                "mesh",
                &root_blob,
                &[&code_bytes(&code(0)), &code_bytes(&code(1))],
                &state,
            );
            let ms = Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_MS, code(0));
            // Diagnostics (VICTORY_MESH_SIZE_LOG=1): one mesh pipeline at a
            // time, its outputs logged before it is made, so a D3DMetal
            // "Total mesh size" line can be matched to its mesh shader.
            static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
            let _serial = crate::switch::on("VICTORY_MESH_SIZE_LOG").then(|| {
                let guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
                let elements = (|| {
                    // Register and column mask of each vertex output element.
                    let bytes = code_bytes(&code(0));
                    let c = victory_shader::Container::parse(&bytes).ok()?;
                    let d = c.part(victory_shader::FourCC::OSG1)?.data;
                    let word = |at: usize| Some(u32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?));
                    let (count, base) = (word(0)?, word(4)?);
                    (0..count as usize)
                        .map(|i| {
                            let at = base as usize + 32 * i;
                            Some((word(at + 20)?, *d.get(at + 24)?))
                        })
                        .collect::<Option<Vec<(u32, u8)>>>()
                })();
                tracing::info!(?shaders, ?elements, "making host mesh pipeline");
                guard
            });
            let made = match depth_with_bounds {
                Some(depth) => stream_pipeline(
                    &host.device, &root, ms, code(1), g,
                    Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL1, depth),
                    &name,
                ),
                None => stream_pipeline(
                    &host.device, &root, ms, code(1), g,
                    Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL, g.depth),
                    &name,
                ),
            };
            let pso = match made {
                Ok(pso) => pso,
                Err(e) => {
                    tracing::warn!(error = %e, ?shaders, "host mesh pipeline refused");
                    host.log_messages();
                    return None;
                }
            };
            tracing::info!(?shaders, "host mesh pipeline");
            crate::host::name(&pso, || format!("{shaders:?}"));
            return Some(HostPipeline {
                compute: false,
                mesh: true,
                pso,
                root,
                stages: bound,
                name: format!("{shaders:?}"),
                rectangles: false,
                slots: 0,
                inputs: Vec::new(),
                marks,
            });
        }

        // Rectangle lists: a geometry shader made for the vertex shader adds
        // each rectangle's fourth corner (else rectangles are expanded on
        // the CPU from vertex inputs, see `draw`). Triangles whose pixel
        // shader reads non-provoking vertex values: one that adds them.
        let vs = find("vertex").and_then(|s| s.translated());
        let real_gs = find("geometry").and_then(|s| s.translated());
        let tessellated = find("hull").is_some() || find("domain").is_some();
        // A geometry shader the title brought is used as it is. The synthetic
        // ones below replace fixed-function behaviour only where the title
        // has no geometry stage of its own, and never around tessellation.
        let gs = if real_gs.is_some() || tessellated {
            Vec::new()
        } else {
            match (g.topology.0, vs, ps) {
                (RECTANGLES, ..) if deltas => {
                    return refuse("non-provoking vertex values in a rectangle list", shaders);
                }
                (_, Some(vs), Some(ps)) if deltas => {
                    if host_topology(g) != D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE {
                        return refuse("non-provoking vertex values of points or lines", shaders);
                    }
                    match victory_shader::emit::vertex_delta_gs(&vs.host.dxil, &ps.host.dxil) {
                        Ok(gs) => gs,
                        Err(e) => {
                            tracing::warn!(error = %e, ?shaders, "no vertex value geometry shader");
                            return None;
                        }
                    }
                }
                (RECTANGLES, Some(vs), _) => match victory_shader::emit::rectangle_gs(&vs.host.dxil) {
                    Ok(gs) => gs,
                    Err(e) => {
                        tracing::warn!(error = %e, ?shaders, "no rectangle geometry shader");
                        Vec::new()
                    }
                },
                _ => Vec::new(),
            }
        };
        let rectangles = !gs.is_empty() && !deltas;
        let desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
            // SAFETY: a borrowed pointer the description never releases.
            pRootSignature: unsafe { std::mem::transmute_copy(&root) },
            VS: code_of("vertex"),
            PS: code_of("pixel"),
            DS: code_of("domain"),
            HS: code_of("hull"),
            GS: if real_gs.is_some() {
                code_of("geometry")
            } else {
                D3D12_SHADER_BYTECODE {
                    pShaderBytecode: if gs.is_empty() {
                        std::ptr::null()
                    } else {
                        gs.as_ptr().cast()
                    },
                    BytecodeLength: gs.len(),
                }
            },
            BlendState: host_blend(&g.blend, &g.targets),
            SampleMask: g.sample_mask,
            RasterizerState: g.rasterizer,
            DepthStencilState: g.depth,
            InputLayout: D3D12_INPUT_LAYOUT_DESC {
                pInputElementDescs: g.inputs.as_ptr(),
                NumElements: g.inputs.len() as u32,
            },
            IBStripCutValue: g.strip_cut,
            PrimitiveTopologyType: if tessellated {
                D3D12_PRIMITIVE_TOPOLOGY_TYPE_PATCH
            } else {
                host_topology(g)
            },
            NumRenderTargets: g.targets.NumRenderTargets,
            RTVFormats: g.targets.RTFormats,
            DSVFormat: g.depth_format,
            SampleDesc: g.samples,
            ..Default::default()
        };
        let stage_bytes = ["vertex", "hull", "domain", "geometry", "pixel"]
            .map(|stage| code_bytes(&code_of(stage)));
        let stage_refs: Vec<&[u8]> = stage_bytes.iter().map(Vec::as_slice).collect();
        let name = super::library::name("graphics", &root_blob, &stage_refs, &state);
        let started = std::time::Instant::now();
        let made = if let Some(depth) = depth_with_bounds.filter(|_| !tessellated) {
            let vertex = VertexStream {
                vs: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_VS, desc.VS),
                gs: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_GS, desc.GS),
                input: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_INPUT_LAYOUT, desc.InputLayout),
                strip_cut: Sub(
                    D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_IB_STRIP_CUT_VALUE,
                    desc.IBStripCutValue,
                ),
            };
            stream_pipeline(
                &host.device, &root, vertex, desc.PS, g,
                Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL1, depth),
                &name,
            )
        } else {
            super::library::pipeline(
                &name,
                // SAFETY: the description points at live data.
                |library, name| unsafe { library.LoadGraphicsPipeline(name, &desc) },
                // SAFETY: as above.
                || unsafe { host.device.CreateGraphicsPipelineState(&desc) },
            )
        };
        let pso = match made {
            Ok(pso) => pso,
            Err(e) => {
                tracing::warn!(error = %e, ?shaders, "host pipeline refused");
                host.log_messages();
                return None;
            }
        };
        tracing::info!(
            ?shaders,
            ms = started.elapsed().as_millis(),
            rectangles,
            deltas,
            "host pipeline"
        );
        crate::host::name(&pso, || format!("{shaders:?}"));
        tracing::debug!(
            ?shaders,
            depth = ?g.depth,
            dsv = g.depth_format.0,
            targets = ?&g.targets.RTFormats[..g.targets.NumRenderTargets.min(8) as usize],
            blend = ?g.blend.RenderTarget[0],
            cull = g.rasterizer.CullMode.0,
            "host graphics state"
        );
        Some(HostPipeline {
            compute: false,
            mesh: false,
            pso,
            root,
            stages: bound,
            name: format!("{shaders:?}"),
            rectangles,
            slots: g.slots(),
            inputs: g.elements(),
            marks,
        })
    }
}

/// The host's topology type: the console's rectangle and quad types draw
/// as triangles on the host (see `draw`).
fn host_topology(g: &GraphicsState) -> D3D12_PRIMITIVE_TOPOLOGY_TYPE {
    match g.topology.0 {
        RECTANGLES | QUADS => D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
        _ => g.topology,
    }
}

/// A stream subobject: its type, then its description, pointer-aligned.
#[repr(C, align(8))]
struct Sub<T>(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE, T);

/// What a vertex pipeline's stream has in place of the mesh shader (the
/// geometry shader is the rectangle lists' one, or empty).
#[repr(C)]
struct VertexStream {
    vs: Sub<D3D12_SHADER_BYTECODE>,
    gs: Sub<D3D12_SHADER_BYTECODE>,
    input: Sub<D3D12_INPUT_LAYOUT_DESC>,
    strip_cut: Sub<D3D12_INDEX_BUFFER_STRIP_CUT_VALUE>,
}

/// The stream form used by mesh pipelines and vertex pipelines with depth bounds.
fn stream_pipeline<S, D>(
    device: &ID3D12Device,
    root: &ID3D12RootSignature,
    stages: S,
    ps: D3D12_SHADER_BYTECODE,
    g: &GraphicsState,
    depth: Sub<D>,
    name: &str,
) -> windows::core::Result<ID3D12PipelineState> {
    #[repr(C)]
    struct Stream<S, D> {
        root: Sub<*mut std::ffi::c_void>,
        stages: S,
        ps: Sub<D3D12_SHADER_BYTECODE>,
        blend: Sub<D3D12_BLEND_DESC>,
        mask: Sub<u32>,
        raster: Sub<D3D12_RASTERIZER_DESC>,
        depth: Sub<D>,
        targets: Sub<D3D12_RT_FORMAT_ARRAY>,
        dsv: Sub<DXGI_FORMAT>,
        samples: Sub<DXGI_SAMPLE_DESC>,
        topology: Sub<D3D12_PRIMITIVE_TOPOLOGY_TYPE>,
    }
    let mut stream = Stream {
        root: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_ROOT_SIGNATURE, root.as_raw()),
        stages,
        ps: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_PS, ps),
        blend: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_BLEND, host_blend(&g.blend, &g.targets)),
        mask: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_SAMPLE_MASK, g.sample_mask),
        raster: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_RASTERIZER, g.rasterizer),
        depth,
        targets: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_RENDER_TARGET_FORMATS, g.targets),
        dsv: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL_FORMAT, g.depth_format),
        samples: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_SAMPLE_DESC, g.samples),
        // A vertex pipeline needs its type. A mesh pipeline's, which the
        // host derives from the mesh shader anyway, is given too: a
        // pipeline library compares descriptions with it, and loads none
        // made from a stream without it.
        topology: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_PRIMITIVE_TOPOLOGY, host_topology(g)),
    };
    let desc = D3D12_PIPELINE_STATE_STREAM_DESC {
        SizeInBytes: size_of_val(&stream),
        pPipelineStateSubobjectStream: (&raw mut stream).cast(),
    };
    let device = device.cast::<ID3D12Device2>()?;
    super::library::pipeline(
        name,
        // SAFETY: the stream holds whole subobjects pointing at live data.
        |library, name| unsafe { library.LoadPipeline(name, &desc) },
        // SAFETY: as above.
        || unsafe { device.CreatePipelineState(&desc) },
    )
}

/// The bytes of shader code (none for an absent stage).
fn code_bytes(code: &D3D12_SHADER_BYTECODE) -> Vec<u8> {
    if code.pShaderBytecode.is_null() {
        return Vec::new();
    }
    // SAFETY: a translation's own bytes, alive while its shader is.
    unsafe { std::slice::from_raw_parts(code.pShaderBytecode.cast::<u8>(), code.BytecodeLength) }
        .to_vec()
}

fn root_signature(
    device: &ID3D12Device,
    params: &[D3D12_ROOT_PARAMETER1],
    samplers: &[D3D12_STATIC_SAMPLER_DESC],
    compute: bool,
) -> windows::core::Result<(ID3D12RootSignature, Vec<u8>)> {
    let input = if compute {
        D3D12_ROOT_SIGNATURE_FLAG_NONE
    } else {
        D3D12_ROOT_SIGNATURE_FLAG_ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT
    };
    let desc = D3D12_VERSIONED_ROOT_SIGNATURE_DESC {
        Version: windows::Win32::Graphics::Direct3D12::D3D_ROOT_SIGNATURE_VERSION_1_1,
        Anonymous: D3D12_VERSIONED_ROOT_SIGNATURE_DESC_0 {
            Desc_1_1: D3D12_ROOT_SIGNATURE_DESC1 {
                NumParameters: params.len() as u32,
                pParameters: params.as_ptr(),
                NumStaticSamplers: samplers.len() as u32,
                pStaticSamplers: samplers.as_ptr(),
                Flags: input
                    | D3D12_ROOT_SIGNATURE_FLAG_CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED
                    | D3D12_ROOT_SIGNATURE_FLAG_SAMPLER_HEAP_DIRECTLY_INDEXED,
            },
        },
    };
    // SAFETY: the description points at live arrays; the blob is read in
    // full before it is released.
    unsafe {
        let mut blob: Option<ID3DBlob> = None;
        let mut error: Option<ID3DBlob> = None;
        if let Err(e) = D3D12SerializeVersionedRootSignature(&desc, &mut blob, Some(&mut error)) {
            if let Some(error) = error {
                let text = std::slice::from_raw_parts(
                    error.GetBufferPointer().cast::<u8>(),
                    error.GetBufferSize(),
                );
                tracing::warn!("root signature: {}", String::from_utf8_lossy(text));
            }
            return Err(e);
        }
        let blob = blob.ok_or_else(windows::core::Error::empty)?;
        let bytes =
            std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
        Ok((device.CreateRootSignature(0, bytes)?, bytes.to_vec()))
    }
}

/// Output bytes as Apple's Metal counts them for a translated mesh shader
/// (measured on D3DMetal): per vertex, clip/cull distances, position, then
/// remaining outputs in signature order, aligned to own size; same for
/// primitives; multiplied by declared max counts.
pub(crate) fn metal_mesh_bytes(dxil: &[u8]) -> Option<u32> {
    let u32_at = |b: &[u8], at: usize| {
        b.get(at..at + 4)
            .map(|v| u32::from_le_bytes(v.try_into().expect("4 bytes")) as usize)
    };
    let part = |name: &[u8; 4]| {
        (0..u32_at(dxil, 28)?).find_map(|i| {
            let at = u32_at(dxil, 32 + 4 * i)?;
            (dxil.get(at..at + 4)? == name)
                .then(|| dxil.get(at + 8..at + 8 + u32_at(dxil, at + 4)?))
                .flatten()
        })
    };
    let elements = |name: &[u8; 4]| -> Option<Vec<(usize, u32)>> {
        let Some(data) = part(name) else {
            return Some(Vec::new());
        };
        (0..u32_at(data, 0)?)
            .map(|i| {
                let at = 8 + 32 * i;
                let mask = *data.get(at + 24)?;
                Some((u32_at(data, at + 12)?, mask.count_ones()))
            })
            .collect()
    };
    const POSITION: usize = 1;
    const DISTANCES: [usize; 2] = [2, 3];
    let layout = |sizes: &mut dyn Iterator<Item = u32>| {
        sizes
            .filter(|&size| size > 0)
            .fold(0, |end: u32, size| end.next_multiple_of(size) + size)
    };
    let vertex = elements(b"OSG1")?;
    let distances = vertex
        .iter()
        .filter(|(kind, _)| DISTANCES.contains(kind))
        .map(|&(_, n)| n)
        .sum::<u32>();
    let vertex_bytes = layout(
        &mut std::iter::repeat_n(4, distances as usize)
            .chain([16])
            .chain(vertex.iter().filter(|e| e.0 != POSITION).map(|e| 4 * e.1)),
    );
    let primitive_bytes = layout(&mut elements(b"PSG1")?.iter().map(|e| 4 * e.1));
    let info = part(b"PSV0")?.get(4..)?;
    let maximum = |at: usize| {
        Some(u32::from(u16::from_le_bytes(
            info.get(at..at + 2)?.try_into().ok()?,
        )))
    };
    Some(maximum(12)? * vertex_bytes + maximum(14)? * primitive_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn targets(formats: &[DXGI_FORMAT]) -> D3D12_RT_FORMAT_ARRAY {
        let mut t = D3D12_RT_FORMAT_ARRAY {
            NumRenderTargets: formats.len() as u32,
            ..Default::default()
        };
        t.RTFormats[..formats.len()].copy_from_slice(formats);
        t
    }

    fn blending(independent: bool) -> D3D12_BLEND_DESC {
        let mut b = GraphicsState::default().blend;
        b.IndependentBlendEnable = independent.into();
        for t in &mut b.RenderTarget {
            t.BlendEnable = true.into();
            t.SrcBlend = D3D12_BLEND_SRC_ALPHA;
            t.DestBlend = D3D12_BLEND_INV_SRC_ALPHA;
        }
        b
    }

    #[test]
    fn integer_targets_do_not_blend() {
        let t = targets(&[
            DXGI_FORMAT_R8G8B8A8_UNORM,
            DXGI_FORMAT_R16G16B16A16_FLOAT,
            DXGI_FORMAT_R8_UINT,
        ]);
        for independent in [false, true] {
            let host = host_blend(&blending(independent), &t);
            assert!(host.IndependentBlendEnable.as_bool());
            assert!(host.RenderTarget[0].BlendEnable.as_bool());
            assert!(host.RenderTarget[1].BlendEnable.as_bool());
            assert!(!host.RenderTarget[2].BlendEnable.as_bool());
            // The rest of the target's state is the title's.
            assert_eq!(host.RenderTarget[2].SrcBlend, D3D12_BLEND_SRC_ALPHA);
            assert_eq!(host.RenderTarget[0].DestBlend, D3D12_BLEND_INV_SRC_ALPHA);
        }
    }

    #[test]
    fn blend_states_without_integer_blending_are_kept() {
        // No integer target.
        let b = blending(false);
        let t = targets(&[DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R11G11B10_FLOAT]);
        assert_eq!(host_blend(&b, &t), b);
        // An integer target that does not blend.
        let mut b = blending(true);
        b.RenderTarget[1].BlendEnable = false.into();
        let t = targets(&[DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R32_UINT]);
        assert_eq!(host_blend(&b, &t), b);
        // Integer formats past the targets in use.
        let mut t = targets(&[DXGI_FORMAT_R8G8B8A8_UNORM]);
        t.RTFormats[1] = DXGI_FORMAT_R8_UINT;
        assert_eq!(host_blend(&blending(false), &t), blending(false));
    }
    fn element(format: DXGI_FORMAT, offset: u32) -> D3D12_INPUT_ELEMENT_DESC {
        D3D12_INPUT_ELEMENT_DESC {
            SemanticName: PCSTR(c"TEXCOORD".as_ptr().cast()),
            SemanticIndex: 0,
            Format: format,
            InputSlot: 0,
            AlignedByteOffset: offset,
            InputSlotClass: D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA,
            InstanceDataStepRate: 0,
        }
    }

    fn offsets(inputs: &[D3D12_INPUT_ELEMENT_DESC]) -> Vec<u32> {
        let state = GraphicsState {
            inputs: inputs.to_vec(),
            ..GraphicsState::default()
        };
        state.elements().iter().map(|e| e.offset).collect()
    }

    /// An appended element after one of 1 or 2 bytes started right after
    /// it; D3D12 aligns it to min(4, its size), so the rectangle expansion
    /// read its vertices from the wrong bytes.
    #[test]
    fn appended_elements_are_aligned() {
        const APPEND: u32 = D3D12_APPEND_ALIGNED_ELEMENT;
        // RG8 (2 bytes) then RG32 float: 4, not 2.
        let a = [
            element(DXGI_FORMAT_R8G8_UNORM, 0),
            element(DXGI_FORMAT_R32G32_FLOAT, APPEND),
        ];
        assert_eq!(offsets(&a), [0, 4]);
        // R8 then R16 float: 2, not 1; then R8 packs right after it.
        let b = [
            element(DXGI_FORMAT_R8_UNORM, 0),
            element(DXGI_FORMAT_R16_FLOAT, APPEND),
            element(DXGI_FORMAT_R8_UNORM, APPEND),
        ];
        assert_eq!(offsets(&b), [0, 2, 4]);
        // Already aligned layouts are unchanged.
        let c = [
            element(DXGI_FORMAT_R8G8B8A8_UNORM, 0),
            element(DXGI_FORMAT_R32G32_FLOAT, APPEND),
            element(DXGI_FORMAT_R32G32B32_FLOAT, APPEND),
        ];
        assert_eq!(offsets(&c), [0, 4, 12]);
    }

    /// An explicit offset near 4 GiB overflowed the next appended offset
    /// (a panic in debug builds).
    #[test]
    fn a_huge_explicit_offset_does_not_overflow() {
        let inputs = [
            element(DXGI_FORMAT_R32G32B32A32_FLOAT, u32::MAX - 8),
            element(DXGI_FORMAT_R32_FLOAT, D3D12_APPEND_ALIGNED_ELEMENT),
        ];
        let _ = offsets(&inputs);
    }

    /// The console metadata carries six words after an unpadded name. The
    /// old five-word parser lost the last word and forced semantic index 0.
    #[test]
    fn native_layout_keeps_every_word_in_the_pc_description() {
        let mut blob = vec![0u8; 0x4c];
        blob.extend_from_slice(&1u32.to_le_bytes());
        let fields = [2u32, 16, 3, 24, 1, 2];
        blob.extend_from_slice(&9u32.to_le_bytes());
        blob.extend_from_slice(b"TEXCOORD\0");
        for value in fields {
            blob.extend_from_slice(&value.to_le_bytes());
        }
        let declared = (blob.len() - 0x4c) as u32;
        blob[0x38..0x3c].copy_from_slice(&declared.to_le_bytes());

        let state = GraphicsState::native(&[0u8; 380], &blob).expect("valid native layout");
        assert_eq!(state.inputs.len(), 1);
        let input = state.inputs[0];
        assert_eq!(input.SemanticIndex, 2);
        assert_eq!(input.Format.0 as u32, 16);
        assert_eq!(input.InputSlot, 3);
        assert_eq!(input.AlignedByteOffset, 24);
        assert_eq!(input.InputSlotClass.0 as u32, 1);
        assert_eq!(input.InstanceDataStepRate, 2);
        assert_eq!(state.names[0].to_str().unwrap(), "TEXCOORD");

        let mut bad_targets = blob;
        bad_targets[0x25] = 9;
        let state = GraphicsState::native(&[0u8; 380], &bad_targets).expect("valid layout");
        assert_eq!(state.inputs.len(), 1);
    }

    /// The retail movie metadata, through the same converter both a normal
    /// release and a diagnostics release compile. The second semantic is
    /// COLOR (format 28), not TEXCOORD; the file is the authority.
    #[test]
    fn native_movie_layout_reaches_all_three_pc_descriptors() {
        let Ok(path) = std::env::var("VICTORY_NATIVE_LAYOUT_BLOB") else {
            return;
        };
        let blob = std::fs::read(path).expect("movie metadata blob");
        let state = GraphicsState::native(&[0u8; 380], &blob).expect("valid movie layout");
        let got: Vec<_> = state
            .inputs
            .iter()
            .zip(&state.names)
            .map(|(input, name)| {
                (
                    name.to_str().unwrap(),
                    input.SemanticIndex,
                    input.Format.0 as u32,
                    input.InputSlot,
                    input.AlignedByteOffset,
                    input.InputSlotClass.0 as u32,
                    input.InstanceDataStepRate,
                )
            })
            .collect();
        assert_eq!(
            got,
            [
                ("POSITION", 0, 6, 0, 0, 0, 0),
                ("COLOR", 0, 28, 0, 12, 0, 0),
                ("TEXCOORD", 0, 16, 0, 16, 0, 0),
            ]
        );
    }
}
