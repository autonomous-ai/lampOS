//! The face print's NPU calibration crops (#8964, `models/training/npu-yunet/`,
//! "The face print"): pictures made into the recogniser's input by the
//! eyes' own code, `Picture::from_rgb` and `who::align`, so the crops the
//! converter calibrates on are cut exactly as the eyes cut them.
//!
//! Usage: align_dump <list> <out dir>; each list line is
//! "<P6 PPM path>\t<name>\t<x0 y0 x1 y1 ... x4 y4>" (the five marks in the
//! picture's pixels). Writes <name>.f32 (3 x 112 x 112, red, green, blue
//! planes, 0..255, little-endian) and prints "<name>\tok" or "<name>\tnone".
use std::io::Write;

fn ppm(bytes: &[u8]) -> Result<(Vec<u8>, usize, usize), String> {
    let mut fields = Vec::new();
    let mut at = 0;
    while fields.len() < 4 {
        while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
            at += 1;
        }
        let start = at;
        while bytes.get(at).is_some_and(|b| !b.is_ascii_whitespace()) {
            at += 1;
        }
        fields.push(String::from_utf8_lossy(&bytes[start..at]).into_owned());
    }
    at += 1;
    if fields[0] != "P6" || fields[3] != "255" {
        return Err("not an 8-bit P6 PPM".into());
    }
    let (w, h): (usize, usize) = (
        fields[1].parse().map_err(|_| "width")?,
        fields[2].parse().map_err(|_| "height")?,
    );
    let rgb = bytes.get(at..at + w * h * 3).ok_or("short PPM")?.to_vec();
    Ok((rgb, w, h))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let [_, list, out] = args.as_slice() else {
        return Err("usage: cargo run --release --example align_dump -- <list> <out dir>".into());
    };
    let out = std::path::Path::new(out);
    let mut stdout = std::io::stdout().lock();
    for line in std::fs::read_to_string(list)?
        .lines()
        .filter(|l| !l.trim().is_empty())
    {
        let fields: Vec<&str> = line.split('\t').collect();
        let [path, name, marks] = fields.as_slice() else {
            return Err("a list line of other than three fields".into());
        };
        let v: Vec<f32> = marks.split(' ').map(str::parse).collect::<Result<_, _>>()?;
        let [x0, y0, x1, y1, x2, y2, x3, y3, x4, y4] = v.as_slice() else {
            return Err("marks of other than ten numbers".into());
        };
        let marks = [(*x0, *y0), (*x1, *y1), (*x2, *y2), (*x3, *y3), (*x4, *y4)];
        let (rgb, w, h) = ppm(&std::fs::read(path)?)?;
        let picture = pai_eyes::picture::Picture::from_rgb(&rgb, w, h)?;
        match pai_eyes::who::align(&picture, &marks) {
            Some(aligned) => {
                let bytes: Vec<u8> = aligned.iter().flat_map(|v| v.to_le_bytes()).collect();
                std::fs::write(out.join(format!("{name}.f32")), bytes)?;
                writeln!(stdout, "{name}\tok")?;
            }
            None => writeln!(stdout, "{name}\tnone")?,
        }
    }
    Ok(())
}
