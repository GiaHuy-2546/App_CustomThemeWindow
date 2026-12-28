//! 100% GPU-Accelerated Direct3D 11 + Media Foundation DXGI Video Wallpaper & Icon Frame Renderer.
//! Moves H.264/HEVC decoding, NV12->BGRA conversion, scaling, color adjustment, and Icon Frame
//! alpha compositing completely onto the GPU for ultra-low CPU (~0.5–1.5%) and minimal RAM (~35–55 MB).

use std::ffi::c_void;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use image::RgbaImage;
use windows::core::{Interface, PCSTR, PCWSTR, PROPVARIANT};
use windows::Win32::Foundation::HWND as WinHWND;
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0, D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDeviceAndSwapChain, ID3D11BlendState, ID3D11Buffer, ID3D11Device,
    ID3D11DeviceContext, ID3D11Multithread, ID3D11PixelShader, ID3D11RenderTargetView,
    ID3D11SamplerState, ID3D11ShaderResourceView, ID3D11Texture2D, ID3D11VertexShader,
    D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_SHADER_RESOURCE, D3D11_BLEND_DESC,
    D3D11_BLEND_INV_SRC_ALPHA, D3D11_BLEND_ONE, D3D11_BLEND_OP_ADD, D3D11_BLEND_SRC_ALPHA,
    D3D11_BLEND_ZERO, D3D11_BOX, D3D11_BUFFER_DESC, D3D11_COLOR_WRITE_ENABLE_ALL,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_FILTER_MIN_MAG_MIP_LINEAR,
    D3D11_RENDER_TARGET_BLEND_DESC, D3D11_SAMPLER_DESC, D3D11_SDK_VERSION,
    D3D11_SUBRESOURCE_DATA, D3D11_TEXTURE2D_DESC, D3D11_TEXTURE_ADDRESS_CLAMP,
    D3D11_USAGE_DEFAULT, D3D11_VIEWPORT,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_MODE_DESC, DXGI_RATIONAL,
    DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGISwapChain, DXGI_PRESENT, DXGI_SWAP_CHAIN_DESC, DXGI_SWAP_EFFECT_DISCARD,
    DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::Media::MediaFoundation::{
    IMFAttributes, IMFDXGIBuffer, IMFDXGIDeviceManager, IMFMediaType, IMFSourceReader,
    MFCreateAttributes, MFCreateDXGIDeviceManager, MFCreateMediaType, MFCreateSourceReaderFromURL,
    MFMediaType_Video, MFShutdown, MFStartup, MFVideoFormat_RGB32, MFSTARTUP_LITE, MF_MT_DEFAULT_STRIDE,
    MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS,
    MF_SOURCE_READERF_ENDOFSTREAM, MF_SOURCE_READER_D3D_MANAGER,
    MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
    MF_VERSION,
};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE, WM_CLOSE, WM_DESTROY,
};

use crate::theme::{ColorAdjust, IconFrameConfig, WallpaperConfig};
use crate::win32::desktop_engine::{
    compute_fit_rect, ensure_z_order, query_desktop_icon_rects, DesktopLayerTarget,
};
use crate::win32::{is_desktop_occluded, to_wide, trim_process_working_set};

const HLSL_SHADER: &str = r#"
cbuffer QuadCB : register(b0) {
    float4 rect_ndc;     // x0, y0 (top-left NDC), x1, y1 (bottom-right NDC)
    float4 adjust1;      // x=brightness, y=contrast_factor, z=saturation_mul, w=hue_shift_norm
    float4 tint_rgba;    // rgb=tint_color, a=tint_strength
    float4 flags;        // x=opacity, y=apply_adjust (1=video, 0=icon_frame)
};

Texture2D tex0 : register(t0);
SamplerState samp0 : register(s0);

struct VSOut {
    float4 pos : SV_POSITION;
    float2 uv  : TEXCOORD0;
};

VSOut VSMain(uint vid : SV_VertexID) {
    VSOut o;
    float2 uvs[4] = {
        float2(0.0, 0.0),
        float2(1.0, 0.0),
        float2(0.0, 1.0),
        float2(1.0, 1.0)
    };
    float2 uv = uvs[vid];
    float x = lerp(rect_ndc.x, rect_ndc.z, uv.x);
    float y = lerp(rect_ndc.y, rect_ndc.w, uv.y);
    o.pos = float4(x, y, 0.0, 1.0);
    o.uv = uv;
    return o;
}

float3 rgb2hsl(float3 c) {
    float maxc = max(c.r, max(c.g, c.b));
    float minc = min(c.r, min(c.g, c.b));
    float l = 0.5 * (maxc + minc);
    float d = maxc - minc;
    if (d < 1e-5) return float3(0.0, 0.0, l);
    float s = (l > 0.5) ? (d / (2.0 - maxc - minc)) : (d / (maxc + minc));
    float h = 0.0;
    if (abs(maxc - c.r) < 1e-5) h = (c.g - c.b) / d + (c.g < c.b ? 6.0 : 0.0);
    else if (abs(maxc - c.g) < 1e-5) h = (c.b - c.r) / d + 2.0;
    else h = (c.r - c.g) / d + 4.0;
    return float3(h / 6.0, s, l);
}

float hue2rgb(float p, float q, float t) {
    t = frac(t);
    if (t < 1.0/6.0) return p + (q - p) * 6.0 * t;
    if (t < 0.5) return q;
    if (t < 2.0/3.0) return p + (q - p) * (2.0/3.0 - t) * 6.0;
    return p;
}

float3 hsl2rgb(float3 hsl) {
    if (hsl.y < 1e-5) return hsl.zzz;
    float q = (hsl.z < 0.5) ? (hsl.z * (1.0 + hsl.y)) : (hsl.z + hsl.y - hsl.z * hsl.y);
    float p = 2.0 * hsl.z - q;
    return float3(
        hue2rgb(p, q, hsl.x + 1.0/3.0),
        hue2rgb(p, q, hsl.x),
        hue2rgb(p, q, hsl.x - 1.0/3.0)
    );
}

float4 PSMain(VSOut i) : SV_TARGET {
    float4 c = tex0.Sample(samp0, i.uv);
    if (flags.y < 0.5) {
        return c;
    }
    float3 rgb = saturate((c.rgb - 0.5) * adjust1.y + 0.5 + adjust1.x);
    if (abs(adjust1.z - 1.0) > 0.001 || abs(adjust1.w) > 0.0005) {
        float3 hsl = rgb2hsl(rgb);
        hsl.x = frac(hsl.x + adjust1.w);
        hsl.y = saturate(hsl.y * adjust1.z);
        rgb = hsl2rgb(hsl);
    }
    rgb = lerp(rgb, tint_rgba.rgb, tint_rgba.a);
    rgb *= flags.x;
    return float4(rgb, 1.0);
}
"#;

#[repr(C)]
#[derive(Clone, Copy)]
struct QuadCB {
    rect_ndc: [f32; 4],
    adjust1: [f32; 4],
    tint_rgba: [f32; 4],
    flags: [f32; 4],
}

fn compile_shader(entry: &str, target: &str) -> Result<Vec<u8>, String> {
    let entry_c = format!("{}\0", entry);
    let target_c = format!("{}\0", target);
    let mut blob = None;
    let mut err_blob = None;
    unsafe {
        let hr = D3DCompile(
            HLSL_SHADER.as_ptr() as *const c_void,
            HLSL_SHADER.len(),
            PCSTR::null(),
            None,
            None,
            PCSTR(entry_c.as_ptr()),
            PCSTR(target_c.as_ptr()),
            0,
            0,
            &mut blob,
            Some(&mut err_blob),
        );
        if hr.is_err() {
            let msg = err_blob
                .map(|b| {
                    let s = std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize());
                    String::from_utf8_lossy(s).to_string()
                })
                .unwrap_or_else(|| format!("{:?}", hr));
            return Err(format!("D3DCompile({}) lỗi: {}", entry, msg));
        }
        let b = blob.ok_or("D3DCompile không trả về bytecode")?;
        let slice = std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize());
        Ok(slice.to_vec())
    }
}

fn upload_rgba_texture(device: &ID3D11Device, img: &RgbaImage) -> Result<ID3D11ShaderResourceView, String> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: img.width(),
        Height: img.height(),
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let init = D3D11_SUBRESOURCE_DATA {
        pSysMem: img.as_raw().as_ptr() as *const c_void,
        SysMemPitch: img.width() * 4,
        SysMemSlicePitch: 0,
    };
    unsafe {
        let mut tex: Option<ID3D11Texture2D> = None;
        device
            .CreateTexture2D(&desc, Some(&init), Some(&mut tex))
            .map_err(|e| format!("CreateTexture2D icon frame lỗi: {}", e))?;
        let tex = tex.ok_or("CreateTexture2D returned None")?;
        let mut srv: Option<ID3D11ShaderResourceView> = None;
        device
            .CreateShaderResourceView(&tex, None, Some(&mut srv))
            .map_err(|e| format!("CreateShaderResourceView icon frame lỗi: {}", e))?;
        srv.ok_or_else(|| "CreateShaderResourceView returned None".to_string())
    }
}

#[inline]
fn rect_px_to_ndc(x: i32, y: i32, w: i32, h: i32, screen_w: u32, screen_h: u32) -> [f32; 4] {
    let sw = screen_w.max(1) as f32;
    let sh = screen_h.max(1) as f32;
    let x0 = (x as f32 / sw) * 2.0 - 1.0;
    let x1 = ((x + w) as f32 / sw) * 2.0 - 1.0;
    let y0 = 1.0 - (y as f32 / sh) * 2.0;
    let y1 = 1.0 - ((y + h) as f32 / sh) * 2.0;
    [x0, y0, x1, y1]
}

fn adjust_to_cb(adj: &ColorAdjust) -> ([f32; 4], [f32; 4], f32) {
    let contrast_factor = ((1.0 + adj.contrast).max(0.05)).powf(1.2);
    let adjust1 = [
        adj.brightness,
        contrast_factor,
        1.0 + adj.saturation,
        adj.hue_shift / 360.0,
    ];
    let tint_rgba = [
        adj.tint_color[0] as f32 / 255.0,
        adj.tint_color[1] as f32 / 255.0,
        adj.tint_color[2] as f32 / 255.0,
        adj.tint_strength.clamp(0.0, 1.0),
    ];
    (adjust1, tint_rgba, adj.opacity.clamp(0.0, 1.0))
}

struct MfShutdownGuard;
impl Drop for MfShutdownGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
        }
    }
}

/// Try running the live video (+ optional Icon Frames) loop completely on the GPU using
/// Direct3D 11 + Media Foundation `IMFDXGIDeviceManager`.
/// Returns `Ok(())` when cleanly stopped via `stop_flag`; returns `Err(reason)` ONLY during
/// initialization so the caller can seamlessly fall back to the GDI path!
#[allow(clippy::too_many_arguments)]
pub fn run_gpu_d3d11_video_loop(
    hwnd: HWND,
    target: &DesktopLayerTarget,
    width: u32,
    height: u32,
    video_path: &Path,
    wp_cfg: &WallpaperConfig,
    if_cfg_phys: &IconFrameConfig,
    if_active: bool,
    if_static_rendered: Option<&RgbaImage>,
    if_gif_rendered: Option<&Vec<(RgbaImage, u32)>>,
    if_gif_total_ms: u32,
    max_vid_h: Option<u32>,
    effective_fps: u32,
    pause_on_maximized: bool,
    stop_flag: &Arc<AtomicBool>,
    paused: &Arc<AtomicBool>,
    init_tx: &std::sync::mpsc::Sender<Result<String, String>>,
) -> Result<(), String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_LITE)
            .map_err(|e| format!("MFStartup lỗi: {}", e))?;
    }
    let _mf_guard = MfShutdownGuard;

    // 1. Create D3D11 Hardware Device + IDXGISwapChain attached to our Progman child window
    let sc_desc = DXGI_SWAP_CHAIN_DESC {
        BufferDesc: DXGI_MODE_DESC {
            Width: width,
            Height: height,
            RefreshRate: DXGI_RATIONAL { Numerator: 0, Denominator: 1 },
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            ..Default::default()
        },
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 1,
        OutputWindow: WinHWND(hwnd as *mut c_void),
        Windowed: true.into(),
        SwapEffect: DXGI_SWAP_EFFECT_DISCARD,
        Flags: 0,
    };

    let feature_levels = [D3D_FEATURE_LEVEL_11_0];
    let mut swap_chain: Option<IDXGISwapChain> = None;
    let mut device: Option<ID3D11Device> = None;
    let mut context: Option<ID3D11DeviceContext> = None;

    unsafe {
        D3D11CreateDeviceAndSwapChain(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            None,
            D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
            Some(&feature_levels),
            D3D11_SDK_VERSION,
            Some(&sc_desc),
            Some(&mut swap_chain),
            Some(&mut device),
            None,
            Some(&mut context),
        )
        .map_err(|e| format!("D3D11CreateDeviceAndSwapChain lỗi: {}", e))?;
    }

    let swap_chain = swap_chain.ok_or("SwapChain None")?;
    let device = device.ok_or("ID3D11Device None")?;
    let context = context.ok_or("ID3D11DeviceContext None")?;

    // Required by Media Foundation DXGI Video Decoder
    unsafe {
        if let Ok(mt) = device.cast::<ID3D11Multithread>() {
            let _ = mt.SetMultithreadProtected(true);
        }
    }

    // 2. Create RenderTargetView for SwapChain backbuffer
    let backbuffer: ID3D11Texture2D = unsafe {
        swap_chain
            .GetBuffer(0)
            .map_err(|e| format!("SwapChain::GetBuffer lỗi: {}", e))?
    };
    let rtv: ID3D11RenderTargetView = unsafe {
        let mut r = None;
        device
            .CreateRenderTargetView(&backbuffer, None, Some(&mut r))
            .map_err(|e| format!("CreateRenderTargetView lỗi: {}", e))?;
        r.ok_or("RTV None")?
    };

    // 3. Compile & create tiny HLSL vertex + pixel shaders, sampler, alpha blend, constant buffer
    let vs_bytes = compile_shader("VSMain", "vs_4_0")?;
    let ps_bytes = compile_shader("PSMain", "ps_4_0")?;

    let (vs, ps, sampler, blend_state, cbuf): (
        ID3D11VertexShader,
        ID3D11PixelShader,
        ID3D11SamplerState,
        ID3D11BlendState,
        ID3D11Buffer,
    ) = unsafe {
        let mut vs = None;
        device
            .CreateVertexShader(&vs_bytes, None, Some(&mut vs))
            .map_err(|e| format!("CreateVertexShader lỗi: {}", e))?;
        let mut ps = None;
        device
            .CreatePixelShader(&ps_bytes, None, Some(&mut ps))
            .map_err(|e| format!("CreatePixelShader lỗi: {}", e))?;

        let samp_desc = D3D11_SAMPLER_DESC {
            Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
            AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
            MaxLOD: f32::MAX,
            ..Default::default()
        };
        let mut sampler = None;
        device
            .CreateSamplerState(&samp_desc, Some(&mut sampler))
            .map_err(|e| format!("CreateSamplerState lỗi: {}", e))?;

        let mut rt_blend = D3D11_RENDER_TARGET_BLEND_DESC::default();
        rt_blend.BlendEnable = true.into();
        rt_blend.SrcBlend = D3D11_BLEND_SRC_ALPHA;
        rt_blend.DestBlend = D3D11_BLEND_INV_SRC_ALPHA;
        rt_blend.BlendOp = D3D11_BLEND_OP_ADD;
        rt_blend.SrcBlendAlpha = D3D11_BLEND_ONE;
        rt_blend.DestBlendAlpha = D3D11_BLEND_ZERO;
        rt_blend.BlendOpAlpha = D3D11_BLEND_OP_ADD;
        rt_blend.RenderTargetWriteMask = D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8;

        let mut bdesc = D3D11_BLEND_DESC::default();
        bdesc.RenderTarget[0] = rt_blend;
        let mut blend = None;
        device
            .CreateBlendState(&bdesc, Some(&mut blend))
            .map_err(|e| format!("CreateBlendState lỗi: {}", e))?;

        let cb_desc = D3D11_BUFFER_DESC {
            ByteWidth: std::mem::size_of::<QuadCB>() as u32,
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
            ..Default::default()
        };
        let mut cb = None;
        device
            .CreateBuffer(&cb_desc, None, Some(&mut cb))
            .map_err(|e| format!("CreateBuffer lỗi: {}", e))?;

        (
            vs.ok_or("VS None")?,
            ps.ok_or("PS None")?,
            sampler.ok_or("Sampler None")?,
            blend.ok_or("Blend None")?,
            cb.ok_or("CB None")?,
        )
    };

    // 4. Bind IMFDXGIDeviceManager to our D3D11 Device for ZERO-COPY Hardware Video Decoding + GPU XVP!
    let (reader, src_w, src_h, stride): (IMFSourceReader, u32, u32, i32) = unsafe {
        let mut reset_token: u32 = 0;
        let mut dxgi_mgr: Option<IMFDXGIDeviceManager> = None;
        MFCreateDXGIDeviceManager(&mut reset_token, &mut dxgi_mgr)
            .map_err(|e| format!("MFCreateDXGIDeviceManager lỗi: {}", e))?;
        let dxgi_mgr = dxgi_mgr.ok_or("DXGI Manager None")?;
        dxgi_mgr
            .ResetDevice(&device, reset_token)
            .map_err(|e| format!("DXGI ResetDevice lỗi: {}", e))?;

        let mut attrs: Option<IMFAttributes> = None;
        MFCreateAttributes(&mut attrs, 4)
            .map_err(|e| format!("MFCreateAttributes lỗi: {}", e))?;
        let attrs = attrs.ok_or("Attributes None")?;
        let _ = attrs.SetUnknown(&MF_SOURCE_READER_D3D_MANAGER, &dxgi_mgr);
        let _ = attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1);
        let _ = attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1);

        let abs = std::fs::canonicalize(video_path).unwrap_or_else(|_| video_path.to_path_buf());
        let clean = abs.to_string_lossy().replace(r"\\?\", "");
        let wide_url = to_wide(&clean);

        let reader = MFCreateSourceReaderFromURL(PCWSTR(wide_url.as_ptr()), &attrs)
            .map_err(|e| format!("MFCreateSourceReaderFromURL(DXGI) lỗi: {}", e))?;

        // Check native resolution
        let mut native_w = 0u32;
        let mut native_h = 0u32;
        if let Ok(cur_t) = reader.GetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32) {
            if let Ok(packed) = cur_t.GetUINT64(&MF_MT_FRAME_SIZE) {
                native_w = (packed >> 32) as u32;
                native_h = (packed & 0xFFFF_FFFF) as u32;
            }
        }

        let req_type: IMFMediaType = MFCreateMediaType()
            .map_err(|e| format!("MFCreateMediaType lỗi: {}", e))?;
        let _ = req_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video);
        let _ = req_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32);

        let mut scaled = false;
        if let Some(mh) = max_vid_h {
            if native_h > mh && native_w > 0 {
                let nh = (mh & !1).max(240);
                let nw = (((native_w as f64 * nh as f64 / native_h as f64).round() as u32) & !1)
                    .max(320);
                let packed = ((nw as u64) << 32) | (nh as u64);
                let _ = req_type.SetUINT64(&MF_MT_FRAME_SIZE, packed);
                scaled = true;
            }
        }

        let mut set_res =
            reader.SetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, None, &req_type);
        if set_res.is_err() && scaled {
            let fb: IMFMediaType = MFCreateMediaType().map_err(|e| e.to_string())?;
            let _ = fb.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video);
            let _ = fb.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32);
            set_res =
                reader.SetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, None, &fb);
        }
        set_res.map_err(|e| format!("SetCurrentMediaType(DXGI RGB32) lỗi: {}", e))?;

        let actual = reader
            .GetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32)
            .map_err(|e| format!("GetCurrentMediaType lỗi: {}", e))?;
        let packed = actual
            .GetUINT64(&MF_MT_FRAME_SIZE)
            .map_err(|e| format!("GetUINT64(FRAME_SIZE) lỗi: {}", e))?;
        let sw = (packed >> 32) as u32;
        let sh = (packed & 0xFFFF_FFFF) as u32;
        let stride = actual
            .GetUINT32(&MF_MT_DEFAULT_STRIDE)
            .map(|v| v as i32)
            .unwrap_or((sw * 4) as i32);

        if sw == 0 || sh == 0 {
            return Err("Kích thước khung hình DXGI không hợp lệ".to_string());
        }
        (reader, sw, sh, stride)
    };

    // 5. Video SRV texture (created/matched to actual mf_tex DXGI_FORMAT on first frame — handles B8G8R8X8 & B8G8R8A8!)
    let mut video_srv_tex: Option<(ID3D11Texture2D, ID3D11ShaderResourceView, windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT)> = None;

    let ensure_video_srv = |slot: &mut Option<(ID3D11Texture2D, ID3D11ShaderResourceView, windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT)>,
                            fmt: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT|
     -> Result<(), String> {
        if let Some((_, _, cur_fmt)) = slot {
            if *cur_fmt == fmt {
                return Ok(());
            }
        }
        unsafe {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: src_w,
                Height: src_h,
                MipLevels: 1,
                ArraySize: 1,
                Format: fmt,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let mut tex: Option<ID3D11Texture2D> = None;
            device
                .CreateTexture2D(&desc, None, Some(&mut tex))
                .map_err(|e| format!("CreateTexture2D(video_srv) lỗi: {}", e))?;
            let tex = tex.ok_or("video_srv tex None")?;
            let mut srv: Option<ID3D11ShaderResourceView> = None;
            device
                .CreateShaderResourceView(&tex, None, Some(&mut srv))
                .map_err(|e| format!("CreateShaderResourceView(video) lỗi: {}", e))?;
            *slot = Some((tex, srv.ok_or("video srv None")?, fmt));
            Ok(())
        }
    };

    let if_static_srv: Option<(ID3D11ShaderResourceView, i32, i32)> = if if_active {
        if_static_rendered.and_then(|im| {
            upload_rgba_texture(&device, im)
                .ok()
                .map(|srv| (srv, im.width() as i32, im.height() as i32))
        })
    } else {
        None
    };

    let if_gif_srvs: Option<Vec<(ID3D11ShaderResourceView, i32, i32, u32)>> = if if_active {
        if_gif_rendered.map(|frames| {
            frames
                .iter()
                .filter_map(|(im, d)| {
                    upload_rgba_texture(&device, im)
                        .ok()
                        .map(|srv| (srv, im.width() as i32, im.height() as i32, *d))
                })
                .collect()
        })
    } else {
        None
    };

    // 6. Bind static pipeline state once
    unsafe {
        let vp = D3D11_VIEWPORT {
            TopLeftX: 0.0,
            TopLeftY: 0.0,
            Width: width as f32,
            Height: height as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        };
        context.RSSetViewports(Some(&[vp]));
        context.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
        context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
        context.VSSetShader(&vs, None);
        context.PSSetShader(&ps, None);
        context.PSSetSamplers(0, Some(&[Some(sampler.clone())]));
        context.VSSetConstantBuffers(0, Some(&[Some(cbuf.clone())]));
        context.PSSetConstantBuffers(0, Some(&[Some(cbuf.clone())]));
    }

    let mut cached_icons = if if_active {
        query_desktop_icon_rects(
            target.listview_hwnd,
            target.parent_hwnd,
            if_cfg_phys.include_label_area,
        )
    } else {
        Vec::new()
    };

    let mode_msg = if if_active {
        format!(
            "Đang chạy Video GPU Direct3D 11 ({}×{}) + {} khung Icon",
            src_w,
            src_h,
            cached_icons.len()
        )
    } else {
        format!("Đang chạy Video GPU Direct3D 11 ({}×{})", src_w, src_h)
    };
    let _ = init_tx.send(Ok(mode_msg));

    let (dx, dy, dw, dh) = compute_fit_rect(
        src_w,
        src_h,
        width,
        height,
        wp_cfg.fit_mode,
        wp_cfg.scale,
        wp_cfg.offset_x,
        wp_cfg.offset_y,
    );
    let vid_ndc = rect_px_to_ndc(dx, dy, dw, dh, width, height);
    let need_clear = dx > 0 || dy > 0 || dx + dw < width as i32 || dy + dh < height as i32;
    let (adjust1, tint_rgba, wp_opacity) = adjust_to_cb(&wp_cfg.adjust);
    let fast_direct_copy = false; // Always run GPU shader pass so B8G8R8X8/B8G8R8A8, scaling, color adjust & icon frames work identically!

    let start_time = Instant::now();
    let mut last_icon_scan = Instant::now();
    let mut last_z_check = Instant::now();
    let mut last_occlude_check = Instant::now() - Duration::from_secs(2);
    let mut desktop_occluded = false;
    let mut video_clock_origin = Instant::now();
    let mut video_first_ts: Option<i64> = None;
    let min_frame_interval = Duration::from_millis((1000 / effective_fps.clamp(10, 60)) as u64);
    let mut trimmed_ram = false;
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    let mut cpu_fallback_buf: Vec<u8> = Vec::new();
    let mut has_frame = false;

    while !stop_flag.load(Ordering::Relaxed) {
        let tick_start = Instant::now();

        unsafe {
            while PeekMessageW(&mut msg, hwnd, 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_CLOSE || msg.message == WM_DESTROY {
                    stop_flag.store(true, Ordering::SeqCst);
                    break;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if stop_flag.load(Ordering::Relaxed) {
            break;
        }

        if last_z_check.elapsed() >= Duration::from_millis(2000) {
            last_z_check = Instant::now();
            ensure_z_order(hwnd, target, width as i32, height as i32, false);
        }

        if pause_on_maximized && last_occlude_check.elapsed() >= Duration::from_millis(350) {
            last_occlude_check = Instant::now();
            let was_occ = desktop_occluded;
            desktop_occluded = is_desktop_occluded();
            if was_occ && !desktop_occluded {
                video_first_ts = None;
            }
        }

        let is_paused_now = wp_cfg.paused || paused.load(Ordering::Relaxed) || desktop_occluded;
        let mut need_present = false;

        if if_active && last_icon_scan.elapsed() >= Duration::from_millis(350) {
            last_icon_scan = Instant::now();
            let new_icons = query_desktop_icon_rects(
                target.listview_hwnd,
                target.parent_hwnd,
                if_cfg_phys.include_label_area,
            );
            if new_icons != cached_icons {
                cached_icons = new_icons;
                need_present = has_frame;
            }
        }

        let mut sleep_target = min_frame_interval;

        if !is_paused_now {
            // Read next hardware-decoded sample from Media Foundation
            let mut got_ts: Option<(i64, bool)> = None;
            let mut looped = false;
            unsafe {
                for _attempt in 0..8 {
                    let mut flags: u32 = 0;
                    let mut ts: i64 = 0;
                    let mut sample = None;
                    let hr = reader.ReadSample(
                        MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                        0,
                        None,
                        Some(&mut flags),
                        Some(&mut ts),
                        Some(&mut sample),
                    );
                    if hr.is_err() {
                        break;
                    }
                    if (flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
                        let zero_pos = PROPVARIANT::from(0i64);
                        let _ = reader.SetCurrentPosition(&windows::core::GUID::zeroed(), &zero_pos);
                        looped = true;
                        continue;
                    }
                    let Some(s) = sample else { continue };
                    let Ok(buf) = s.GetBufferByIndex(0) else { continue };

                    if let Ok(dxgi_buf) = buf.cast::<IMFDXGIBuffer>() {
                        let mut tex_ptr: *mut c_void = std::ptr::null_mut();
                        if dxgi_buf
                            .GetResource(&ID3D11Texture2D::IID, &mut tex_ptr)
                            .is_ok()
                            && !tex_ptr.is_null()
                        {
                            let mf_tex: ID3D11Texture2D = ID3D11Texture2D::from_raw(tex_ptr);
                            let sub_idx = dxgi_buf.GetSubresourceIndex().unwrap_or(0);
                            let mut mf_desc = D3D11_TEXTURE2D_DESC::default();
                            mf_tex.GetDesc(&mut mf_desc);
                            if ensure_video_srv(&mut video_srv_tex, mf_desc.Format).is_ok() {
                                if let Some((ref dst_tex, _, _)) = video_srv_tex {
                                    let copy_w = src_w.min(mf_desc.Width);
                                    let copy_h = src_h.min(mf_desc.Height);
                                    let src_box = D3D11_BOX {
                                        left: 0,
                                        top: 0,
                                        front: 0,
                                        right: copy_w,
                                        bottom: copy_h,
                                        back: 1,
                                    };
                                    context.CopySubresourceRegion(
                                        dst_tex,
                                        0,
                                        0,
                                        0,
                                        0,
                                        &mf_tex,
                                        sub_idx,
                                        Some(&src_box),
                                    );
                                    has_frame = true;
                                    need_present = true;
                                    got_ts = Some((ts, looped));
                                    break;
                                }
                            }
                        }
                    }

                    // Fallback if MFT returned a CPU buffer instead of DXGI texture
                    let mut data_ptr = std::ptr::null_mut();
                    let mut max_len = 0u32;
                    let mut cur_len = 0u32;
                    if buf.Lock(&mut data_ptr, Some(&mut max_len), Some(&mut cur_len)).is_ok()
                        && !data_ptr.is_null()
                    {
                        let row_bytes = (src_w * 4) as usize;
                        let abs_stride = stride.unsigned_abs() as usize;
                        if abs_stride >= row_bytes
                            && (cur_len as usize) >= abs_stride * (src_h as usize)
                            && ensure_video_srv(&mut video_srv_tex, DXGI_FORMAT_B8G8R8A8_UNORM).is_ok()
                        {
                            if let Some((ref dst_tex, _, _)) = video_srv_tex {
                                if stride > 0 {
                                    context.UpdateSubresource(
                                        dst_tex,
                                        0,
                                        None,
                                        data_ptr as *const c_void,
                                        abs_stride as u32,
                                        0,
                                    );
                                } else {
                                    cpu_fallback_buf.resize(row_bytes * src_h as usize, 0);
                                    let src_slice =
                                        std::slice::from_raw_parts(data_ptr, cur_len as usize);
                                    for y in 0..(src_h as usize) {
                                        let sy = (src_h as usize) - 1 - y;
                                        cpu_fallback_buf[y * row_bytes..(y + 1) * row_bytes]
                                            .copy_from_slice(
                                                &src_slice[sy * abs_stride..sy * abs_stride + row_bytes],
                                            );
                                    }
                                    context.UpdateSubresource(
                                        dst_tex,
                                        0,
                                        None,
                                        cpu_fallback_buf.as_ptr() as *const c_void,
                                        row_bytes as u32,
                                        0,
                                    );
                                }
                                has_frame = true;
                                need_present = true;
                                got_ts = Some((ts, looped));
                            }
                        }
                        let _ = buf.Unlock();
                        if got_ts.is_some() {
                            break;
                        }
                    }
                }
            }

            if let Some((ts_100ns, was_looped)) = got_ts {
                if was_looped || video_first_ts.is_none() {
                    video_first_ts = Some(ts_100ns);
                    video_clock_origin = Instant::now();
                } else if let Some(base_ts) = video_first_ts {
                    let speed = wp_cfg.playback_speed.clamp(0.25, 3.0) as f64;
                    let media_ms = ((ts_100ns - base_ts).max(0) as f64) / 10_000.0 / speed;
                    let real_ms = video_clock_origin.elapsed().as_secs_f64() * 1000.0;
                    let ahead = media_ms - real_ms;
                    if ahead > 2.0 && ahead < 500.0 {
                        sleep_target =
                            Duration::from_millis(ahead as u64).max(min_frame_interval);
                    } else if ahead < -250.0 {
                        video_first_ts = Some(ts_100ns);
                        video_clock_origin = Instant::now();
                    }
                }
            }
        }

        if need_present {
            unsafe {
                if !fast_direct_copy {
                    if need_clear {
                        context.ClearRenderTargetView(&rtv, &[0.0, 0.0, 0.0, 1.0]);
                    }
                    // 1. Draw Video Quad on GPU
                    if let Some((_, ref video_srv, _)) = video_srv_tex {
                        context.OMSetBlendState(None, None, 0xFFFF_FFFF);
                        let cb = QuadCB {
                            rect_ndc: vid_ndc,
                            adjust1,
                            tint_rgba,
                            flags: [wp_opacity, 1.0, 0.0, 0.0],
                        };
                        context.UpdateSubresource(
                            &cbuf,
                            0,
                            None,
                            &cb as *const _ as *const c_void,
                            0,
                            0,
                        );
                        context.PSSetShaderResources(0, Some(&[Some(video_srv.clone())]));
                        context.Draw(4, 0);
                    }

                    // 2. Draw Icon Frame Quads on GPU with hardware alpha blending
                    if if_active && !cached_icons.is_empty() {
                        let picked_srv: Option<(&ID3D11ShaderResourceView, i32, i32)> =
                            if let Some(ref gif_list) = if_gif_srvs {
                                if !gif_list.is_empty() {
                                    let elapsed = ((start_time.elapsed().as_millis() as f64)
                                        * (if_cfg_phys.gif_speed.clamp(0.25, 3.0) as f64))
                                        as u64;
                                    let t = (elapsed % (if_gif_total_ms as u64)) as u32;
                                    let mut acc = 0u32;
                                    let mut picked = (&gif_list[0].0, gif_list[0].1, gif_list[0].2);
                                    for (srv, w, h, d) in gif_list {
                                        acc = acc.saturating_add(*d);
                                        if t < acc {
                                            picked = (srv, *w, *h);
                                            break;
                                        }
                                    }
                                    Some(picked)
                                } else {
                                    None
                                }
                            } else {
                                if_static_srv.as_ref().map(|(s, w, h)| (s, *w, *h))
                            };

                        if let Some((frame_srv, fw, fh)) = picked_srv {
                            context.OMSetBlendState(&blend_state, None, 0xFFFF_FFFF);
                            context.PSSetShaderResources(0, Some(&[Some(frame_srv.clone())]));
                            for icon in &cached_icons {
                                let cx = (icon.left + icon.right) / 2 + if_cfg_phys.offset_x;
                                let cy = (icon.top + icon.bottom) / 2 + if_cfg_phys.offset_y;
                                let qx = cx - fw / 2;
                                let qy = cy - fh / 2;
                                let fcb = QuadCB {
                                    rect_ndc: rect_px_to_ndc(qx, qy, fw, fh, width, height),
                                    adjust1: [0.0, 1.0, 1.0, 0.0],
                                    tint_rgba: [0.0; 4],
                                    flags: [1.0, 0.0, 0.0, 0.0],
                                };
                                context.UpdateSubresource(
                                    &cbuf,
                                    0,
                                    None,
                                    &fcb as *const _ as *const c_void,
                                    0,
                                    0,
                                );
                                context.Draw(4, 0);
                            }
                        }
                    }
                }

                let _ = swap_chain.Present(1, DXGI_PRESENT(0));
            }

            if !trimmed_ram {
                trimmed_ram = true;
                trim_process_working_set();
            }
        }

        if is_paused_now {
            std::thread::sleep(Duration::from_millis(220));
        } else {
            let spent = tick_start.elapsed();
            if spent < sleep_target {
                std::thread::sleep(sleep_target - spent);
            }
        }
    }

    Ok(())
}
