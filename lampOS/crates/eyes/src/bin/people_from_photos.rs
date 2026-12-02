//! `lamp-eyes-people-from-photos`: people files in the eyes' own format,
//! one person per photo, so a replay can measure recognition against many
//! more faces than a session enrols (scholes, `docs/vision-eval.md`,
//! "Tools", "Strangers from photos").
//!
//! Each photo is printed by the eyes' own photo path, `photo::print_of`: the
//! JPEG decoded at the detector's size as a camera frame is, its one face
//! found (a photo with none, two, or one too small is skipped, in the eyes'
//! words), cut upright and printed with the recogniser. Each print is kept
//! with `People::remember` under a name of letters only, as the eyes keep a
//! name. A people file holds at most `who::MOST_PEOPLE`, and the eyes set
//! the rest aside, so the people are written as as many files as they need,
//! each holding everyone of `--with` (a session's people file) as well.

use std::{
    fs,
    io::Write,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

use lamp_eyes::{
    faces::{self, Detector},
    photo,
    who::{self, People, Recogniser},
};

const USAGE: &str = "lamp-eyes-people-from-photos --photos DIR --models DIR --out DIR [--with FILE] [--prefix LETTERS]

Makes people files in the eyes' own format, one person per photo: every .jpg or .jpeg in
--photos, by file name, printed as the eyes print a photo (photo::print_of: the one face at the
detector's size, cut upright, printed with SFace). A photo with no face, two faces or one too
small is skipped and said. Each person is named --prefix (G by default, letters only) and the
photo's place in the folder in base 26 (Gaa, Gab, ...), so a name stays with its photo whichever
photos are skipped. --models holds face_detection_yunet_2023mar.onnx and
face_recognition_sface_2021dec.onnx. A file keeps at most 20 people, as the eyes do, so --out
(made new, owner-only, refused if it holds anything) gets people-001.json, people-002.json, ...,
each with everyone in --with (a people file, copied as the eyes read it) and as many photos'
people as fit beside them, and names.tsv: each name, its photo and its file.";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(error) = run(&args) {
        eprintln!("lamp-eyes-people-from-photos: {error}");
        std::process::exit(2);
    }
}

#[derive(Debug)]
struct Options {
    photos: PathBuf,
    models: PathBuf,
    out: PathBuf,
    with: Option<PathBuf>,
    prefix: String,
}

fn options(args: &[String]) -> Result<Options, String> {
    let (mut photos, mut models, mut out, mut with, mut prefix) = (None, None, None, None, None);
    let mut rest = args.iter();
    while let Some(key) = rest.next() {
        let value = rest
            .next()
            .cloned()
            .ok_or_else(|| format!("{key} needs a value\n\n{USAGE}"));
        match key.as_str() {
            "--photos" => photos = Some(PathBuf::from(value?)),
            "--models" => models = Some(PathBuf::from(value?)),
            "--out" => out = Some(PathBuf::from(value?)),
            "--with" => with = Some(PathBuf::from(value?)),
            "--prefix" => prefix = Some(value?),
            _ => return Err(format!("{key}: not known\n\n{USAGE}")),
        }
    }
    let need = |value: Option<PathBuf>, name: &str| {
        value.ok_or_else(|| format!("{name} is required\n\n{USAGE}"))
    };
    let prefix = prefix.unwrap_or_else(|| "G".to_owned());
    if prefix.is_empty() || !prefix.chars().all(|c| c.is_ascii_alphabetic()) {
        return Err(format!("--prefix {prefix}: letters only\n\n{USAGE}"));
    }
    Ok(Options {
        photos: need(photos, "--photos")?,
        models: need(models, "--models")?,
        out: need(out, "--out")?,
        with,
        prefix,
    })
}

/// The name of the photo at `index` (from 0) of `count`: the prefix, then
/// the index in base 26 from `a` to `z`, in as many letters as the count
/// needs and two at least, so every name is letters only and of one length.
fn name_of(prefix: &str, index: usize, count: usize) -> String {
    let mut width = 2;
    while 26_usize.saturating_pow(width) < count {
        width += 1;
    }
    let mut letters = Vec::new();
    let mut rest = index;
    for _ in 0..width {
        letters.push(char::from(b'a' + (rest % 26) as u8));
        rest /= 26;
    }
    letters.reverse();
    format!("{prefix}{}", letters.into_iter().collect::<String>())
}

/// The photos in a folder, by file name: plain files ending .jpg or .jpeg.
fn photos_in(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut photos: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|error| format!("{}: {error}", dir.display()))?
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| {
                    extension.eq_ignore_ascii_case("jpg") || extension.eq_ignore_ascii_case("jpeg")
                })
        })
        .collect();
    photos.sort();
    Ok(photos)
}

/// A new file of the owner's only (0600).
fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .and_then(|mut file| file.write_all(bytes))
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// How many people a people file lists, read or not.
fn listed(bytes: &[u8]) -> Option<usize> {
    serde_json::from_slice::<serde_json::Value>(bytes)
        .ok()?
        .get("people")?
        .as_array()
        .map(Vec::len)
}

/// Writes `printed` into `out` as people-001.json, people-002.json, ...:
/// each file first everyone of `with` (a people file's bytes), as the eyes
/// open it, then as many of `printed` as fit under `who::MOST_PEOPLE`, each
/// kept with `People::remember`. Returns each file and how many it holds.
fn write_files(
    out: &Path,
    with: Option<&[u8]>,
    printed: &[(String, Vec<f32>)],
    now_unix_s: u64,
) -> Result<Vec<(PathBuf, usize)>, String> {
    if printed.is_empty() {
        return Err("no photo gave a face to keep".to_owned());
    }
    let mut written = Vec::new();
    let mut rest = printed;
    while !rest.is_empty() {
        let path = out.join(format!("people-{:03}.json", written.len() + 1));
        if let Some(bytes) = with {
            write_private(&path, bytes)?;
        }
        let mut people =
            People::open(path.clone()).map_err(|error| format!("{}: {error}", path.display()))?;
        let kept = people.names();
        if let Some(bytes) = with
            && listed(bytes) != Some(kept.len())
        {
            return Err(format!(
                "--with: {} of {} people could be read as the eyes read them",
                kept.len(),
                listed(bytes).map_or_else(|| "?".to_owned(), |count| count.to_string())
            ));
        }
        if let Some((name, _)) = rest
            .iter()
            .find(|(name, _)| kept.iter().any(|known| who::is_same_name(known, name)))
        {
            return Err(format!(
                "{name} is already a person in --with: choose another --prefix"
            ));
        }
        let room = who::MOST_PEOPLE.saturating_sub(kept.len());
        if room == 0 {
            return Err(format!(
                "--with already holds {} people, as many as a file keeps",
                kept.len()
            ));
        }
        let (these, next) = rest.split_at(room.min(rest.len()));
        for (name, print) in these {
            people
                .remember(name, vec![print.clone()], now_unix_s)
                .map_err(|error| format!("{}: {name}: {error}", path.display()))?;
        }
        written.push((path, kept.len() + these.len()));
        rest = next;
    }
    Ok(written)
}

fn run(args: &[String]) -> Result<(), String> {
    let options = options(args)?;
    let with = options
        .with
        .as_ref()
        .map(|path| fs::read(path).map_err(|error| format!("{}: {error}", path.display())))
        .transpose()?;
    let photos = photos_in(&options.photos)?;
    if photos.is_empty() {
        return Err(format!(
            "{}: no .jpg or .jpeg photos",
            options.photos.display()
        ));
    }
    // Made new, so files from another run are never mixed in.
    if fs::read_dir(&options.out).is_ok_and(|mut entries| entries.next().is_some()) {
        return Err(format!(
            "{}: holds files already; give a new folder",
            options.out.display()
        ));
    }
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&options.out)
        .map_err(|error| format!("{}: {error}", options.out.display()))?;
    let detector = Detector::load(&options.models.join(faces::MODEL_FILE))
        .map_err(|error| format!("the detector: {error}"))?;
    let recogniser = Recogniser::load(&options.models.join(who::MODEL_FILE))
        .map_err(|error| format!("the recogniser: {error}"))?;
    let mut printed = Vec::new();
    let mut sources = Vec::new();
    let mut skipped: Vec<(&'static str, usize)> = Vec::new();
    for (index, path) in photos.iter().enumerate() {
        let file = path
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let print = fs::read(path)
            .map_err(|_| photo::NotTaken::Unreadable)
            .and_then(|bytes| {
                if bytes.len() as u64 > photo::MOST_BYTES {
                    Err(photo::NotTaken::Unreadable)
                } else {
                    photo::print_of(&bytes, &detector, &recogniser)
                }
            });
        match print {
            Ok(print) => {
                printed.push((name_of(&options.prefix, index, photos.len()), print));
                sources.push(file);
            }
            Err(why) => {
                eprintln!("{file}: skipped, {}", why.code());
                match skipped.iter_mut().find(|(code, _)| *code == why.code()) {
                    Some((_, count)) => *count += 1,
                    None => skipped.push((why.code(), 1)),
                }
            }
        }
    }
    let now_unix_s = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let written = write_files(&options.out, with.as_deref(), &printed, now_unix_s)?;
    // Which file holds each name: the files hold `printed` in order.
    let mut table = String::from("name\tphoto\tfile\n");
    let mut at = 0;
    for (path, count) in &written {
        let file = path
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let theirs = count - with.as_deref().and_then(listed).unwrap_or(0);
        for ((name, _), source) in printed[at..at + theirs].iter().zip(&sources[at..]) {
            table.push_str(&format!("{name}\t{source}\t{file}\n"));
        }
        at += theirs;
    }
    write_private(&options.out.join("names.tsv"), table.as_bytes())?;
    let skipped = skipped
        .iter()
        .map(|(code, count)| format!("{count} {code}"))
        .collect::<Vec<_>>();
    eprintln!(
        "lamp-eyes-people-from-photos: {} photos, {} kept, {} skipped{}; {} files of at most {} people in {}",
        photos.len(),
        printed.len(),
        photos.len() - printed.len(),
        if skipped.is_empty() {
            String::new()
        } else {
            format!(" ({})", skipped.join(", "))
        },
        written.len(),
        who::MOST_PEOPLE,
        options.out.display()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let directory = std::env::temp_dir().join(format!(
            "lamp-eyes-people-from-photos-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    fn print(axis: usize) -> Vec<f32> {
        let mut print = vec![0.0; who::PRINT];
        print[axis % who::PRINT] = 1.0;
        print
    }

    fn printed(count: usize) -> Vec<(String, Vec<f32>)> {
        (0..count)
            .map(|index| (name_of("G", index, count), print(index)))
            .collect()
    }

    #[test]
    fn names_are_letters_of_one_length_in_photo_order() {
        assert_eq!(name_of("G", 0, 400), "Gaa");
        assert_eq!(name_of("G", 1, 400), "Gab");
        assert_eq!(name_of("G", 27, 400), "Gbb");
        assert_eq!(name_of("G", 675, 676), "Gzz");
        // Past 676 photos, three letters each.
        assert_eq!(name_of("S", 676, 677), "Sbaa");
        assert_eq!(name_of("S", 0, 677), "Saaa");
        let names: Vec<String> = (0..400).map(|index| name_of("G", index, 400)).collect();
        for name in &names {
            assert_eq!(who::plain_name(name).as_deref(), Some(name.as_str()));
        }
        let mut unique = names.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), names.len());
    }

    #[test]
    fn options_need_the_photos_the_models_and_the_folder() {
        let parse = |text: &str| options(&text.split(' ').map(str::to_owned).collect::<Vec<_>>());
        let plain = parse("--photos p --models m --out o").unwrap();
        assert_eq!(plain.prefix, "G");
        assert!(plain.with.is_none());
        let with = parse("--photos p --models m --out o --with w --prefix S").unwrap();
        assert_eq!(with.prefix, "S");
        assert_eq!(with.with, Some(PathBuf::from("w")));
        assert!(parse("--photos p --models m").is_err());
        assert!(parse("--photos p --models m --out o --prefix S1").is_err());
        assert!(parse("--photos p --models m --out o --frames f").is_err());
        assert!(parse("--photos").is_err());
    }

    #[test]
    fn many_people_are_files_of_twenty_each_as_the_eyes_open_them() {
        let out = folder("alone");
        let written = write_files(&out, None, &printed(45), 1_800_000_000).unwrap();
        let counts: Vec<usize> = written.iter().map(|(_, count)| *count).collect();
        assert_eq!(counts, vec![20, 20, 5]);
        let first = People::open(written[0].0.clone()).unwrap();
        assert_eq!(first.names().len(), 20);
        assert_eq!(first.names()[0], "Gaa");
        assert_eq!(first.likeness_to("Gab", &print(1)), Some(1.0));
        let last = People::open(written[2].0.clone()).unwrap();
        assert_eq!(last.names(), ["Gbo", "Gbp", "Gbq", "Gbr", "Gbs"]);
        let _ = fs::remove_dir_all(out);
    }

    #[test]
    fn the_with_file_is_in_every_file() {
        let folders = ["source", "with", "clash", "none"].map(folder);
        let source = folders[0].join("people.json");
        let mut session = People::open(source.clone()).unwrap();
        session
            .remember("PA", vec![print(100), print(101)], 1_800_000_000)
            .unwrap();
        let bytes = fs::read(&source).unwrap();
        let written = write_files(&folders[1], Some(&bytes), &printed(40), 1_800_000_000).unwrap();
        let counts: Vec<usize> = written.iter().map(|(_, count)| *count).collect();
        assert_eq!(counts, vec![20, 20, 3]);
        for (path, count) in &written {
            let people = People::open(path.clone()).unwrap();
            assert_eq!(people.names().len(), *count);
            assert_eq!(people.names()[0], "PA");
            assert_eq!(people.likeness_to("PA", &print(101)), Some(1.0));
        }
        // A name the session already has is refused, not put in its place.
        let clash = vec![("Pa".to_owned(), print(1))];
        assert!(write_files(&folders[2], Some(&bytes), &clash, 1_800_000_000).is_err());
        // Nothing to keep is said, not written as a file of the session alone.
        assert!(write_files(&folders[3], Some(&bytes), &[], 1_800_000_000).is_err());
        for directory in folders {
            let _ = fs::remove_dir_all(directory);
        }
    }

    #[test]
    fn a_with_file_the_eyes_cannot_read_whole_is_refused() {
        let out = folder("unread");
        let bytes = br#"{"version":1,"people":[{"name":"P1","prints":[],"added_unix_s":1}]}"#;
        assert!(write_files(&out, Some(bytes), &printed(3), 1_800_000_000).is_err());
        let _ = fs::remove_dir_all(out);
    }
}
