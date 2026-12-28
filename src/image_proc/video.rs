use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use image::RgbaImage;

use crate::image_proc::mf_video::{extract_thumbnail_mf, MfVideoReader};
use crate::theme::{ColorAdjust, FitMode};

const CREATE_NO_WINDOW: u32 = 0x08000000;

/// Attempt to locate ffmpeg.exe on Windows (optional fallback for .mkv/.webm).
pub fn find_ffmpeg(custom_path: Option<&str>) -> Option<PathBuf> {
    if let Some(p) = custom_path {
        let pb = PathBuf::from(p.trim());
        if pb.is_file() {
            return Some(pb);
        }
    }

    if let Ok(out) = Command::new("where")
        .arg("ffmpeg")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        if out.status.success() {
            let stdout = String::from_utf8_lossy(&out.stdout);
            if let Some(first) = stdout.lines().next() {
                let pb = PathBuf::from(first.trim());
                if pb.is_file() {
                    return Some(pb);
                }
            }
        }
    }

    let candidates = [
        r"C:\FFmpeg\bin\ffmpeg.exe",
        r"C:\ffmpeg\bin\ffmpeg.exe",
        r"C:\Program Files\FFmpeg\bin\ffmpeg.exe",
        r"C:\Program Files\ffmpeg\bin\ffmpeg.exe",
    ];
    for c in candidates {
        let pb = PathBuf::from(c);
        if pb.is_file() {
            return Some(pb);
        }
    }

    if let Ok(entries) = std::fs::read_dir(r"C:\FFmpeg") {
        for e in entries.flatten() {
            let candidate = e.path().join("bin").join("ffmpeg.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    None
}

struct FfmpegStream {
    child: Child,
    width: u32,
    height: u32,
}

impl FfmpegStream {
    fn spawn(
        ffmpeg_path: &Path,
        video_path: &Path,
        width: u32,
        height: u32,
        fps: u32,
        fit: FitMode,
        scale: f32,
        adjust: &ColorAdjust,
        speed: f32,
    ) -> Result<Self, String> {
        let w = width.max(2) & !1;
        let h = height.max(2) & !1;
        let fps = fps.clamp(5, 60);
        let speed = speed.clamp(0.25, 3.0);

        let mut filters: Vec<String> = Vec::new();
        filters.push(format!("fps={}", fps));

        if (speed - 1.0).abs() > 0.02 {
            filters.push(format!("setpts={}*PTS", 1.0 / speed));
        }

        let sw = ((w as f32 * scale.clamp(0.25, 3.0)).round() as u32).max(2) & !1;
        let sh = ((h as f32 * scale.clamp(0.25, 3.0)).round() as u32).max(2) & !1;

        match fit {
            FitMode::Fill => {
                filters.push(format!(
                    "scale={}:{}:force_original_aspect_ratio=increase,crop={}:{}",
                    sw.max(w),
                    sh.max(h),
                    w,
                    h
                ));
            }
            FitMode::Fit => {
                filters.push(format!(
                    "scale={}:{}:force_original_aspect_ratio=decrease,pad={}:{}:(ow-iw)/2:(oh-ih)/2:black",
                    w, h, w, h
                ));
            }
            FitMode::Stretch => {
                filters.push(format!("scale={}:{}", w, h));
            }
            FitMode::Center | FitMode::Tile => {
                filters.push(format!(
                    "scale={}:{}:force_original_aspect_ratio=decrease,pad={}:{}:(ow-iw)/2:(oh-ih)/2:black",
                    sw.min(w),
                    sh.min(h),
                    w,
                    h
                ));
            }
        }

        if adjust.brightness.abs() > 0.01
            || adjust.contrast.abs() > 0.01
            || adjust.saturation.abs() > 0.01
        {
            let br = adjust.brightness.clamp(-1.0, 1.0);
            let ct = (1.0 + adjust.contrast).clamp(0.1, 3.0);
            let sat = (1.0 + adjust.saturation).clamp(0.0, 3.0);
            filters.push(format!(
                "eq=brightness={:.3}:contrast={:.3}:saturation={:.3}",
                br, ct, sat
            ));
        }

        if adjust.hue_shift.abs() > 0.5 {
            filters.push(format!("hue=h={:.1}", adjust.hue_shift));
        }

        let vf = filters.join(",");

        let child = Command::new(ffmpeg_path)
            .args([
                "-loglevel",
                "error",
                "-stream_loop",
                "-1",
                "-i",
                &video_path.to_string_lossy(),
                "-an",
                "-vf",
                &vf,
                "-pix_fmt",
                "bgra",
                "-f",
                "rawvideo",
                "pipe:1",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Không thể khởi chạy FFmpeg: {}", e))?;

        Ok(Self {
            child,
            width: w,
            height: h,
        })
    }

    fn read_next_bgra_into(&mut self, dst_bgra: &mut [u8]) -> Option<(i64, bool)> {
        let need = (self.width * self.height * 4) as usize;
        if dst_bgra.len() < need {
            return None;
        }
        let stdout = self.child.stdout.as_mut()?;
        stdout.read_exact(&mut dst_bgra[..need]).ok()?;
        Some((0, false))
    }
}

impl Drop for FfmpegStream {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

enum VideoBackend {
    MediaFoundation(MfVideoReader),
    Ffmpeg(FfmpegStream),
}

/// Zero-allocation BGRA Video Stream:
/// 1) Primary: Native Windows 11 Media Foundation (GPU hardware decoding, direct BGRA memcpy).
/// 2) Fallback: FFmpeg piped directly in BGRA for MKV/WebM.
pub struct VideoFrameStream(VideoBackend);

impl VideoFrameStream {
    pub fn open_auto(
        ffmpeg_custom: Option<&Path>,
        video_path: &Path,
        target_w: u32,
        target_h: u32,
        max_height: Option<u32>,
        fps: u32,
        fit: FitMode,
        scale: f32,
        adjust: &ColorAdjust,
        speed: f32,
    ) -> Result<Self, String> {
        match MfVideoReader::open(video_path, max_height) {
            Ok(mf) => Ok(VideoFrameStream(VideoBackend::MediaFoundation(mf))),
            Err(mf_err) => {
                if let Some(ff) = ffmpeg_custom {
                    let (fw, fh) = if let Some(mh) = max_height {
                        if target_h > mh {
                            let nh = (mh & !1).max(240);
                            let nw = (((target_w as f64 * nh as f64 / target_h as f64).round()
                                as u32)
                                & !1)
                                .max(320);
                            (nw, nh)
                        } else {
                            (target_w, target_h)
                        }
                    } else {
                        (target_w, target_h)
                    };
                    if let Ok(fs) = FfmpegStream::spawn(
                        ff,
                        video_path,
                        fw,
                        fh,
                        fps,
                        fit,
                        scale,
                        adjust,
                        speed,
                    ) {
                        return Ok(VideoFrameStream(VideoBackend::Ffmpeg(fs)));
                    }
                }
                Err(format!(
                    "Không mở được video ({}). Hãy dùng định dạng MP4 (H.264) hoặc cài FFmpeg cho MKV/WebM.",
                    mf_err
                ))
            }
        }
    }

    pub fn dimensions(&self) -> (u32, u32) {
        match &self.0 {
            VideoBackend::MediaFoundation(mf) => (mf.src_w, mf.src_h),
            VideoBackend::Ffmpeg(ff) => (ff.width, ff.height),
        }
    }

    pub fn is_media_foundation(&self) -> bool {
        matches!(self.0, VideoBackend::MediaFoundation(_))
    }

    /// Decode directly into caller's BGRA DIB buffer (zero heap allocation!).
    /// Returns `Some((timestamp_100ns, looped))`.
    pub fn read_next_bgra_into(&mut self, dst_bgra: &mut [u8]) -> Option<(i64, bool)> {
        match &mut self.0 {
            VideoBackend::MediaFoundation(mf) => mf.read_next_bgra_into(dst_bgra),
            VideoBackend::Ffmpeg(ff) => ff.read_next_bgra_into(dst_bgra),
        }
    }
}

/// Extract a single preview thumbnail frame from a video file.
pub fn extract_video_thumbnail_auto(
    ffmpeg_custom: Option<&str>,
    video_path: &Path,
    width: u32,
    height: u32,
) -> Result<RgbaImage, String> {
    if let Ok(img) = extract_thumbnail_mf(video_path, width, height) {
        return Ok(img);
    }

    let ff = find_ffmpeg(ffmpeg_custom).ok_or_else(|| {
        "Không đọc được ảnh xem trước từ định dạng video này (nên dùng MP4 H.264)".to_string()
    })?;
    let w = width.max(2) & !1;
    let h = height.max(2) & !1;
    let out = Command::new(&ff)
        .args([
            "-loglevel",
            "error",
            "-ss",
            "00:00:01",
            "-i",
            &video_path.to_string_lossy(),
            "-vframes",
            "1",
            "-vf",
            &format!(
                "scale={}:{}:force_original_aspect_ratio=increase,crop={}:{}",
                w, h, w, h
            ),
            "-pix_fmt",
            "rgba",
            "-f",
            "rawvideo",
            "pipe:1",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Lỗi FFmpeg: {}", e))?;

    let expected = (w * h * 4) as usize;
    if out.stdout.len() < expected {
        return Err("Không trích xuất được khung hình preview từ video".to_string());
    }
    RgbaImage::from_raw(w, h, out.stdout[..expected].to_vec())
        .ok_or_else(|| "Dữ liệu khung hình video không hợp lệ".to_string())
}
