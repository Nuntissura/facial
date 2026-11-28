//! WP-089 diagnostic: time the still-image Match unit on a real folder.
//!
//! The Match worker runs decode, detection, and the embedding of every
//! detected face of one image as one safe unit inside a two-thread tract
//! executor. This ignored test repeats exactly those steps, in the same
//! executor shape, on the top-level images of an explicit folder and writes
//! one CSV row per image, so a unit that would exceed the 2,000 ms limit can
//! be traced to its decode, detection, or embedding cost. It writes only the
//! CSV named by FACIAL_WP089_TIMING_OUT (default
//! `build-artifacts/wp089-unit-timing.csv`) and reads nothing else.

use super::*;
use std::time::Instant;

fn env_usize(key: &str, default: usize) -> usize {
    std::env::var(key)
        .ok()
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(default)
}

fn millis(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

fn csv_text(value: &str) -> String {
    value
        .chars()
        .map(|c| {
            if c == ',' || c == '\n' || c == '\r' {
                ';'
            } else {
                c
            }
        })
        .take(160)
        .collect()
}

#[test]
#[ignore = "explicit FACIAL_WP089_TIMING_DIR and FACIAL_WP089_TIMING_MANIFEST; local diagnostic only"]
fn wp089_real_folder_still_image_unit_timing() {
    let dir = PathBuf::from(
        std::env::var_os("FACIAL_WP089_TIMING_DIR").expect("FACIAL_WP089_TIMING_DIR required"),
    );
    let manifest = PathBuf::from(
        std::env::var_os("FACIAL_WP089_TIMING_MANIFEST")
            .expect("FACIAL_WP089_TIMING_MANIFEST required"),
    );
    let stride = env_usize("FACIAL_WP089_TIMING_STRIDE", 1).max(1);
    let limit = env_usize("FACIAL_WP089_TIMING_LIMIT", usize::MAX);
    let out = std::env::var_os("FACIAL_WP089_TIMING_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .unwrap()
                .join("build-artifacts/wp089-unit-timing.csv")
        });
    let engine = IdentityEngine::load_manifest(&manifest).expect("manifest loads");
    // Same executor shape as the production Match worker.
    let pool = tract_linalg::multithread::Executor::multithread_with_name(2, "wp089-unit-timing");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .expect("read timing dir")
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| {
                    matches!(
                        ext.to_ascii_lowercase().as_str(),
                        "jpg" | "jpeg" | "png" | "webp"
                    )
                })
        })
        .collect();
    files.sort();
    let mut rows = vec![
        "file,bytes,width,height,decode_ms,detect_ms,embed_ms,total_ms,detections,embedded,code"
            .to_string(),
    ];
    let mut over_limit = 0usize;
    let mut worst = 0f64;
    for path in files.into_iter().step_by(stride).take(limit) {
        let bytes = std::fs::read(&path).expect("read image");
        let name = csv_text(&path.file_name().unwrap().to_string_lossy());
        let row = tract_linalg::multithread::multithread_tract_scope(pool.clone(), || {
            let start = Instant::now();
            let decoded = image::load_from_memory(&bytes);
            let decode_ms = millis(start);
            let img = match decoded {
                Ok(image) => image.to_rgb8(),
                Err(error) => {
                    return (
                        millis(start),
                        format!(
                            "{name},{},0,0,{decode_ms:.1},0,0,{:.1},0,0,decode:{}",
                            bytes.len(),
                            millis(start),
                            csv_text(&error.to_string())
                        ),
                    )
                }
            };
            let (width, height) = img.dimensions();
            let detect_start = Instant::now();
            let detections = engine.detector.detect_all(&img, DET_THRESHOLD);
            let detect_ms = millis(detect_start);
            let embed_start = Instant::now();
            let (count, embedded, code) = match detections {
                Err(error) => (0, 0, error.code),
                Ok(faces) if faces.is_empty() => (0, 0, "missing_face".to_string()),
                Ok(faces) => {
                    let count = faces.len();
                    let embedded = faces
                        .iter()
                        .filter(|face| {
                            validate_face(face, width, height).is_ok()
                                && align_112(&img, &face.landmarks)
                                    .is_some_and(|aligned| engine.embed_aligned(&aligned).is_ok())
                        })
                        .count();
                    (count, embedded, "ok".to_string())
                }
            };
            let embed_ms = millis(embed_start);
            let total = millis(start);
            (
                total,
                format!(
                    "{name},{},{width},{height},{decode_ms:.1},{detect_ms:.1},{embed_ms:.1},{total:.1},{count},{embedded},{code}",
                    bytes.len()
                ),
            )
        });
        if row.0 >= 2000.0 {
            over_limit += 1;
        }
        worst = worst.max(row.0);
        rows.push(row.1);
    }
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent).expect("create timing output dir");
    }
    std::fs::write(&out, rows.join("\n") + "\n").expect("write timing csv");
    println!(
        "wp089 unit timing: images={} over_2000ms={over_limit} worst_ms={worst:.1} csv={}",
        rows.len() - 1,
        out.display()
    );
}

/// WP-089 diagnostic: time every Match worker preparation step, which the
/// worker runs as separate 2,000 ms units, for FACIAL_WP089_TIMING_RUNS
/// (default 3) fresh sessions of the manifest. Prints the slowest step per
/// phase; reads only the manifest and its model files.
#[test]
#[ignore = "explicit FACIAL_WP089_TIMING_MANIFEST; local diagnostic only"]
fn wp089_model_preparation_step_timing() {
    let manifest = PathBuf::from(
        std::env::var_os("FACIAL_WP089_TIMING_MANIFEST")
            .expect("FACIAL_WP089_TIMING_MANIFEST required"),
    );
    let runs = env_usize("FACIAL_WP089_TIMING_RUNS", 3).max(1);
    for run in 1..=runs {
        let mut session = PreparationSession::begin(&manifest, "cpu").expect("manifest begins");
        let mut slowest: Vec<(String, f64, usize)> = Vec::new();
        for _ in 0..128 {
            let phase = format!("{:?}", session.phase());
            let start = Instant::now();
            let done = session.step().expect("preparation step").is_some();
            let ms = millis(start);
            match slowest.iter_mut().find(|(name, _, _)| *name == phase) {
                Some(entry) => {
                    entry.1 = entry.1.max(ms);
                    entry.2 += 1;
                }
                None => slowest.push((phase, ms, 1)),
            }
            if done {
                break;
            }
        }
        let summary = slowest
            .iter()
            .map(|(phase, ms, steps)| format!("{phase}={ms:.0}ms/{steps}"))
            .collect::<Vec<_>>()
            .join(" ");
        println!("wp089 preparation run {run}: {summary}");
    }
}
