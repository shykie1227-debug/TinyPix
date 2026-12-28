use std::{
    env, fs,
    path::{Path, PathBuf},
};

/// Stage build-time embedded FFmpeg bytes into OUT_DIR (same proven pattern as 3.5.1).
/// Missing engine in development builds writes an empty placeholder; release builds
/// populate `Engines/` via the controlled LGPL download gate before compiling.
fn stage(name: &str, output: &Path) {
    let source = PathBuf::from("Engines").join(name);
    let destination = output.join(name);
    if source.is_file() {
        fs::copy(&source, &destination).expect("failed to stage embedded media engine");
    } else {
        fs::write(&destination, []).expect("failed to create empty development engine asset");
    }
    println!("cargo:rerun-if-changed={}", source.display());
}

fn main() {
    let output = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR missing"));
    stage("ffmpeg.exe", &output);
    stage("ffprobe.exe", &output);
}
