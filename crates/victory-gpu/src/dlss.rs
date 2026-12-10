//! NVIDIA DLSS in place of the host's FidelityFX upscaler (`VICTORY_DLSS`).
//!
//! The title's FidelityFX upscaler calls are served on the host
//! (`victory-hle`'s `fidelityfx` module). With DLSS asked for and ready, a
//! context of the title's is an [`Upscaler`] here, and each of its dispatches
//! is one DLSS evaluation recorded into the title's host list, on the same
//! host textures the FidelityFX path names.
//!
//! NGX is called by function pointer from the driver's core library
//! (`_nvngx.dll`, which Wine and Proton have in `system32` when the driver's
//! copy is put there), not linked: nothing of NVIDIA's is part of this
//! program. Its parameter maps are a C++ interface, called through its table
//! of virtual functions, whose layout is checked at start ([`Layout`]). The
//! model (`nvngx_dlss.dll`) is looked for in `VICTORY_DLSS_DIR`.
//!
//! Ported from larp (`crates/larp-gpu/src/dlss.rs`, iceboerg00/larp-amd
//! `amd-4.6.1`, GPL-3.0): the NGX calls, the parameter maps and the
//! evaluation are its; the title-side settings and reset machinery of larp
//! are not here (this fork picks the upscaler at the start, `apps/victory`'s
//! `fsr.rs`).
//!
//! shortcut: a feature that is replaced (another size) is kept until its
//! context is destroyed, not released when the lists that used it have run.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::{ID3D12GraphicsCommandList, ID3D12Resource};
use windows::core::Interface;

// FidelityFX context flags (`ffx_upscale.h`), as the title's creation has them.
const FFX_HDR: u32 = 1 << 0;
const FFX_DISPLAY_RESOLUTION_MV: u32 = 1 << 1;
const FFX_MV_JITTERED: u32 = 1 << 2;
const FFX_DEPTH_INVERTED: u32 = 1 << 3;
const FFX_AUTO_EXPOSURE: u32 = 1 << 5;

// NGX constants (`nvsdk_ngx_defs.h`).
const NGX_VERSION_API: u32 = 0x15;
const NGX_ENGINE_CUSTOM: i32 = 0;
const NGX_FEATURE_SUPER_SAMPLING: i32 = 1;
const DLSS_IS_HDR: i32 = 1 << 0;
const DLSS_MV_LOW_RES: i32 = 1 << 1;
const DLSS_MV_JITTERED: i32 = 1 << 2;
const DLSS_DEPTH_INVERTED: i32 = 1 << 3;
const DLSS_AUTO_EXPOSURE: i32 = 1 << 6;
/// `NVSDK_NGX_DLSS_Hint_Render_Preset_M`.
const PRESET_M: u32 = 13;

/// `NVSDK_NGX_SUCCEED`.
fn succeeded(result: u32) -> bool {
    result & 0xFFF0_0000 != 0xBAD0_0000
}

// The core's exports (`nvsdk_ngx.h`; `__cdecl`, the Win64 convention).
type InitProjectId = unsafe extern "C" fn(
    project: *const u8,
    engine: i32,
    engine_version: *const u8,
    data_path: *const u16,
    device: *mut c_void,
    version: u32,
    info: *const CommonInfo,
) -> u32;
type GetParams = unsafe extern "C" fn(out: *mut *mut Params) -> u32;
type DestroyParams = unsafe extern "C" fn(params: *mut Params) -> u32;
type CreateFeature = unsafe extern "C" fn(
    list: *mut c_void,
    feature: i32,
    params: *mut Params,
    handle: *mut *mut c_void,
) -> u32;
type EvaluateFeature = unsafe extern "C" fn(
    list: *mut c_void,
    handle: *const c_void,
    params: *const Params,
    progress: *const c_void,
) -> u32;
type ReleaseFeature = unsafe extern "C" fn(handle: *mut c_void) -> u32;
type LogCallback = unsafe extern "C" fn(message: *const u8, level: u32, feature: i32);

/// `NVSDK_NGX_FeatureCommonInfo`.
#[repr(C)]
struct CommonInfo {
    paths: *const *const u16,
    path_count: u32,
    internal: *mut c_void,
    log: Option<LogCallback>,
    log_level: u32,
    other_sinks_off: bool,
}

/// `NVSDK_NGX_Parameter`: a C++ object, its virtual function table first.
#[repr(C)]
struct Params {
    vtable: *const usize,
}

/// Where each `Set` and `Get` overload of `NVSDK_NGX_Parameter` is in its
/// table. Declared: `Set` for u64, f32, f64, u32, i32, D3D11, D3D12,
/// pointer, the same eight `Get`, then `Reset`. MSVC places the overloads
/// of one name in reverse order of declaration; which layout the core has
/// is found at start ([`probe`]).
#[derive(Clone, Copy, Debug)]
struct Layout {
    set_u32: usize,
    set_i32: usize,
    set_f32: usize,
    set_d3d12: usize,
    get_u32: usize,
    get_i32: usize,
    get_f32: usize,
    name: &'static str,
}

const LAYOUTS: [Layout; 2] = [
    Layout {
        set_u32: 4,
        set_i32: 3,
        set_f32: 6,
        set_d3d12: 1,
        get_u32: 12,
        get_i32: 11,
        get_f32: 14,
        name: "overloads in reverse order",
    },
    Layout {
        set_u32: 3,
        set_i32: 4,
        set_f32: 1,
        set_d3d12: 6,
        get_u32: 11,
        get_i32: 12,
        get_f32: 9,
        name: "overloads in declared order",
    },
];

/// A parameter map of NGX's and the layout of its table.
#[derive(Clone, Copy)]
struct Map {
    params: *mut Params,
    layout: Layout,
}

impl Map {
    fn slot(&self, index: usize) -> usize {
        // SAFETY: a live map from the core; its table has 17 entries and
        // every index here is below that.
        unsafe { (*self.params).vtable.add(index).read() }
    }

    fn set_u32(&self, name: &std::ffi::CStr, value: u32) {
        // SAFETY: the table's entry for this overload ([`Layout`]).
        let f: unsafe extern "C" fn(*mut Params, *const u8, u32) =
            unsafe { std::mem::transmute(self.slot(self.layout.set_u32)) };
        // SAFETY: a live map and a terminated name.
        unsafe { f(self.params, name.as_ptr().cast(), value) };
    }

    fn set_i32(&self, name: &std::ffi::CStr, value: i32) {
        // SAFETY: as `set_u32`.
        let f: unsafe extern "C" fn(*mut Params, *const u8, i32) =
            unsafe { std::mem::transmute(self.slot(self.layout.set_i32)) };
        // SAFETY: as `set_u32`.
        unsafe { f(self.params, name.as_ptr().cast(), value) };
    }

    fn set_f32(&self, name: &std::ffi::CStr, value: f32) {
        // SAFETY: as `set_u32`.
        let f: unsafe extern "C" fn(*mut Params, *const u8, f32) =
            unsafe { std::mem::transmute(self.slot(self.layout.set_f32)) };
        // SAFETY: as `set_u32`.
        unsafe { f(self.params, name.as_ptr().cast(), value) };
    }

    fn set_resource(&self, name: &std::ffi::CStr, value: *mut c_void) {
        // SAFETY: as `set_u32`.
        let f: unsafe extern "C" fn(*mut Params, *const u8, *mut c_void) =
            unsafe { std::mem::transmute(self.slot(self.layout.set_d3d12)) };
        // SAFETY: as `set_u32`; NGX holds no reference to the resource.
        unsafe { f(self.params, name.as_ptr().cast(), value) };
    }

    /// A `Get` overload into eight bytes (wider than any of the kinds read).
    fn get(&self, index: usize, name: &std::ffi::CStr) -> Option<u64> {
        let mut out = 0u64;
        // SAFETY: the table's entry; every overload takes a pointer to at
        // most eight bytes.
        let f: unsafe extern "C" fn(*const Params, *const u8, *mut u64) -> u32 =
            unsafe { std::mem::transmute(self.slot(index)) };
        // SAFETY: a live map, a terminated name and eight writable bytes.
        let result = unsafe { f(self.params, name.as_ptr().cast(), &mut out) };
        succeeded(result).then_some(out)
    }

    fn get_i32(&self, name: &std::ffi::CStr) -> Option<i32> {
        self.get(self.layout.get_i32, name).map(|v| v as u32 as i32)
    }

    fn get_u32(&self, name: &std::ffi::CStr) -> Option<u32> {
        self.get(self.layout.get_u32, name).map(|v| v as u32)
    }
}

/// The core's functions and what init gave.
struct Ngx {
    allocate: GetParams,
    destroy: DestroyParams,
    create: CreateFeature,
    evaluate: EvaluateFeature,
    release: ReleaseFeature,
    layout: Layout,
    preset: u32,
    negate_jitter: bool,
}

// SAFETY: function pointers into the core, and plain values.
unsafe impl Send for Ngx {}
// SAFETY: as above; calls into NGX go under [`LOCK`].
unsafe impl Sync for Ngx {}

static NGX: OnceLock<Ngx> = OnceLock::new();

/// NGX is not thread-safe: its calls go one at a time.
static LOCK: Mutex<()> = Mutex::new(());

fn lock() -> std::sync::MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// The folders the registry names for NGX's core, in the order NVIDIA's own
/// loader reads them (`nvsdk_ngx_loader.h`): the driver's keys, then the
/// older location, which is the one Wine and Proton set.
fn core_folders() -> Vec<String> {
    [
        (
            r"SYSTEM\CurrentControlSet\Services\nvlddmkm\Parameters\NGXCore",
            "NGXPath",
        ),
        (
            r"SYSTEM\CurrentControlSet\Services\nvlddmkm\NGXCore",
            "NGXPath",
        ),
        (r"SOFTWARE\NVIDIA Corporation\Global\NGXCore", "FullPath"),
    ]
    .into_iter()
    .filter_map(|(key, value)| registry_text(key, value))
    .collect()
}

/// A text value under `HKEY_LOCAL_MACHINE`.
fn registry_text(key: &str, value: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    let key = wide(key);
    let value = wide(value);
    let mut buffer = vec![0u16; 1024];
    let mut bytes = (buffer.len() * 2) as u32;
    // SAFETY: terminated strings and a buffer of `bytes` bytes.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if status != 0 {
        return None;
    }
    let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..len]))
}

/// Loads NGX's core: from the registry's folders, else by name.
fn load_core() -> Result<(usize, String), String> {
    use windows_sys::Win32::System::LibraryLoader::LoadLibraryW;
    let mut tried = Vec::new();
    let named = core_folders()
        .into_iter()
        .map(|folder| format!(r"{}\_nvngx.dll", folder.trim_end_matches('\\')));
    for path in named.chain(["_nvngx.dll".to_owned(), "nvngx.dll".to_owned()]) {
        let w = wide(&path);
        // SAFETY: a terminated path.
        let module = unsafe { LoadLibraryW(w.as_ptr()) };
        if !module.is_null() {
            return Ok((module as usize, path));
        }
        tried.push(path);
    }
    Err(format!("no NGX core ({})", tried.join(", ")))
}

fn export(module: usize, name: &std::ffi::CStr) -> Result<usize, String> {
    use windows_sys::Win32::System::LibraryLoader::GetProcAddress;
    // SAFETY: a loaded module and a terminated name.
    match unsafe { GetProcAddress(module as _, name.as_ptr().cast()) } {
        Some(f) => Ok(f as usize),
        None => Err(format!("the NGX core has no {}", name.to_string_lossy())),
    }
}

/// NGX's own log lines (`VICTORY_DLSS_LOG=1`, `2` for all of them).
unsafe extern "C" fn ngx_log(message: *const u8, _level: u32, _feature: i32) {
    if message.is_null() {
        return;
    }
    // SAFETY: NGX passes a terminated string, valid for the call.
    let text = unsafe { std::ffi::CStr::from_ptr(message.cast()) };
    if cfg!(test) {
        eprintln!("NGX: {}", text.to_string_lossy().trim_end());
    }
    tracing::info!(
        "NGX: the library says: {}",
        text.to_string_lossy().trim_end()
    );
}

/// Which layout the core's parameter maps have: an integer and a float set
/// and read back on a map of its own. None if neither layout reads them.
fn probe(allocate: GetParams, destroy: DestroyParams) -> Option<Layout> {
    for layout in LAYOUTS {
        let mut params = std::ptr::null_mut();
        // SAFETY: the core's export; it writes the map's pointer.
        if !succeeded(unsafe { allocate(&mut params) }) || params.is_null() {
            return None;
        }
        let map = Map { params, layout };
        map.set_u32(c"victory.probe.u32", 0x1234_5678);
        map.set_f32(c"victory.probe.f32", 2.5);
        let whole = map.get_u32(c"victory.probe.u32") == Some(0x1234_5678)
            && map
                .get(layout.get_f32, c"victory.probe.f32")
                .map(|v| v as u32)
                == Some(2.5f32.to_bits());
        // SAFETY: a map from `allocate`.
        unsafe { destroy(params) };
        if whole {
            return Some(layout);
        }
    }
    None
}

/// The preset asked (`VICTORY_DLSS_PRESET`: a letter or the number), else M.
fn preset() -> u32 {
    match std::env::var("VICTORY_DLSS_PRESET") {
        Ok(v) => {
            let v = v.trim();
            match v.parse::<u32>() {
                Ok(n) => n,
                Err(_) => match v.to_ascii_uppercase().as_bytes() {
                    [c @ b'A'..=b'O'] => u32::from(c - b'A') + 1,
                    _ => PRESET_M,
                },
            }
        }
        Err(_) => PRESET_M,
    }
}

fn preset_name(preset: u32) -> String {
    match preset {
        1..=15 => char::from(b'A' + (preset - 1) as u8).to_string(),
        n => n.to_string(),
    }
}

/// Whether DLSS is asked for (`VICTORY_DLSS=1`).
pub fn asked() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("VICTORY_DLSS").is_ok_and(|v| {
            let v = v.trim();
            !v.is_empty() && v != "0"
        })
    })
}

/// Makes NGX ready on the host device, once: loads the core, initialises it
/// with a project identifier, asks whether DLSS is there and checks the
/// parameter maps' layout. Ok: the line to print; Err: why DLSS is not used.
/// Later calls give the first answer.
pub fn prepare() -> Result<String, String> {
    DONE.get_or_init(prepare_once).clone()
}

static DONE: OnceLock<Result<String, String>> = OnceLock::new();

/// Whether [`prepare`] ran and DLSS is not used (FidelityFX upscales).
pub fn refused() -> bool {
    DONE.get().is_some_and(Result::is_err)
}

/// Whether [`prepare`] made DLSS ready.
pub fn ready() -> bool {
    NGX.get().is_some()
}

fn prepare_once() -> Result<String, String> {
    let host = crate::host::host().ok_or("no host D3D12 device")?;
    let (module, core) = load_core()?;
    let init = export(module, c"NVSDK_NGX_D3D12_Init_ProjectID")?;
    let get_capability = export(module, c"NVSDK_NGX_D3D12_GetCapabilityParameters")?;
    let allocate = export(module, c"NVSDK_NGX_D3D12_AllocateParameters")?;
    let destroy = export(module, c"NVSDK_NGX_D3D12_DestroyParameters")?;
    let create = export(module, c"NVSDK_NGX_D3D12_CreateFeature")?;
    let evaluate = export(module, c"NVSDK_NGX_D3D12_EvaluateFeature")?;
    let release = export(module, c"NVSDK_NGX_D3D12_ReleaseFeature")?;
    // SAFETY: the core's exports, of these signatures (`nvsdk_ngx.h`).
    let (init, get_capability, allocate, destroy, create, evaluate, release): (
        InitProjectId,
        GetParams,
        GetParams,
        DestroyParams,
        CreateFeature,
        EvaluateFeature,
        ReleaseFeature,
    ) = unsafe {
        (
            std::mem::transmute::<usize, InitProjectId>(init),
            std::mem::transmute::<usize, GetParams>(get_capability),
            std::mem::transmute::<usize, GetParams>(allocate),
            std::mem::transmute::<usize, DestroyParams>(destroy),
            std::mem::transmute::<usize, CreateFeature>(create),
            std::mem::transmute::<usize, EvaluateFeature>(evaluate),
            std::mem::transmute::<usize, ReleaseFeature>(release),
        )
    };
    // The model's folder, searched after the program's own.
    let model = std::env::var("VICTORY_DLSS_DIR")
        .ok()
        .filter(|p| !p.trim().is_empty());
    // Kept for the run: NGX may look in the folder after init returns.
    let paths: &'static [*const u16] = Box::leak(
        model
            .as_deref()
            .map(|p| Box::leak(wide(p).into_boxed_slice()).as_ptr())
            .into_iter()
            .collect(),
    );
    let log_level = std::env::var("VICTORY_DLSS_LOG")
        .ok()
        .and_then(|v| v.trim().parse::<u32>().ok())
        .unwrap_or(0)
        .min(2);
    let log = log_level != 0;
    let info: &'static CommonInfo = Box::leak(Box::new(CommonInfo {
        paths: if paths.is_empty() {
            std::ptr::null()
        } else {
            paths.as_ptr()
        },
        path_count: paths.len() as u32,
        internal: std::ptr::null_mut(),
        log: log.then_some(ngx_log as LogCallback),
        log_level,
        other_sinks_off: false,
    }));
    // NGX writes its own files (logs) under this folder.
    let data = wide(&std::env::temp_dir().to_string_lossy());
    // A project identifier of ours (GUID form), engine "custom".
    const PROJECT: &std::ffi::CStr = c"3b7a2d10-6c4e-4f0b-8a91-5d2e7c1f9a64";
    // SAFETY: the export, with terminated strings, the live host device and
    // an information block that outlives the call.
    let result = unsafe {
        init(
            PROJECT.as_ptr().cast(),
            NGX_ENGINE_CUSTOM,
            c"1.0".as_ptr().cast(),
            data.as_ptr(),
            host.device.as_raw(),
            NGX_VERSION_API,
            info,
        )
    };
    if !succeeded(result) {
        return Err(format!("NGX init refused ({result:#x}; core {core})"));
    }
    let layout =
        probe(allocate, destroy).ok_or("NGX's parameter maps have neither known layout")?;
    let mut caps = std::ptr::null_mut();
    // SAFETY: the export; it writes the map's pointer.
    let result = unsafe { get_capability(&mut caps) };
    if !succeeded(result) || caps.is_null() {
        return Err(format!("NGX gave no capability parameters ({result:#x})"));
    }
    let map = Map {
        params: caps,
        layout,
    };
    let available = map.get_i32(c"SuperSampling.Available");
    let old_driver = map.get_i32(c"SuperSampling.NeedsUpdatedDriver");
    let init_result = map.get_i32(c"SuperSampling.FeatureInitResult");
    // SAFETY: a map from `get_capability`, which the caller destroys.
    unsafe { destroy(caps) };
    if old_driver.is_some_and(|v| v != 0) {
        return Err("DLSS needs a newer driver".to_owned());
    }
    if available != Some(1) {
        return Err(format!(
            "DLSS is not available (SuperSampling.Available {available:?}, FeatureInitResult {init_result:?}; \
             model folder {})",
            model
                .as_deref()
                .unwrap_or("none: VICTORY_DLSS_DIR unset")
        ));
    }
    let preset = preset();
    let negate_jitter = std::env::var("VICTORY_DLSS_JITTER").as_deref() == Ok("negate");
    let _ = NGX.set(Ngx {
        allocate,
        destroy,
        create,
        evaluate,
        release,
        layout,
        preset,
        negate_jitter,
    });
    Ok(format!(
        "NGX core {core}, model folder {}, preset {}, parameter maps with {}{}",
        model.as_deref().unwrap_or("none (the program's own)"),
        preset_name(preset),
        layout.name,
        if negate_jitter {
            ", jitter negated (VICTORY_DLSS_JITTER=negate)"
        } else {
            ""
        }
    ))
}

/// A DLSS feature and the parameter map it is evaluated with.
struct Feature {
    handle: usize,
    params: usize,
    /// Render and output size it was made for.
    render: [u32; 2],
    output: [u32; 2],
    /// Made to find the exposure itself (the context's flag, or a dispatch
    /// without an exposure texture).
    auto_exposure: bool,
}

// SAFETY: two integers that name NGX objects; they are used under `LOCK`.
unsafe impl Send for Feature {}
// SAFETY: as above.
unsafe impl Sync for Feature {}

impl Drop for Feature {
    fn drop(&mut self) {
        let Some(ngx) = NGX.get() else { return };
        let _held = lock();
        // SAFETY: a handle and a map from the core. The caller of the drop
        // (the context's destruction) has let the lists that used it run.
        unsafe {
            let result = (ngx.release)(self.handle as *mut c_void);
            if !succeeded(result) {
                tracing::warn!(
                    result = format_args!("{result:#x}"),
                    "DLSS: a feature could not be released"
                );
            }
            (ngx.destroy)(self.params as *mut Params);
        }
    }
}

static EVALUATED: AtomicU64 = AtomicU64::new(0);
static FAILED: AtomicU64 = AtomicU64::new(0);

fn once_failed(what: &str, result: u32) {
    FAILED.fetch_add(1, Relaxed);
    static SAID: AtomicBool = AtomicBool::new(false);
    if !SAID.swap(true, Relaxed) {
        tracing::error!(
            what,
            result = format_args!("{result:#x}"),
            "DLSS: a call failed; the title's upscaled picture is not written (said once; counted)"
        );
    }
}

/// The perf-quality value for a render-to-output ratio.
fn perf_quality(ratio: f32) -> i32 {
    match ratio {
        r if r >= 0.98 => 5, // DLAA
        r if r >= 0.65 => 2, // MaxQuality (0.667)
        r if r >= 0.57 => 1, // Balanced (0.58)
        r if r >= 0.49 => 0, // MaxPerf (0.5)
        _ => 3,              // UltraPerformance (0.333)
    }
}

/// FSR's Halton number (`ffx_fsr3upscaler.cpp` `halton`).
fn halton(index: i32, base: i32) -> f32 {
    let (mut f, mut result) = (1.0f32, 0.0f32);
    let mut current = index;
    while current > 0 {
        f /= base as f32;
        result += f * (current % base) as f32;
        current = (current as f32 / base as f32).floor() as i32;
    }
    result
}

/// The jitter phase count FSR answers for a render and a display width: 8
/// times the ratio of pixel areas.
pub fn phase_count(render_width: u32, display_width: u32) -> i32 {
    (8.0f32 * (display_width as f32 / render_width.max(1) as f32).powf(2.0)) as i32
}

/// The jitter offset FSR answers for phase `index` of `count`.
pub fn jitter_offset(index: i32, count: i32) -> (f32, f32) {
    let i = index.rem_euclid(count.max(1)) + 1;
    (halton(i, 2) - 0.5, halton(i, 3) - 0.5)
}

/// A title upscaler context run by DLSS.
pub struct Upscaler {
    flags: u32,
    max_render: [u32; 2],
    feature: Mutex<Option<Arc<Feature>>>,
    /// What the last feature that could not be made was asked for (render
    /// and output size, auto exposure): not tried again as long as the
    /// title asks the same.
    refused: Mutex<Option<([u32; 2], [u32; 2], bool)>>,
    /// Features replaced by one of another size: let go with the context.
    retired: Mutex<Vec<Arc<Feature>>>,
}

/// One upscaling, on host textures in the states the title named.
pub struct Evaluation<'a> {
    pub color: &'a ID3D12Resource,
    pub depth: &'a ID3D12Resource,
    pub motion_vectors: &'a ID3D12Resource,
    pub exposure: Option<&'a ID3D12Resource>,
    pub output: &'a ID3D12Resource,
    pub jitter: [f32; 2],
    pub motion_scale: [f32; 2],
    pub render: [u32; 2],
    pub upscale: [u32; 2],
    pub frame_ms: f32,
    pub pre_exposure: f32,
    pub reset: bool,
}

impl Upscaler {
    /// A context for the title's creation: its FidelityFX flags and the
    /// largest render size it named.
    pub fn new(flags: u32, max_render: [u32; 2]) -> Self {
        Self {
            flags,
            max_render,
            feature: Mutex::new(None),
            refused: Mutex::new(None),
            retired: Mutex::new(Vec::new()),
        }
    }

    fn make_feature(
        &self,
        ngx: &Ngx,
        list: *mut c_void,
        render: [u32; 2],
        output: [u32; 2],
        auto_exposure: bool,
    ) -> Option<Feature> {
        let mut params = std::ptr::null_mut();
        // SAFETY: the export; it writes the map's pointer.
        let result = unsafe { (ngx.allocate)(&mut params) };
        if !succeeded(result) || params.is_null() {
            once_failed("allocating a parameter map", result);
            return None;
        }
        let map = Map {
            params,
            layout: ngx.layout,
        };
        let quality = perf_quality(render[0] as f32 / output[0].max(1) as f32);
        let mut flags = 0;
        if self.flags & FFX_HDR != 0 {
            flags |= DLSS_IS_HDR;
        }
        if self.flags & FFX_DISPLAY_RESOLUTION_MV == 0 {
            flags |= DLSS_MV_LOW_RES;
        }
        if self.flags & FFX_MV_JITTERED != 0 {
            flags |= DLSS_MV_JITTERED;
        }
        if self.flags & FFX_DEPTH_INVERTED != 0 {
            flags |= DLSS_DEPTH_INVERTED;
        }
        if auto_exposure {
            flags |= DLSS_AUTO_EXPOSURE;
        }
        map.set_u32(c"CreationNodeMask", 1);
        map.set_u32(c"VisibilityNodeMask", 1);
        map.set_u32(c"Width", render[0]);
        map.set_u32(c"Height", render[1]);
        map.set_u32(c"OutWidth", output[0]);
        map.set_u32(c"OutHeight", output[1]);
        map.set_i32(c"PerfQualityValue", quality);
        map.set_i32(c"DLSS.Feature.Create.Flags", flags);
        map.set_i32(c"DLSS.Enable.Output.Subrects", 0);
        map.set_i32(c"FreeMemOnReleaseFeature", 1);
        for hint in [
            c"DLSS.Hint.Render.Preset.DLAA",
            c"DLSS.Hint.Render.Preset.Quality",
            c"DLSS.Hint.Render.Preset.Balanced",
            c"DLSS.Hint.Render.Preset.Performance",
            c"DLSS.Hint.Render.Preset.UltraPerformance",
            c"DLSS.Hint.Render.Preset.UltraQuality",
        ] {
            map.set_u32(hint, ngx.preset);
        }
        let mut handle = std::ptr::null_mut();
        // SAFETY: an open host list, a map of the core's and its out pointer.
        let result =
            unsafe { (ngx.create)(list, NGX_FEATURE_SUPER_SAMPLING, params, &mut handle) };
        if !succeeded(result) || handle.is_null() {
            // SAFETY: a map from `allocate`.
            unsafe { (ngx.destroy)(params) };
            once_failed("creating the feature", result);
            return None;
        }
        tracing::info!(
            render = format_args!("{}x{}", render[0], render[1]),
            output = format_args!("{}x{}", output[0], output[1]),
            perf_quality = quality,
            preset = preset_name(ngx.preset),
            flags = format_args!("{flags:#x}"),
            "DLSS: feature made"
        );
        Some(Feature {
            handle: handle as usize,
            params: params as usize,
            render,
            output,
            auto_exposure,
        })
    }

    /// Records one DLSS evaluation into `list` (an open host list). True if
    /// NGX took it. NGX leaves the list's bound state its own: the caller
    /// sets the title's again before its next draw or dispatch.
    pub fn evaluate(&self, list: &ID3D12GraphicsCommandList, e: &Evaluation<'_>) -> bool {
        let Some(ngx) = NGX.get() else { return false };
        let raw = list.as_raw();
        let wanted_render = [
            self.max_render[0].max(e.render[0]),
            self.max_render[1].max(e.render[1]),
        ];
        // With no exposure texture the feature finds the exposure.
        let auto_exposure = self.flags & FFX_AUTO_EXPOSURE != 0 || e.exposure.is_none();
        // The feature for these sizes, made on this list if it is not yet.
        let feature = {
            let mut slot = self.feature.lock().unwrap_or_else(|p| p.into_inner());
            let fits = slot.as_ref().is_some_and(|f| {
                f.output == e.upscale
                    && e.render[0] <= f.render[0]
                    && e.render[1] <= f.render[1]
                    && (f.auto_exposure || !auto_exposure)
            });
            let asked = (wanted_render, e.upscale, auto_exposure);
            let mut refused = self.refused.lock().unwrap_or_else(|p| p.into_inner());
            if fits {
                slot.clone()
            } else if *refused == Some(asked) {
                None
            } else {
                let made = {
                    let _held = lock();
                    self.make_feature(ngx, raw, wanted_render, e.upscale, auto_exposure)
                };
                *refused = made.is_none().then_some(asked);
                let feature = made.map(Arc::new);
                // Lists already recorded may still evaluate the old one.
                if let Some(old) = std::mem::replace(&mut *slot, feature.clone()) {
                    self.retired
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .push(old);
                }
                feature
            }
        };
        let Some(feature) = feature else {
            return false;
        };
        let map = Map {
            params: feature.params as *mut Params,
            layout: ngx.layout,
        };
        let jitter = if ngx.negate_jitter {
            [-e.jitter[0], -e.jitter[1]]
        } else {
            e.jitter
        };
        let one_if_zero = |v: f32| if v == 0.0 { 1.0 } else { v };
        let result = {
            let _held = lock();
            map.set_resource(c"Color", e.color.as_raw());
            map.set_resource(c"Output", e.output.as_raw());
            map.set_resource(c"Depth", e.depth.as_raw());
            map.set_resource(c"MotionVectors", e.motion_vectors.as_raw());
            map.set_resource(
                c"ExposureTexture",
                e.exposure.map_or(std::ptr::null_mut(), Interface::as_raw),
            );
            map.set_f32(c"Jitter.Offset.X", jitter[0]);
            map.set_f32(c"Jitter.Offset.Y", jitter[1]);
            map.set_f32(c"MV.Scale.X", one_if_zero(e.motion_scale[0]));
            map.set_f32(c"MV.Scale.Y", one_if_zero(e.motion_scale[1]));
            map.set_i32(c"Reset", i32::from(e.reset));
            map.set_f32(c"Sharpness", 0.0);
            map.set_u32(c"DLSS.Render.Subrect.Dimensions.Width", e.render[0]);
            map.set_u32(c"DLSS.Render.Subrect.Dimensions.Height", e.render[1]);
            map.set_f32(c"DLSS.Pre.Exposure", one_if_zero(e.pre_exposure));
            map.set_f32(c"DLSS.Exposure.Scale", 1.0);
            map.set_f32(c"FrameTimeDeltaInMsec", e.frame_ms);
            // SAFETY: an open host list, a live feature and its map.
            unsafe {
                (ngx.evaluate)(
                    raw,
                    feature.handle as *const c_void,
                    map.params,
                    std::ptr::null(),
                )
            }
        };
        if succeeded(result) {
            let n = EVALUATED.fetch_add(1, Relaxed) + 1;
            if n == 1 || n.is_power_of_two() && n >= 1024 {
                tracing::info!(
                    evaluated = n,
                    failed = FAILED.load(Relaxed),
                    render = format_args!("{}x{}", e.render[0], e.render[1]),
                    output = format_args!("{}x{}", e.upscale[0], e.upscale[1]),
                    exposure_given = e.exposure.is_some(),
                    "DLSS: evaluations recorded"
                );
            }
            true
        } else {
            once_failed("evaluating", result);
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ngx_results_read_as_the_sdk_reads_them() {
        assert!(succeeded(1));
        assert!(succeeded(0));
        assert!(!succeeded(0xBAD0_0001));
        assert!(!succeeded(0xBAD0_000C));
    }

    #[test]
    fn the_quality_follows_the_render_ratio() {
        assert_eq!(perf_quality(1.0), 5);
        assert_eq!(perf_quality(2.0 / 3.0), 2);
        assert_eq!(perf_quality(1.0 / 1.7), 1);
        assert_eq!(perf_quality(0.5), 0);
        assert_eq!(perf_quality(1.0 / 3.0), 3);
    }

    #[test]
    fn jitter_is_answered_as_fsr_answers_it() {
        // 2x per axis: 8 * 4 phases.
        assert_eq!(phase_count(960, 1920), 32);
        assert_eq!(phase_count(1280, 2560), 32);
        // 1.5x per axis: 8 * 2.25.
        assert_eq!(phase_count(1706, 2560), 18);
        let (x, y) = jitter_offset(0, 32);
        assert_eq!((x, y), (0.0, 1.0 / 3.0 - 0.5));
        // Offsets stay inside the pixel, and the sequence repeats.
        for i in 0..64 {
            let (x, y) = jitter_offset(i, 32);
            assert!((-0.5..0.5).contains(&x) && (-0.5..0.5).contains(&y));
            assert_eq!(jitter_offset(i, 32), jitter_offset(i + 32, 32));
        }
    }

    /// On a machine with the driver's NGX in the prefix:
    /// `VICTORY_DLSS_LOG=2 VICTORY_DLSS_DIR=... <test exe> --ignored ngx_gets_ready --nocapture`.
    #[test]
    #[ignore = "needs an NVIDIA card, NGX's core and NVAPI in the prefix"]
    fn ngx_gets_ready_on_this_machine() {
        let answer = prepare();
        eprintln!("prepare: {answer:?}");
        assert!(answer.is_ok());
    }

    #[test]
    fn presets_are_named_by_letter() {
        assert_eq!(preset_name(PRESET_M), "M");
        assert_eq!(preset_name(1), "A");
        assert_eq!(preset_name(40), "40");
    }
}
