//! `lamp-npu print-check`: the face print's development check on a lamp
//! with nobody at it (#8964). Aligned faces kept as files (each
//! `who::align`'s 37,632 f32 values, little-endian, as the eyes send them)
//! go through `faces`' own `print`: the pinned model's check and load, the
//! values checked and made half floats, the run and the answer's tensors,
//! all but the socket. Each answer's print is written back as 128 f32
//! values, for a comparison with the CPU's prints of the same faces off the
//! lamp (`models/training/npu-yunet/compare_print_check.py`).
//!
//! The budget is the only thing changed from `serve`'s: none, so the faces
//! go through one after another. The detector is never loaded.
use crate::{
    engine::{Format, Quant, Tensor},
    faces::{self, Faces},
    service::Conditions,
};
use pai_msgs::HeatLevel;
use serde_json::Value;
use std::{
    io::Write,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

/// The budget-free config `print-check` runs with: `serve`'s otherwise.
pub fn config() -> faces::Config {
    faces::Config {
        print_each: [Duration::ZERO; 3],
        ..faces::Config::default()
    }
}

/// The numbers an answer's one tensor holds, read through its own format
/// and quantisation (as the eyes read it).
pub fn values_of(line: &Value, bytes: &[u8]) -> Result<Vec<f32>, String> {
    let [described] = line["tensors"].as_array().map(Vec::as_slice).unwrap_or(&[]) else {
        return Err("an answer of other than one tensor".to_owned());
    };
    let format = match described["format"].as_str() {
        Some("f32") => Format::F32,
        Some("f16") => Format::F16,
        Some("u8") => Format::U8,
        Some("i8") => Format::I8,
        Some("u16") => Format::U16,
        Some("i16") => Format::I16,
        Some("i32") => Format::I32,
        Some("u32") => Format::U32,
        other => return Err(format!("a tensor of format {other:?}")),
    };
    let quant = if let Some(pos) = described["quant"]["dfp"].as_i64() {
        Quant::Dfp { pos: pos as i32 }
    } else if let Some(affine) = described["quant"].get("affine") {
        Quant::Affine {
            scale: affine["scale"].as_f64().unwrap_or(0.0) as f32,
            zero: affine["zero"].as_i64().unwrap_or(0) as i32,
        }
    } else {
        Quant::None
    };
    let dims: Vec<usize> = described["dims"]
        .as_array()
        .map(|dims| {
            dims.iter()
                .filter_map(|d| d.as_u64())
                .map(|d| d as usize)
                .collect()
        })
        .unwrap_or_default();
    let count: usize = dims.iter().product();
    if count * format.bytes() != bytes.len() {
        return Err(format!("a tensor of {dims:?} in {} bytes", bytes.len()));
    }
    let tensor = Tensor {
        dims,
        format,
        quant,
        data: bytes.to_vec(),
    };
    Ok((0..count).map(|i| tensor.at(i)).collect())
}

/// What one check found.
#[derive(Debug, Default)]
pub struct Summary {
    pub printed: usize,
    pub refused: Vec<(String, String)>,
    /// The first print's whole time: the model's check and load in it.
    pub first_ms: Option<f64>,
    /// Each later print's whole time (conversion, run, answer) and the
    /// NPU's own part, in ms.
    pub whole_ms: Vec<f64>,
    pub npu_ms: Vec<f64>,
}

fn percentile(values: &[f64], q: f64) -> f64 {
    if values.is_empty() {
        return f64::NAN;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted[((sorted.len() - 1) as f64 * q).round() as usize]
}

impl Summary {
    pub fn line(&self) -> String {
        format!(
            "{} printed, {} refused; first print (with the load) {:.1} ms; then a print p50 {:.2} p95 {:.2} ms, the NPU's part p50 {:.2} p95 {:.2} ms",
            self.printed,
            self.refused.len(),
            self.first_ms.unwrap_or(f64::NAN),
            percentile(&self.whole_ms, 0.5),
            percentile(&self.whole_ms, 0.95),
            percentile(&self.npu_ms, 0.5),
            percentile(&self.npu_ms, 0.95),
        )
    }
}

fn private_file(path: &Path) -> Result<std::fs::File, String> {
    std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// Each `<name>.f32` in `crops`, in name order, through `faces`' `print`;
/// each print to `<out>/<name>.print` (128 f32, little-endian), each run's
/// times to `<out>/prints.tsv` and the summary to `<out>/summary.txt`.
pub fn run(faces: &Arc<Faces>, crops: &Path, out: &Path) -> Result<Summary, String> {
    let mut names: Vec<String> = std::fs::read_dir(crops)
        .map_err(|error| format!("{}: {error}", crops.display()))?
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            name.strip_suffix(".f32").map(str::to_owned)
        })
        .collect();
    names.sort();
    if names.is_empty() {
        return Err(format!("no .f32 faces in {}", crops.display()));
    }
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(out)
        .map_err(|error| format!("{}: {error}", out.display()))?;
    let mut tsv = private_file(&out.join("prints.tsv"))?;
    let _ = writeln!(tsv, "name\twhole_ms\tinput_ms\tnpu_ms\tresult");
    let conditions = || Conditions {
        private: false,
        heat: HeatLevel::Ok,
    };
    let asked = faces::print_ask_line();
    let mut summary = Summary::default();
    for name in &names {
        let crop = std::fs::read(crops.join(format!("{name}.f32")))
            .map_err(|error| format!("{name}: {error}"))?;
        let began = Instant::now();
        let answer = faces.ask(&asked, &crop, Instant::now(), &conditions);
        let whole = began.elapsed().as_secs_f64() * 1000.0;
        match answer
            .map_err(|refused| refused.json().to_string())
            .and_then(|answer| {
                let values = values_of(&answer.line, &answer.bytes)?;
                Ok((answer.line, values))
            }) {
            Ok((line, values)) => {
                let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
                private_file(&out.join(format!("{name}.print")))?
                    .write_all(&bytes)
                    .map_err(|error| format!("{name}: {error}"))?;
                let (input, npu) = (
                    line["ms"]["input"].as_f64().unwrap_or(f64::NAN),
                    line["ms"]["npu"].as_f64().unwrap_or(f64::NAN),
                );
                let _ = writeln!(tsv, "{name}\t{whole:.3}\t{input:.2}\t{npu:.2}\tok");
                if summary.first_ms.is_none() {
                    summary.first_ms = Some(whole);
                } else {
                    summary.whole_ms.push(whole);
                    summary.npu_ms.push(npu);
                }
                summary.printed += 1;
            }
            Err(why) => {
                let _ = writeln!(tsv, "{name}\t{whole:.3}\t\t\t{why}");
                summary.refused.push((name.clone(), why));
            }
        }
    }
    let mut text = private_file(&out.join("summary.txt"))?;
    let _ = writeln!(text, "{}", summary.line());
    for (name, why) in summary.refused.iter().take(20) {
        let _ = writeln!(text, "refused {name}: {why}");
    }
    Ok(summary)
}
