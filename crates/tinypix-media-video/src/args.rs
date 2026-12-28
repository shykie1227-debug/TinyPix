//! Pure, side-effect-free translation of the 12 C# video/GIF handlers into FFmpeg
//! argument plans. No engine is started here: every plan is unit-testable and can
//! be compared directly against `src/TinyPix.Media/Video/*Handler.cs`.
//!
//! C# error codes are preserved in `TinyPixError::Validation("code: message")`
//! so IPC error mapping stays compatible with the frozen oracle.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use serde_json::Value;
use tinypix_core::{Result, TinyPixError};

use crate::{lgpl, naming, params};

const GIF_MAX_DURATION_SECS: f64 = 30.0;
const GIF_DEFAULT_FPS: i32 = 12;
const GIF_DEFAULT_WIDTH: i32 = 640;
const GIF_DEFAULT_LOOP: i32 = 0;

#[derive(Debug, Clone, PartialEq)]
pub struct EncodeJob {
    pub output: PathBuf,
    pub args: Vec<String>,
    /// Only set for frames where FFmpeg reports `time=` progress (GIF pass 2).
    pub duration_secs: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolPlan {
    pub jobs: Vec<EncodeJob>,
    pub progress_message: &'static str,
}

fn invalid(code: &str, message: impl Into<String>) -> TinyPixError {
    TinyPixError::Validation(format!("{code}: {}", message.into()))
}

fn require_inputs(inputs: &[PathBuf]) -> Result<()> {
    if inputs.is_empty() {
        return Err(invalid("video.input.empty", "至少需要一个输入文件。"));
    }
    for input in inputs {
        if !input.is_file() {
            return Err(invalid(
                "video.input.missing",
                format!("输入文件不存在：{}", input.display()),
            ));
        }
    }
    Ok(())
}

fn require_format(params: &Value) -> Result<String> {
    let format = params::scalar(params, "format")
        .ok_or_else(|| invalid("video.format.unsupported", "未指定受支持的输出格式。"))?;
    if !naming::is_supported_format(Some(&format)) {
        return Err(invalid(
            "video.format.unsupported",
            "未指定受支持的输出格式。",
        ));
    }
    Ok(format.to_ascii_lowercase())
}

fn require_quality(params: &Value) -> Result<Option<i32>> {
    match params::scalar(params, "quality") {
        None => Ok(None),
        Some(raw) => match raw.trim().parse::<i32>() {
            Ok(quality) if (0..=100).contains(&quality) => Ok(Some(quality)),
            _ => Err(invalid(
                "video.quality.out-of-range",
                "质量参数必须在 0–100 之间。",
            )),
        },
    }
}

pub fn validate(tool_id: &str, inputs: &[PathBuf], params: &Value) -> Result<()> {
    match tool_id {
        "video.convert" | "video.compress" | "video.gif" => {
            require_format(params)?;
            require_quality(params)?;
            require_inputs(inputs)?;
            if tool_id == "video.gif" {
                let format = params::scalar(params, "format").unwrap_or_default();
                if !format.eq_ignore_ascii_case("gif") {
                    return Err(invalid("video.gif.format", "GIF 制作仅支持 gif 输出格式。"));
                }
                let start = params::parse_f64(params, "startSecs", 0.0);
                let end = params::parse_f64(params, "endSecs", 0.0);
                if end <= start {
                    return Err(invalid("video.gif.range", "结束时间必须大于开始时间。"));
                }
                let duration = end - start;
                if duration <= 0.0 || duration > GIF_MAX_DURATION_SECS {
                    return Err(invalid(
                        "video.gif.duration",
                        format!("GIF 时长必须在 0–{GIF_MAX_DURATION_SECS} 秒之间。"),
                    ));
                }
            }
        }
        "video.trim" => {
            require_inputs(inputs)?;
            let start = params::parse_f64(params, "startSecs", 0.0);
            let end = params::parse_f64(params, "endSecs", 0.0);
            if end - start < 0.1 {
                return Err(invalid("video.trim.too-short", "剪辑区间需至少 0.1 秒。"));
            }
        }
        "video.speed-volume" => {
            require_inputs(inputs)?;
            let speed = params::parse_f64(params, "speed", 1.0);
            let volume = params::parse_i32(params, "volume", 100);
            if !(0.25..=4.0).contains(&speed) {
                return Err(invalid(
                    "video.speed-volume.speed-out-of-range",
                    "速度必须在 0.25–4.00 之间。",
                ));
            }
            if !(0..=200).contains(&volume) {
                return Err(invalid(
                    "video.speed-volume.volume-out-of-range",
                    "音量必须在 0–200% 之间。",
                ));
            }
        }
        "video.merge" => {
            require_inputs(inputs)?;
            if inputs.len() < 2 {
                return Err(invalid("video.merge.too-few", "合并至少需要 2 个输入。"));
            }
        }
        "video.split" => {
            require_inputs(inputs)?;
            if parse_points(params).is_empty() {
                return Err(invalid(
                    "video.split.no-points",
                    "请提供至少一个分割点（秒，逗号分隔）。",
                ));
            }
        }
        "video.audio" => {
            require_inputs(inputs)?;
            if is_mode(params, "replace") && inputs.len() < 2 {
                return Err(invalid(
                    "video.audio.replace.needs-audio",
                    "替换音频需要提供视频与音频两个输入。",
                ));
            }
        }
        "video.overlay" => {
            require_inputs(inputs)?;
            if inputs.len() < 2 {
                return Err(invalid(
                    "video.overlay.needs-overlay",
                    "水印/字幕需要提供视频与叠加文件两个输入。",
                ));
            }
        }
        "video.geometry" | "video.frames" | "video.metadata" => require_inputs(inputs)?,
        _ => return Err(TinyPixError::UnsupportedTool(tool_id.to_string())),
    }
    Ok(())
}

/// Build the complete FFmpeg plan for a tool. Validation runs first.
pub fn build_plan(
    tool_id: &str,
    inputs: &[PathBuf],
    output_dir: &Path,
    params: &Value,
) -> Result<ToolPlan> {
    validate(tool_id, inputs, params)?;
    let jobs = match tool_id {
        "video.convert" => convert_jobs(&inputs[0], output_dir, params),
        "video.compress" => compress_jobs(&inputs[0], output_dir, params),
        "video.gif" => gif_jobs(&inputs[0], output_dir, params),
        "video.trim" => trim_jobs(&inputs[0], output_dir, params),
        "video.split" => split_jobs(&inputs[0], output_dir, params),
        "video.merge" => merge_jobs(inputs, output_dir),
        "video.geometry" => geometry_jobs(&inputs[0], output_dir, params),
        "video.speed-volume" => speed_volume_jobs(&inputs[0], output_dir, params),
        "video.audio" => audio_jobs(inputs, output_dir, params),
        "video.overlay" => overlay_jobs(inputs, output_dir, params),
        "video.frames" => frames_jobs(&inputs[0], output_dir, params),
        "video.metadata" => metadata_jobs(&inputs[0], output_dir, params),
        _ => return Err(TinyPixError::UnsupportedTool(tool_id.to_string())),
    };
    Ok(ToolPlan {
        jobs,
        progress_message: if tool_id == "video.gif" {
            "正在生成 GIF"
        } else {
            "正在处理媒体"
        },
    })
}

fn output_args_by_ext(
    args: &mut Vec<String>,
    input: &Path,
    suffix: &str,
    extension: &str,
    out_dir: &Path,
) -> PathBuf {
    let output = naming::build_output_path_by_extension(input, suffix, extension, out_dir);
    args.push(output.to_string_lossy().to_string());
    output
}

fn convert_base_args(input: &Path, output: &Path, format: &str, quality: i32) -> Vec<String> {
    let mut args = vec![
        "-y".to_string(),
        "-i".to_string(),
        input.to_string_lossy().to_string(),
    ];
    if matches!(format, "mp3" | "wav" | "aac" | "flac") {
        args.push("-vn".to_string());
        args.extend(lgpl::audio_codec_args(format));
    } else {
        args.extend(lgpl::encoder_args(lgpl::for_container(format), quality));
        args.extend(lgpl::audio_codec_args(format));
    }
    args.push(output.to_string_lossy().to_string());
    args
}

fn convert_jobs(input: &Path, out_dir: &Path, params: &Value) -> Vec<EncodeJob> {
    let format = require_format(params).expect("validated");
    let quality = require_quality(params)
        .expect("validated")
        .unwrap_or(lgpl::DEFAULT_QUALITY);
    let output = naming::build_output_path(input, "_转换", &format, out_dir);
    vec![EncodeJob {
        args: convert_base_args(input, &output, &format, quality),
        output,
        duration_secs: None,
    }]
}

fn compress_jobs(input: &Path, out_dir: &Path, params: &Value) -> Vec<EncodeJob> {
    let format = require_format(params).expect("validated");
    let quality = require_quality(params)
        .expect("validated")
        .unwrap_or(lgpl::DEFAULT_QUALITY);
    let output = naming::build_output_path(input, "_压缩", &format, out_dir);
    let args = match params::scalar(params, "sourceBitrateKbps")
        .and_then(|raw| raw.trim().parse::<i32>().ok())
        .filter(|kbps| *kbps > 0)
    {
        Some(source_kbps) => {
            let target_kbps = ((source_kbps as f64 * 0.6).round() as i32).clamp(1000, 20_000);
            let mut args = vec![
                "-y".to_string(),
                "-i".to_string(),
                input.to_string_lossy().to_string(),
                "-c:v".to_string(),
                lgpl::H264.to_string(),
                "-b:v".to_string(),
                format!("{target_kbps}k"),
                "-maxrate".to_string(),
                format!("{target_kbps}k"),
                "-bufsize".to_string(),
                format!("{}k", target_kbps * 2),
            ];
            args.extend(lgpl::audio_codec_args(&format));
            args.push(output.to_string_lossy().to_string());
            args
        }
        None => convert_base_args(input, &output, &format, quality),
    };
    vec![EncodeJob {
        output,
        args,
        duration_secs: None,
    }]
}

fn gif_filter(params: &Value) -> String {
    let mut segments = Vec::new();
    let start = params::parse_f64(params, "startSecs", 0.0);
    let end = params::parse_f64(params, "endSecs", 0.0);
    if end > start {
        segments.push(format!("trim=start={start}:end={end},setpts=PTS-STARTPTS"));
    }
    let fps = params::parse_i32(params, "fps", GIF_DEFAULT_FPS);
    segments.push(format!("fps={fps}"));
    let width = params::parse_i32(params, "width", GIF_DEFAULT_WIDTH);
    if width > 0 {
        segments.push(format!("scale={width}:-2"));
    }
    segments.join(",")
}

fn gif_palette_colors(params: &Value) -> i32 {
    let quality = params::parse_i32(params, "quality", 80).clamp(0, 100);
    ((quality as f64 * 2.56).round() as i32).clamp(32, 256)
}

fn gif_palette_path(output: &Path) -> PathBuf {
    let parent = output.parent().unwrap_or_else(|| Path::new("."));
    let stem = output
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("output");
    parent.join(format!("{stem}_palette.png"))
}

fn gif_jobs(input: &Path, out_dir: &Path, params: &Value) -> Vec<EncodeJob> {
    let output = naming::build_output_path(input, "_GIF", "gif", out_dir);
    let palette_path = gif_palette_path(&output);
    let filter = gif_filter(params);
    let colors = gif_palette_colors(params);
    let fps = params::parse_i32(params, "fps", GIF_DEFAULT_FPS);
    let loop_count = params::parse_i32(params, "loopCount", GIF_DEFAULT_LOOP);

    let palette_args = vec![
        "-y".to_string(),
        "-i".to_string(),
        input.to_string_lossy().to_string(),
        "-vf".to_string(),
        format!("{filter},palettegen=max_colors={colors}:stats_mode=diff"),
        palette_path.to_string_lossy().to_string(),
    ];
    let gif_args = vec![
        "-y".to_string(),
        "-i".to_string(),
        input.to_string_lossy().to_string(),
        "-i".to_string(),
        palette_path.to_string_lossy().to_string(),
        "-lavfi".to_string(),
        format!("{filter},paletteuse=dither=sierra2_4a"),
        "-loop".to_string(),
        loop_count.to_string(),
        "-r".to_string(),
        fps.to_string(),
        output.to_string_lossy().to_string(),
    ];
    let start = params::parse_f64(params, "startSecs", 0.0);
    let end = params::parse_f64(params, "endSecs", 0.0);
    let clip_seconds = (end > start).then_some(end - start);

    vec![
        EncodeJob {
            output: palette_path,
            args: palette_args,
            duration_secs: None,
        },
        EncodeJob {
            output,
            args: gif_args,
            duration_secs: clip_seconds,
        },
    ]
}

fn trim_jobs(input: &Path, out_dir: &Path, params: &Value) -> Vec<EncodeJob> {
    let start = params::parse_f64(params, "startSecs", 0.0);
    let end = params::parse_f64(params, "endSecs", 0.0);
    let precise = params::flag(params, "precise");
    let extension = if precise {
        "mp4".to_string()
    } else {
        naming::original_extension(input)
    };
    let mut args = vec!["-y".to_string()];
    if !precise {
        args.push("-ss".to_string());
        args.push(start.to_string());
    }
    args.push("-i".to_string());
    args.push(input.to_string_lossy().to_string());
    if !precise {
        args.push("-to".to_string());
        args.push(end.to_string());
        args.push("-c".to_string());
        args.push("copy".to_string());
    } else {
        args.push("-ss".to_string());
        args.push(start.to_string());
        args.push("-to".to_string());
        args.push(end.to_string());
        args.extend(lgpl::h264_arguments());
        args.push("-c:a".to_string());
        args.push("aac".to_string());
    }
    let output = output_args_by_ext(&mut args, input, "_剪辑", &extension, out_dir);
    vec![EncodeJob {
        output,
        args,
        duration_secs: None,
    }]
}

fn parse_points(params: &Value) -> Vec<f64> {
    let mut values: Vec<f64> = params::scalar(params, "points")
        .map(|text| {
            text.split(',')
                .filter_map(|part| part.trim().parse::<f64>().ok())
                .filter(|value| *value > 0.0)
                .collect()
        })
        .unwrap_or_default();
    values.sort_by(|a, b| a.total_cmp(b));
    let mut unique: Vec<f64> = Vec::new();
    for value in values {
        if !unique.contains(&value) {
            unique.push(value);
        }
    }
    unique
}

fn split_jobs(input: &Path, out_dir: &Path, params: &Value) -> Vec<EncodeJob> {
    let extension = naming::original_extension(input);
    let points = parse_points(params);
    let mut boundaries = vec![0.0];
    boundaries.extend(points);
    let mut jobs = Vec::new();
    for i in 0..boundaries.len() - 1 {
        jobs.push(build_segment(
            input,
            &extension,
            boundaries[i],
            Some(boundaries[i + 1]),
            i + 1,
            out_dir,
        ));
    }
    jobs.push(build_segment(
        input,
        &extension,
        boundaries[boundaries.len() - 1],
        None,
        boundaries.len(),
        out_dir,
    ));
    jobs
}

fn build_segment(
    input: &Path,
    extension: &str,
    start: f64,
    end: Option<f64>,
    index: usize,
    out_dir: &Path,
) -> EncodeJob {
    let suffix = format!("_片段_{index:03}");
    let mut args = vec![
        "-y".to_string(),
        "-ss".to_string(),
        start.to_string(),
        "-i".to_string(),
        input.to_string_lossy().to_string(),
    ];
    if let Some(end) = end {
        args.push("-to".to_string());
        args.push(end.to_string());
    }
    args.push("-c".to_string());
    args.push("copy".to_string());
    let output = output_args_by_ext(&mut args, input, &suffix, extension, out_dir);
    EncodeJob {
        output,
        args,
        duration_secs: None,
    }
}

fn merge_jobs(inputs: &[PathBuf], out_dir: &Path) -> Vec<EncodeJob> {
    let count = inputs.len();
    let first = &inputs[0];
    let mut args = vec!["-y".to_string()];
    for input in inputs {
        args.push("-i".to_string());
        args.push(input.to_string_lossy().to_string());
    }
    args.push("-filter_complex".to_string());
    args.push(format!("concat=n={count}:v=1:a=1[outv][outa]"));
    args.push("-map".to_string());
    args.push("[outv]".to_string());
    args.push("-map".to_string());
    args.push("[outa]".to_string());
    args.push("-vsync".to_string());
    args.push("vfr".to_string());
    args.push("-pix_fmt".to_string());
    args.push("yuv420p".to_string());
    args.push("-movflags".to_string());
    args.push("+faststart".to_string());
    let output = output_args_by_ext(&mut args, first, "_合并", "mp4", out_dir);
    vec![EncodeJob {
        output,
        args,
        duration_secs: None,
    }]
}

fn geometry_jobs(input: &Path, out_dir: &Path, params: &Value) -> Vec<EncodeJob> {
    let mut filters = Vec::new();
    let crop_w = params::parse_i32(params, "cropW", 0);
    let crop_h = params::parse_i32(params, "cropH", 0);
    let crop_x = params::parse_i32(params, "cropX", 0);
    let crop_y = params::parse_i32(params, "cropY", 0);
    if crop_w >= 16 && crop_h >= 16 {
        filters.push(format!("crop={crop_w}:{crop_h}:{crop_x}:{crop_y}"));
    }
    let scale_w = params::parse_i32(params, "scaleW", 0);
    if scale_w > 0 {
        filters.push(format!("scale={scale_w}:-2:flags=lanczos"));
    }
    match params::parse_i32(params, "rotate", 0) {
        90 => filters.push("transpose=1".to_string()),
        180 => filters.push("rotate=PI".to_string()),
        270 => filters.push("transpose=2".to_string()),
        _ => {}
    }
    if params::flag(params, "flipH") {
        filters.push("hflip".to_string());
    }
    if params::flag(params, "flipV") {
        filters.push("vflip".to_string());
    }

    let mut args = vec![
        "-y".to_string(),
        "-i".to_string(),
        input.to_string_lossy().to_string(),
    ];
    if !filters.is_empty() {
        args.push("-vf".to_string());
        args.push(filters.join(","));
    }
    args.extend(lgpl::h264_arguments());
    args.push("-c:a".to_string());
    args.push("aac".to_string());
    let output = output_args_by_ext(&mut args, input, "_画面调整", "mp4", out_dir);
    vec![EncodeJob {
        output,
        args,
        duration_secs: None,
    }]
}

pub fn atempo_chain(mut factor: f64) -> Vec<String> {
    factor = params::clamp_f64(factor, 0.25, 4.0);
    let mut steps = Vec::new();
    while factor > 2.0 + 1e-6 {
        steps.push("atempo=2.0".to_string());
        factor /= 2.0;
    }
    while factor < 0.5 - 1e-6 {
        steps.push("atempo=0.5".to_string());
        factor *= 2.0;
    }
    steps.push(format!("atempo={factor:.3}"));
    steps
}

fn speed_volume_jobs(input: &Path, out_dir: &Path, params: &Value) -> Vec<EncodeJob> {
    let speed = params::parse_f64(params, "speed", 1.0);
    let volume = params::parse_i32(params, "volume", 100);
    let speed_expr = format!("{speed:.3}");
    let mut audio_chain = atempo_chain(speed);
    audio_chain.push(format!("volume={:.3}", volume as f64 / 100.0));
    let filter = format!(
        "[0:v]setpts=PTS/{speed_expr}[v];[0:a]{}[a]",
        audio_chain.join(",")
    );
    let mut args = vec![
        "-y".to_string(),
        "-i".to_string(),
        input.to_string_lossy().to_string(),
        "-filter_complex".to_string(),
        filter,
        "-map".to_string(),
        "[v]".to_string(),
        "-map".to_string(),
        "[a]".to_string(),
    ];
    args.extend(lgpl::h264_arguments());
    args.push("-c:a".to_string());
    args.push("aac".to_string());
    let output = output_args_by_ext(&mut args, input, "_速度音量", "mp4", out_dir);
    vec![EncodeJob {
        output,
        args,
        duration_secs: None,
    }]
}

fn is_mode(params: &Value, expected: &str) -> bool {
    params::scalar(params, "mode")
        .map(|mode| mode.eq_ignore_ascii_case(expected))
        .unwrap_or(false)
}

fn audio_jobs(inputs: &[PathBuf], out_dir: &Path, params: &Value) -> Vec<EncodeJob> {
    let input = &inputs[0];
    if is_mode(params, "mute") {
        let mut args = vec![
            "-y".to_string(),
            "-i".to_string(),
            input.to_string_lossy().to_string(),
            "-an".to_string(),
            "-c:v".to_string(),
            "copy".to_string(),
        ];
        let output = output_args_by_ext(&mut args, input, "_静音", "mp4", out_dir);
        return vec![EncodeJob {
            output,
            args,
            duration_secs: None,
        }];
    }
    if is_mode(params, "replace") {
        let audio = &inputs[1];
        let mut args = vec![
            "-y".to_string(),
            "-i".to_string(),
            input.to_string_lossy().to_string(),
            "-i".to_string(),
            audio.to_string_lossy().to_string(),
            "-map".to_string(),
            "0:v:0".to_string(),
            "-map".to_string(),
            "1:a:0".to_string(),
            "-c:v".to_string(),
            "copy".to_string(),
            "-c:a".to_string(),
            "aac".to_string(),
            "-shortest".to_string(),
        ];
        let output = output_args_by_ext(&mut args, input, "_替换音频", "mp4", out_dir);
        return vec![EncodeJob {
            output,
            args,
            duration_secs: None,
        }];
    }
    let mut args = vec![
        "-y".to_string(),
        "-i".to_string(),
        input.to_string_lossy().to_string(),
        "-vn".to_string(),
        "-c:a".to_string(),
        "libmp3lame".to_string(),
        "-b:a".to_string(),
        "192k".to_string(),
    ];
    let output = output_args_by_ext(&mut args, input, "_音频", "mp3", out_dir);
    vec![EncodeJob {
        output,
        args,
        duration_secs: None,
    }]
}

fn overlay_jobs(inputs: &[PathBuf], out_dir: &Path, params: &Value) -> Vec<EncodeJob> {
    let video = &inputs[0];
    let overlay = &inputs[1];
    if is_mode(params, "subtitle") {
        let mut args = vec![
            "-y".to_string(),
            "-i".to_string(),
            video.to_string_lossy().to_string(),
            "-vf".to_string(),
            format!(
                "subtitles='{}'",
                overlay.to_string_lossy().replace('\\', "/")
            ),
        ];
        args.extend(lgpl::h264_arguments());
        args.push("-c:a".to_string());
        args.push("copy".to_string());
        let output = output_args_by_ext(&mut args, video, "_字幕", "mp4", out_dir);
        return vec![EncodeJob {
            output,
            args,
            duration_secs: None,
        }];
    }
    let mut args = vec![
        "-y".to_string(),
        "-i".to_string(),
        video.to_string_lossy().to_string(),
        "-i".to_string(),
        overlay.to_string_lossy().to_string(),
        "-filter_complex".to_string(),
        "[0][1]overlay=W-w-10:H-h-10[out]".to_string(),
        "-map".to_string(),
        "[out]".to_string(),
        "-map".to_string(),
        "0:a?".to_string(),
    ];
    args.extend(lgpl::h264_arguments());
    args.push("-c:a".to_string());
    args.push("aac".to_string());
    let output = output_args_by_ext(&mut args, video, "_水印", "mp4", out_dir);
    vec![EncodeJob {
        output,
        args,
        duration_secs: None,
    }]
}

fn single_frame_args(input: &Path, output: &Path, time: f64) -> Vec<String> {
    vec![
        "-y".to_string(),
        "-ss".to_string(),
        time.to_string(),
        "-i".to_string(),
        input.to_string_lossy().to_string(),
        "-frames:v".to_string(),
        "1".to_string(),
        "-q:v".to_string(),
        "2".to_string(),
        output.to_string_lossy().to_string(),
    ]
}

fn timestamp_stamp(seconds: f64) -> String {
    let total_ms = (seconds * 1000.0).round() as i64;
    let hh = total_ms / 3_600_000;
    let mm = (total_ms % 3_600_000) / 60_000;
    let ss = (total_ms % 60_000) / 1000;
    let ms = total_ms % 1000;
    format!("{hh:02}-{mm:02}-{ss:02}-{ms:03}")
}

fn frames_jobs(input: &Path, out_dir: &Path, params: &Value) -> Vec<EncodeJob> {
    if is_mode(params, "sequence") {
        let count = params::parse_i32(params, "count", 10).max(0);
        let interval = params::parse_f64(params, "intervalSecs", 1.0);
        let mut jobs = Vec::with_capacity(count as usize);
        for i in 1..=count {
            let time = i as f64 * interval;
            let suffix = format!("_帧_{i:03}");
            let output = naming::build_output_path_by_extension(input, &suffix, "png", out_dir);
            let args = single_frame_args(input, &output, time);
            jobs.push(EncodeJob {
                output,
                args,
                duration_secs: None,
            });
        }
        return jobs;
    }
    let at = params::parse_f64(params, "timeSecs", 0.0);
    let suffix = format!("_{}", timestamp_stamp(at));
    let output = naming::build_output_path_by_extension(input, &suffix, "png", out_dir);
    let args = single_frame_args(input, &output, at);
    vec![EncodeJob {
        output,
        args,
        duration_secs: None,
    }]
}

fn metadata_jobs(input: &Path, out_dir: &Path, params: &Value) -> Vec<EncodeJob> {
    if is_mode(params, "view") || params::scalar(params, "mode").is_none() {
        return Vec::new();
    }
    let mut args = vec![
        "-y".to_string(),
        "-i".to_string(),
        input.to_string_lossy().to_string(),
        "-map_metadata".to_string(),
        "-1".to_string(),
        "-c".to_string(),
        "copy".to_string(),
    ];
    let extension = naming::original_extension(input);
    let output = output_args_by_ext(&mut args, input, "_已清理", &extension, out_dir);
    vec![EncodeJob {
        output,
        args,
        duration_secs: None,
    }]
}

/// Guard used by tests and by the CI license gate: no forbidden encoder may enter
/// the plan for any tool.
pub fn assert_lgpl_plan(plan: &ToolPlan) -> Result<()> {
    let forbidden: HashSet<String> = ["x264", "x265", "fdk-aac"]
        .into_iter()
        .map(|name| format!("lib{name}"))
        .collect();
    for job in &plan.jobs {
        for arg in &job.args {
            if forbidden.contains(arg) {
                return Err(TinyPixError::Validation(format!(
                    "非 LGPL 编码器被拒绝: {arg}"
                )));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("clip.mp4"), b"fake").expect("input");
        std::fs::write(dir.path().join("audio.mp3"), b"fake").expect("audio");
        std::fs::write(dir.path().join("logo.png"), b"fake").expect("overlay");
        dir
    }

    #[test]
    fn all_12_tools_build_lgpl_plans() {
        let dir = fixture();
        let input = dir.path().join("clip.mp4");
        let audio = dir.path().join("audio.mp3");
        let logo = dir.path().join("logo.png");
        let cases: Vec<(&str, Vec<PathBuf>, Value)> = vec![
            (
                "video.convert",
                vec![input.clone()],
                serde_json::json!({"format":"mp4","quality":80}),
            ),
            (
                "video.compress",
                vec![input.clone()],
                serde_json::json!({"format":"mp4","sourceBitrateKbps":"5000"}),
            ),
            (
                "video.gif",
                vec![input.clone()],
                serde_json::json!({"format":"gif","startSecs":1,"endSecs":5,"quality":80}),
            ),
            (
                "video.trim",
                vec![input.clone()],
                serde_json::json!({"startSecs":1,"endSecs":4}),
            ),
            (
                "video.split",
                vec![input.clone()],
                serde_json::json!({"points":"2,4"}),
            ),
            (
                "video.merge",
                vec![input.clone(), input.clone()],
                serde_json::json!({}),
            ),
            (
                "video.geometry",
                vec![input.clone()],
                serde_json::json!({"cropW":640,"cropH":360,"rotate":90}),
            ),
            (
                "video.speed-volume",
                vec![input.clone()],
                serde_json::json!({"speed":3.0,"volume":120}),
            ),
            (
                "video.audio",
                vec![input.clone(), audio],
                serde_json::json!({"mode":"replace"}),
            ),
            (
                "video.overlay",
                vec![input.clone(), logo],
                serde_json::json!({"mode":"watermark"}),
            ),
            (
                "video.frames",
                vec![input.clone()],
                serde_json::json!({"mode":"single","timeSecs":2.5}),
            ),
            (
                "video.metadata",
                vec![input.clone()],
                serde_json::json!({"mode":"clean"}),
            ),
        ];
        assert_eq!(cases.len(), 12);
        for (tool_id, inputs, params) in cases {
            let plan = build_plan(tool_id, &inputs, dir.path(), &params)
                .unwrap_or_else(|err| panic!("{tool_id}: {err}"));
            assert_lgpl_plan(&plan).expect("LGPL");
            assert!(!plan.jobs.is_empty(), "{tool_id}");
            for job in &plan.jobs {
                assert_eq!(job.args[0], "-y", "{tool_id}");
                assert_eq!(
                    job.args.last().expect("non-empty args"),
                    &job.output.to_string_lossy().to_string(),
                    "{tool_id}"
                );
            }
        }
    }

    #[test]
    fn convert_and_compress_match_csharp_args() {
        let dir = fixture();
        let input = dir.path().join("clip.mp4");
        let convert = build_plan(
            "video.convert",
            std::slice::from_ref(&input),
            dir.path(),
            &serde_json::json!({"format":"mp4","quality":80}),
        )
        .expect("convert");
        assert_eq!(
            convert.jobs[0].args,
            vec![
                "-y",
                "-i",
                input.to_str().expect("utf8 path"),
                "-c:v",
                "libopenh264",
                "-b:v",
                "8300k",
                "-c:a",
                "aac",
                "-b:a",
                "160k",
                dir.path()
                    .join("clip_转换.mp4")
                    .to_str()
                    .expect("utf8 path"),
            ]
        );
        let compress = build_plan(
            "video.compress",
            std::slice::from_ref(&input),
            dir.path(),
            &serde_json::json!({"format":"mp4","sourceBitrateKbps":"5000"}),
        )
        .expect("compress");
        assert_eq!(
            compress.jobs[0].args,
            vec![
                "-y",
                "-i",
                input.to_str().expect("utf8 path"),
                "-c:v",
                "libopenh264",
                "-b:v",
                "3000k",
                "-maxrate",
                "3000k",
                "-bufsize",
                "6000k",
                "-c:a",
                "aac",
                "-b:a",
                "160k",
                dir.path()
                    .join("clip_压缩.mp4")
                    .to_str()
                    .expect("utf8 path"),
            ]
        );
    }

    #[test]
    fn gif_two_pass_pipeline_and_validation() {
        let dir = fixture();
        let input = dir.path().join("clip.mp4");
        let params = serde_json::json!({"format":"gif","startSecs":1,"endSecs":5,"quality":100,"fps":15,"width":480,"loopCount":0});
        let plan = build_plan(
            "video.gif",
            std::slice::from_ref(&input),
            dir.path(),
            &params,
        )
        .expect("gif");
        assert_eq!(plan.progress_message, "正在生成 GIF");
        assert_eq!(plan.jobs.len(), 2);
        assert_eq!(
            plan.jobs[0].args[4],
            "trim=start=1:end=5,setpts=PTS-STARTPTS,fps=15,scale=480:-2,palettegen=max_colors=256:stats_mode=diff"
        );
        assert_eq!(
            plan.jobs[1].args[6],
            "trim=start=1:end=5,setpts=PTS-STARTPTS,fps=15,scale=480:-2,paletteuse=dither=sierra2_4a"
        );
        assert_eq!(plan.jobs[1].duration_secs, Some(4.0));
        assert_eq!(plan.jobs[1].output, dir.path().join("clip_GIF.gif"));

        let too_long = serde_json::json!({"format":"gif","startSecs":0,"endSecs":31});
        let err =
            build_plan("video.gif", &[input], dir.path(), &too_long).expect_err("reject >30s");
        assert!(err.to_string().contains("video.gif.duration"), "{err}");
    }

    #[test]
    fn validation_preserves_csharp_error_codes() {
        let dir = fixture();
        let input = dir.path().join("clip.mp4");
        let cases = vec![
            (
                "video.convert",
                serde_json::json!({"format":"exe"}),
                "video.format.unsupported",
            ),
            (
                "video.convert",
                serde_json::json!({"format":"mp4","quality":150}),
                "video.quality.out-of-range",
            ),
            (
                "video.trim",
                serde_json::json!({"startSecs":5,"endSecs":5}),
                "video.trim.too-short",
            ),
            (
                "video.split",
                serde_json::json!({}),
                "video.split.no-points",
            ),
            ("video.merge", serde_json::json!({}), "video.merge.too-few"),
            (
                "video.speed-volume",
                serde_json::json!({"speed":5.0}),
                "video.speed-volume.speed-out-of-range",
            ),
            (
                "video.speed-volume",
                serde_json::json!({"volume":250}),
                "video.speed-volume.volume-out-of-range",
            ),
            (
                "video.audio",
                serde_json::json!({"mode":"replace"}),
                "video.audio.replace.needs-audio",
            ),
            (
                "video.overlay",
                serde_json::json!({}),
                "video.overlay.needs-overlay",
            ),
        ];
        for (tool_id, params, code) in cases {
            let err = validate(tool_id, std::slice::from_ref(&input), &params).expect_err(code);
            assert!(err.to_string().contains(code), "{tool_id}: {err}");
        }
    }

    #[test]
    fn split_points_are_sorted_deduped_and_produce_final_segment() {
        let dir = fixture();
        let input = dir.path().join("clip.mp4");
        let plan = build_plan(
            "video.split",
            std::slice::from_ref(&input),
            dir.path(),
            &serde_json::json!({"points":"4,2,2"}),
        )
        .expect("split");
        assert_eq!(plan.jobs.len(), 3);
        assert_eq!(plan.jobs[0].output, dir.path().join("clip_片段_001.mp4"));
        assert_eq!(plan.jobs[0].args[2], "0");
        assert_eq!(plan.jobs[0].args[6], "2");
        assert_eq!(plan.jobs[2].output, dir.path().join("clip_片段_003.mp4"));
        assert!(!plan.jobs[2].args.contains(&"-to".to_string()));
    }

    #[test]
    fn atempo_chain_covers_0_25_to_4_0() {
        assert_eq!(atempo_chain(4.0), ["atempo=2.0", "atempo=2.000"]);
        assert_eq!(atempo_chain(0.25), ["atempo=0.5", "atempo=0.500"]);
        assert_eq!(atempo_chain(1.0), ["atempo=1.000"]);
    }

    #[test]
    fn frames_timestamp_and_sequence_naming() {
        let dir = fixture();
        let input = dir.path().join("clip.mp4");
        let single = build_plan(
            "video.frames",
            std::slice::from_ref(&input),
            dir.path(),
            &serde_json::json!({"timeSecs":2.5}),
        )
        .expect("single");
        assert_eq!(
            single.jobs[0].output,
            dir.path().join("clip_00-00-02-500.png")
        );
        assert_eq!(single.jobs[0].args[2], "2.5");
        let seq = build_plan(
            "video.frames",
            &[input],
            dir.path(),
            &serde_json::json!({"mode":"sequence","count":2,"intervalSecs":1.5}),
        )
        .expect("sequence");
        assert_eq!(seq.jobs.len(), 2);
        assert_eq!(seq.jobs[1].output, dir.path().join("clip_帧_002.png"));
        assert_eq!(seq.jobs[1].args[2], "3");
    }

    #[test]
    fn metadata_view_emits_no_output_and_clean_strips_metadata() {
        let dir = fixture();
        let input = dir.path().join("clip.mp4");
        let view = build_plan(
            "video.metadata",
            std::slice::from_ref(&input),
            dir.path(),
            &serde_json::json!({"mode":"view"}),
        )
        .expect("view");
        assert!(view.jobs.is_empty());
        let clean = build_plan(
            "video.metadata",
            &[input],
            dir.path(),
            &serde_json::json!({"mode":"clean"}),
        )
        .expect("clean");
        assert_eq!(clean.jobs[0].output, dir.path().join("clip_已清理.mp4"));
        assert!(
            clean.jobs[0]
                .args
                .windows(2)
                .any(|w| w == ["-map_metadata", "-1"])
        );
    }
}
