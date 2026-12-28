use std::ffi::c_void;
use std::path::Path;

use image::RgbaImage;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

use crate::image_proc::fit_image_to_canvas;
use crate::theme::FitMode;
use crate::win32::to_wide;

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

#[repr(C)]
struct PropVariantI8 {
    vt: u16,
    w1: u16,
    w2: u16,
    w3: u16,
    val: i64,
    _pad: u64,
}

const VT_I8: u16 = 20;
const MF_VERSION: u32 = 0x0002_0070;
const MFSTARTUP_LITE: u32 = 1;
const MF_SOURCE_READER_FIRST_VIDEO_STREAM: u32 = 0xFFFF_FFFC;
const MF_SOURCE_READERF_ENDOFSTREAM: u32 = 0x0000_0002;
const COINIT_MULTITHREADED: u32 = 0x0;

const GUID_NULL: Guid = Guid {
    data1: 0,
    data2: 0,
    data3: 0,
    data4: [0; 8],
};

// Verified directly from Windows SDK mfapi.h / mfreadwrite.h
const MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING: Guid = Guid {
    data1: 0xfb394f3d,
    data2: 0xccf1,
    data3: 0x42ee,
    data4: [0xbb, 0xb3, 0xf9, 0xb8, 0x45, 0xd5, 0x68, 0x1d],
};
const MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS: Guid = Guid {
    data1: 0xa634a91c,
    data2: 0x822b,
    data3: 0x41b9,
    data4: [0xa4, 0x94, 0x4d, 0xe4, 0x64, 0x36, 0x12, 0xb0],
};
const MF_MT_MAJOR_TYPE: Guid = Guid {
    data1: 0x48eba18e,
    data2: 0xf8c9,
    data3: 0x4687,
    data4: [0xbf, 0x11, 0x0a, 0x74, 0xc9, 0xf9, 0x6a, 0x8f],
};
const MF_MT_SUBTYPE: Guid = Guid {
    data1: 0xf7e34c9a,
    data2: 0x42e8,
    data3: 0x4714,
    data4: [0xb7, 0x4b, 0xcb, 0x29, 0xd7, 0x2c, 0x35, 0xe5],
};
const MF_MT_FRAME_SIZE: Guid = Guid {
    data1: 0x1652c33d,
    data2: 0xd6b2,
    data3: 0x4012,
    data4: [0xb8, 0x34, 0x72, 0x03, 0x08, 0x49, 0xa3, 0x7d],
};
const MF_MT_DEFAULT_STRIDE: Guid = Guid {
    data1: 0x644b4e48,
    data2: 0x1e02,
    data3: 0x4516,
    data4: [0xb0, 0xeb, 0xc0, 0x1c, 0xa9, 0xd4, 0x9a, 0xc6],
};
const MF_MEDIA_TYPE_VIDEO: Guid = Guid {
    data1: 0x73646976,
    data2: 0x0000,
    data3: 0x0010,
    data4: [0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b, 0x71],
};
const MF_VIDEO_FORMAT_RGB32: Guid = Guid {
    data1: 0x00000016,
    data2: 0x0000,
    data3: 0x0010,
    data4: [0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b, 0x71],
};

type HRESULT = i32;
type CoInitExFn = unsafe extern "system" fn(*mut c_void, u32) -> HRESULT;
type MfStartupFn = unsafe extern "system" fn(u32, u32) -> HRESULT;
type MfShutdownFn = unsafe extern "system" fn() -> HRESULT;
type MfCreateAttributesFn = unsafe extern "system" fn(*mut *mut c_void, u32) -> HRESULT;
type MfCreateMediaTypeFn = unsafe extern "system" fn(*mut *mut c_void) -> HRESULT;
type MfCreateSourceReaderFromUrlFn =
    unsafe extern "system" fn(*const u16, *mut c_void, *mut *mut c_void) -> HRESULT;

struct MfApi {
    co_init_ex: CoInitExFn,
    mf_startup: MfStartupFn,
    mf_shutdown: MfShutdownFn,
    mf_create_attributes: MfCreateAttributesFn,
    mf_create_media_type: MfCreateMediaTypeFn,
    mf_create_reader_from_url: MfCreateSourceReaderFromUrlFn,
}

fn load_mf_api() -> Result<MfApi, String> {
    unsafe {
        let ole32 = LoadLibraryW(to_wide("ole32.dll").as_ptr());
        let mfplat = LoadLibraryW(to_wide("mfplat.dll").as_ptr());
        let mfreadwrite = LoadLibraryW(to_wide("mfreadwrite.dll").as_ptr());
        if ole32.is_null() || mfplat.is_null() || mfreadwrite.is_null() {
            return Err("Không thể nạp thư viện Windows Media Foundation".to_string());
        }

        let co_init_ex = GetProcAddress(ole32, b"CoInitializeEx\0".as_ptr())
            .ok_or("Thiếu CoInitializeEx")?;
        let mf_startup = GetProcAddress(mfplat, b"MFStartup\0".as_ptr())
            .ok_or("Thiếu MFStartup")?;
        let mf_shutdown = GetProcAddress(mfplat, b"MFShutdown\0".as_ptr())
            .ok_or("Thiếu MFShutdown")?;
        let mf_create_attributes = GetProcAddress(mfplat, b"MFCreateAttributes\0".as_ptr())
            .ok_or("Thiếu MFCreateAttributes")?;
        let mf_create_media_type = GetProcAddress(mfplat, b"MFCreateMediaType\0".as_ptr())
            .ok_or("Thiếu MFCreateMediaType")?;
        let mf_create_reader_from_url =
            GetProcAddress(mfreadwrite, b"MFCreateSourceReaderFromURL\0".as_ptr())
                .ok_or("Thiếu MFCreateSourceReaderFromURL")?;

        Ok(MfApi {
            co_init_ex: std::mem::transmute(co_init_ex),
            mf_startup: std::mem::transmute(mf_startup),
            mf_shutdown: std::mem::transmute(mf_shutdown),
            mf_create_attributes: std::mem::transmute(mf_create_attributes),
            mf_create_media_type: std::mem::transmute(mf_create_media_type),
            mf_create_reader_from_url: std::mem::transmute(mf_create_reader_from_url),
        })
    }
}

#[inline]
unsafe fn vtbl_slot(obj: *mut c_void, index: usize) -> *const c_void {
    let vtbl = *(obj as *const *const *const c_void);
    *vtbl.add(index)
}

#[inline]
unsafe fn com_release(obj: *mut c_void) {
    if !obj.is_null() {
        let f: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(vtbl_slot(obj, 2));
        f(obj);
    }
}

#[inline]
unsafe fn attr_set_uint32(obj: *mut c_void, key: &Guid, val: u32) -> HRESULT {
    let f: unsafe extern "system" fn(*mut c_void, *const Guid, u32) -> HRESULT =
        std::mem::transmute(vtbl_slot(obj, 21));
    f(obj, key, val)
}

#[inline]
unsafe fn attr_set_uint64(obj: *mut c_void, key: &Guid, val: u64) -> HRESULT {
    let f: unsafe extern "system" fn(*mut c_void, *const Guid, u64) -> HRESULT =
        std::mem::transmute(vtbl_slot(obj, 22));
    f(obj, key, val)
}

#[inline]
unsafe fn attr_set_guid(obj: *mut c_void, key: &Guid, val: &Guid) -> HRESULT {
    let f: unsafe extern "system" fn(*mut c_void, *const Guid, *const Guid) -> HRESULT =
        std::mem::transmute(vtbl_slot(obj, 24));
    f(obj, key, val)
}

#[inline]
unsafe fn attr_get_uint32(obj: *mut c_void, key: &Guid, out: &mut u32) -> HRESULT {
    let f: unsafe extern "system" fn(*mut c_void, *const Guid, *mut u32) -> HRESULT =
        std::mem::transmute(vtbl_slot(obj, 7));
    f(obj, key, out)
}

#[inline]
unsafe fn attr_get_uint64(obj: *mut c_void, key: &Guid, out: &mut u64) -> HRESULT {
    let f: unsafe extern "system" fn(*mut c_void, *const Guid, *mut u64) -> HRESULT =
        std::mem::transmute(vtbl_slot(obj, 8));
    f(obj, key, out)
}

#[inline]
unsafe fn reader_get_current_media_type(
    reader: *mut c_void,
    stream_idx: u32,
    out_type: &mut *mut c_void,
) -> HRESULT {
    let f: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HRESULT =
        std::mem::transmute(vtbl_slot(reader, 6));
    f(reader, stream_idx, out_type)
}

#[inline]
unsafe fn reader_set_current_media_type(
    reader: *mut c_void,
    stream_idx: u32,
    media_type: *mut c_void,
) -> HRESULT {
    let f: unsafe extern "system" fn(*mut c_void, u32, *mut u32, *mut c_void) -> HRESULT =
        std::mem::transmute(vtbl_slot(reader, 7));
    f(reader, stream_idx, std::ptr::null_mut(), media_type)
}

#[inline]
unsafe fn reader_set_current_position(
    reader: *mut c_void,
    time_format: &Guid,
    pos: &PropVariantI8,
) -> HRESULT {
    let f: unsafe extern "system" fn(*mut c_void, *const Guid, *const PropVariantI8) -> HRESULT =
        std::mem::transmute(vtbl_slot(reader, 8));
    f(reader, time_format, pos)
}

#[inline]
unsafe fn reader_read_sample(
    reader: *mut c_void,
    stream_idx: u32,
    control_flags: u32,
    actual_stream: &mut u32,
    stream_flags: &mut u32,
    timestamp: &mut i64,
    sample: &mut *mut c_void,
) -> HRESULT {
    let f: unsafe extern "system" fn(
        *mut c_void,
        u32,
        u32,
        *mut u32,
        *mut u32,
        *mut i64,
        *mut *mut c_void,
    ) -> HRESULT = std::mem::transmute(vtbl_slot(reader, 9));
    f(
        reader,
        stream_idx,
        control_flags,
        actual_stream,
        stream_flags,
        timestamp,
        sample,
    )
}

#[inline]
unsafe fn sample_convert_to_contiguous_buffer(
    sample: *mut c_void,
    out_buf: &mut *mut c_void,
) -> HRESULT {
    let f: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT =
        std::mem::transmute(vtbl_slot(sample, 41));
    f(sample, out_buf)
}

#[inline]
unsafe fn buffer_lock(
    buf: *mut c_void,
    data: &mut *mut u8,
    max_len: &mut u32,
    cur_len: &mut u32,
) -> HRESULT {
    let f: unsafe extern "system" fn(*mut c_void, *mut *mut u8, *mut u32, *mut u32) -> HRESULT =
        std::mem::transmute(vtbl_slot(buf, 3));
    f(buf, data, max_len, cur_len)
}

#[inline]
unsafe fn buffer_unlock(buf: *mut c_void) -> HRESULT {
    let f: unsafe extern "system" fn(*mut c_void) -> HRESULT =
        std::mem::transmute(vtbl_slot(buf, 4));
    f(buf)
}

/// Native Windows 11 Media Foundation video reader with GPU hardware transforms and zero-allocation direct BGRA output.
pub struct MfVideoReader {
    api: MfApi,
    reader: *mut c_void,
    pub src_w: u32,
    pub src_h: u32,
    stride: i32,
    mf_started: bool,
}

unsafe impl Send for MfVideoReader {}

impl MfVideoReader {
    pub fn open(video_path: &Path, max_height: Option<u32>) -> Result<Self, String> {
        let api = load_mf_api()?;
        unsafe {
            let _ = (api.co_init_ex)(std::ptr::null_mut(), COINIT_MULTITHREADED);
            let hr = (api.mf_startup)(MF_VERSION, MFSTARTUP_LITE);
            if hr < 0 {
                return Err(format!("MFStartup thất bại (0x{:08X})", hr as u32));
            }

            let mut attrs: *mut c_void = std::ptr::null_mut();
            let hr = (api.mf_create_attributes)(&mut attrs, 2);
            if hr < 0 || attrs.is_null() {
                (api.mf_shutdown)();
                return Err(format!("MFCreateAttributes thất bại (0x{:08X})", hr as u32));
            }
            let _ = attr_set_uint32(attrs, &MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1);
            let _ = attr_set_uint32(attrs, &MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1);

            let abs = std::fs::canonicalize(video_path).unwrap_or_else(|_| video_path.to_path_buf());
            let clean = abs.to_string_lossy().replace(r"\\?\", "");
            let wide_url = to_wide(&clean);

            let mut reader: *mut c_void = std::ptr::null_mut();
            let hr = (api.mf_create_reader_from_url)(wide_url.as_ptr(), attrs, &mut reader);
            com_release(attrs);
            if hr < 0 || reader.is_null() {
                (api.mf_shutdown)();
                return Err(format!(
                    "Windows Media Foundation không mở được định dạng video này (0x{:08X})",
                    hr as u32
                ));
            }

            // Read native dimensions first so we can request hardware downscaling for Eco 720p mode!
            let mut native_w = 0u32;
            let mut native_h = 0u32;
            {
                let mut cur_t: *mut c_void = std::ptr::null_mut();
                if reader_get_current_media_type(
                    reader,
                    MF_SOURCE_READER_FIRST_VIDEO_STREAM,
                    &mut cur_t,
                ) >= 0
                    && !cur_t.is_null()
                {
                    let mut packed = 0u64;
                    if attr_get_uint64(cur_t, &MF_MT_FRAME_SIZE, &mut packed) >= 0 {
                        native_w = (packed >> 32) as u32;
                        native_h = (packed & 0xFFFF_FFFF) as u32;
                    }
                    com_release(cur_t);
                }
            }

            let mut req_type: *mut c_void = std::ptr::null_mut();
            let hr = (api.mf_create_media_type)(&mut req_type);
            if hr < 0 || req_type.is_null() {
                com_release(reader);
                (api.mf_shutdown)();
                return Err("Không tạo được IMFMediaType".to_string());
            }
            let _ = attr_set_guid(req_type, &MF_MT_MAJOR_TYPE, &MF_MEDIA_TYPE_VIDEO);
            let _ = attr_set_guid(req_type, &MF_MT_SUBTYPE, &MF_VIDEO_FORMAT_RGB32);

            // If Eco/Balanced max_height < native_h, ask Media Foundation's video processor to downscale!
            let mut scaled_requested = false;
            if let Some(mh) = max_height {
                if native_h > mh && native_w > 0 {
                    let new_h = (mh & !1).max(240);
                    let new_w = (((native_w as f64 * new_h as f64 / native_h as f64).round() as u32)
                        & !1)
                        .max(320);
                    let packed = ((new_w as u64) << 32) | (new_h as u64);
                    let _ = attr_set_uint64(req_type, &MF_MT_FRAME_SIZE, packed);
                    scaled_requested = true;
                }
            }

            let mut hr = reader_set_current_media_type(
                reader,
                MF_SOURCE_READER_FIRST_VIDEO_STREAM,
                req_type,
            );
            com_release(req_type);

            // Fallback to native resolution if MFT declined scaled output
            if hr < 0 && scaled_requested {
                let mut fb_type: *mut c_void = std::ptr::null_mut();
                if (api.mf_create_media_type)(&mut fb_type) >= 0 && !fb_type.is_null() {
                    let _ = attr_set_guid(fb_type, &MF_MT_MAJOR_TYPE, &MF_MEDIA_TYPE_VIDEO);
                    let _ = attr_set_guid(fb_type, &MF_MT_SUBTYPE, &MF_VIDEO_FORMAT_RGB32);
                    hr = reader_set_current_media_type(
                        reader,
                        MF_SOURCE_READER_FIRST_VIDEO_STREAM,
                        fb_type,
                    );
                    com_release(fb_type);
                }
            }

            if hr < 0 {
                com_release(reader);
                (api.mf_shutdown)();
                return Err(format!(
                    "Media Foundation không thể giải mã luồng video sang RGB32 (0x{:08X})",
                    hr as u32
                ));
            }

            let mut actual_type: *mut c_void = std::ptr::null_mut();
            let hr = reader_get_current_media_type(
                reader,
                MF_SOURCE_READER_FIRST_VIDEO_STREAM,
                &mut actual_type,
            );
            if hr < 0 || actual_type.is_null() {
                com_release(reader);
                (api.mf_shutdown)();
                return Err("Không đọc được kích thước khung hình video".to_string());
            }

            let mut packed_size: u64 = 0;
            let hr = attr_get_uint64(actual_type, &MF_MT_FRAME_SIZE, &mut packed_size);
            let src_w = (packed_size >> 32) as u32;
            let src_h = (packed_size & 0xFFFF_FFFF) as u32;

            let mut raw_stride: u32 = 0;
            let stride_hr = attr_get_uint32(actual_type, &MF_MT_DEFAULT_STRIDE, &mut raw_stride);
            let stride = if stride_hr >= 0 && raw_stride != 0 {
                raw_stride as i32
            } else {
                (src_w * 4) as i32
            };
            com_release(actual_type);

            if hr < 0 || src_w == 0 || src_h == 0 {
                com_release(reader);
                (api.mf_shutdown)();
                return Err("Kích thước khung hình video không hợp lệ".to_string());
            }

            Ok(Self {
                api,
                reader,
                src_w,
                src_h,
                stride,
                mf_started: true,
            })
        }
    }

    /// Zero-allocation fast path: decode straight from Media Foundation's RGB32 (BGRA) buffer
    /// into caller's top-down BGRA DIB slice (`src_w * src_h * 4` bytes) via direct memcpy!
    /// Returns `Some((timestamp_100ns, looped))`.
    pub fn read_next_bgra_into(&mut self, dst_bgra: &mut [u8]) -> Option<(i64, bool)> {
        let w = self.src_w as usize;
        let h = self.src_h as usize;
        let row_bytes = w * 4;
        if dst_bgra.len() < row_bytes * h {
            return None;
        }

        let mut looped = false;
        unsafe {
            for _attempt in 0..8 {
                let mut actual_stream: u32 = 0;
                let mut flags: u32 = 0;
                let mut timestamp: i64 = 0;
                let mut sample: *mut c_void = std::ptr::null_mut();

                let hr = reader_read_sample(
                    self.reader,
                    MF_SOURCE_READER_FIRST_VIDEO_STREAM,
                    0,
                    &mut actual_stream,
                    &mut flags,
                    &mut timestamp,
                    &mut sample,
                );
                if hr < 0 {
                    return None;
                }

                if (flags & MF_SOURCE_READERF_ENDOFSTREAM) != 0 {
                    com_release(sample);
                    let zero = PropVariantI8 {
                        vt: VT_I8,
                        w1: 0,
                        w2: 0,
                        w3: 0,
                        val: 0,
                        _pad: 0,
                    };
                    let _ = reader_set_current_position(self.reader, &GUID_NULL, &zero);
                    looped = true;
                    continue;
                }

                if sample.is_null() {
                    continue;
                }

                let mut buf: *mut c_void = std::ptr::null_mut();
                let hr_b = sample_convert_to_contiguous_buffer(sample, &mut buf);
                com_release(sample);
                if hr_b < 0 || buf.is_null() {
                    continue;
                }

                let mut data_ptr: *mut u8 = std::ptr::null_mut();
                let mut max_len: u32 = 0;
                let mut cur_len: u32 = 0;
                let hr_l = buffer_lock(buf, &mut data_ptr, &mut max_len, &mut cur_len);
                if hr_l < 0 || data_ptr.is_null() {
                    com_release(buf);
                    continue;
                }

                let abs_stride = self.stride.unsigned_abs() as usize;
                let ok = abs_stride >= row_bytes && (cur_len as usize) >= abs_stride * h;
                if ok {
                    let src_slice = std::slice::from_raw_parts(data_ptr, cur_len as usize);
                    if self.stride > 0 && abs_stride == row_bytes {
                        // Single contiguous memcpy for the entire frame (< 0.3ms at 1080p!)
                        dst_bgra[..row_bytes * h].copy_from_slice(&src_slice[..row_bytes * h]);
                    } else {
                        let bottom_up = self.stride < 0;
                        for y in 0..h {
                            let src_y = if bottom_up { h - 1 - y } else { y };
                            let s0 = src_y * abs_stride;
                            let d0 = y * row_bytes;
                            dst_bgra[d0..d0 + row_bytes]
                                .copy_from_slice(&src_slice[s0..s0 + row_bytes]);
                        }
                    }
                }

                let _ = buffer_unlock(buf);
                com_release(buf);

                if ok {
                    return Some((timestamp, looped));
                }
            }
            None
        }
    }
}

impl Drop for MfVideoReader {
    fn drop(&mut self) {
        unsafe {
            com_release(self.reader);
            self.reader = std::ptr::null_mut();
            if self.mf_started {
                let _ = (self.api.mf_shutdown)();
                self.mf_started = false;
            }
        }
    }
}

/// Extract a quick preview thumbnail frame using native Windows Media Foundation.
pub fn extract_thumbnail_mf(video_path: &Path, width: u32, height: u32) -> Result<RgbaImage, String> {
    let mut reader = MfVideoReader::open(video_path, Some(360))?;
    let mut bgra = vec![0u8; (reader.src_w * reader.src_h * 4) as usize];
    let mut got = false;
    for _ in 0..4 {
        if reader.read_next_bgra_into(&mut bgra).is_some() {
            got = true;
        } else {
            break;
        }
    }
    if !got {
        return Err("Media Foundation không đọc được khung hình preview".to_string());
    }
    // Convert BGRA -> RGBA for egui preview thumbnail
    let mut i = 0;
    while i + 3 < bgra.len() {
        bgra.swap(i, i + 2);
        bgra[i + 3] = 255;
        i += 4;
    }
    let raw = RgbaImage::from_raw(reader.src_w, reader.src_h, bgra)
        .ok_or_else(|| "Dữ liệu preview không hợp lệ".to_string())?;
    Ok(fit_image_to_canvas(
        &raw,
        width,
        height,
        FitMode::Fill,
        1.0,
        0.0,
        0.0,
        [0, 0, 0, 255],
    ))
}
