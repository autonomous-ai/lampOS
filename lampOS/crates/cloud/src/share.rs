//! A skill made on this lamp, sent to the Skills Store so other owners can
//! add it (fourteen-P13; the first builder on Queue #3997, 30 Oct 15:5x).
//! The owner's act from the app only, never by voice: `skills.share` packs
//! the made skill that is on (`lamp_skills::package::pack`, unsigned) and
//! uploads it to the Store's owner upload with the lamp's own key; a
//! reviewer reads it there before it is listed, and only approval signs it
//! with the Store's key. `skills.shared` reads back where each sent skill
//! is, and `skills.unshare` takes one back. Off unless `LAMP_SKILLS_SHARE=on`
//! with the skills page (`docs/cloud.md`, "A made skill sent to the Store").
//!
//! Only the skill's own files leave the lamp: its `skill.toml`, `SKILL.md`
//! and anything else in its folder that is not a dot file, with `made: here`
//! taken out of `SKILL.md` (on another lamp it is not made there). Nothing
//! else of the lamp is sent: no memory, faces, names, recordings or
//! settings. The Store's routes (Backend3, Queue comment 6516962994):
//! `POST /api/v1/skills/publish`, `GET /api/v1/skills/mine` and
//! `DELETE /api/v1/skills/:id`, above the backend's base as the ping's.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};

use crate::account::Account;

/// `on` answers the three kinds, with the skills page (`LAMP_SKILLS_PAGE`).
pub const ENVIRONMENT: &str = "LAMP_SKILLS_SHARE";

/// The kinds this answers, in `can`'s order.
pub const KINDS: [&str; 4] = [
    "skills.share",
    "skills.shared",
    "skills.unshare",
    "skills.visibility",
];

/// Who can see a shared skill, as the owner chooses it (#5209): everyone,
/// only people with its link, or only the owner. Never defaulted here: with
/// none named the lamp sends none, and the Store keeps a skill's mode for a
/// new version and uses `public` for a first share (Backend3, 6913614429).
pub const VISIBILITIES: [&str; 3] = ["public", "unlisted", "private"];

/// What a mode that is none of [`VISIBILITIES`] is told.
pub const BAD_VISIBILITY: &str = "who can see it is public, unlisted or private";

/// What a change of mode with no mode named is told.
pub const NO_VISIBILITY: &str = "say who can see it: public, unlisted or private";

/// The longest `author`, in characters: a first name, never more.
pub const AUTHOR_MOST: usize = 32;

/// The longest any one exchange with the Store takes: a package is at most a
/// few megabytes, sent once.
pub const WITHIN: Duration = Duration::from_secs(30);

/// The longest a reason from the Store is passed on, in characters.
const REASON_MOST: usize = 300;

pub const NOT_MADE_HERE: &str =
    "only a skill made on this lamp, or one a paired computer pushed, can be shared";
pub const NOT_ON: &str = "turn the skill on before sharing it";
/// A pushed skill that sees the camera's picture, before the owner said yes to it.
pub const PUSHED_HELD: &str =
    "say yes to the skill seeing the picture before sharing it: it is held until then";
/// What an upload says of a skill a computer pushed ("made with the SDK").
pub const MADE_WITH_SDK: &str = "sdk";
pub const BAD_AUTHOR: &str =
    "the name shown with it is a first name: at most 32 letters, on one line";
pub const BAD_ID: &str = "that is not a shared skill's id";
pub const UNKNOWN_LAMP: &str = "the Store didn't know this lamp";
pub const UNREACHED: &str = "the Skills Store can't be reached now";
/// A 2xx from the Store with no id, name or state in its `data`.
pub const UNREAD: &str = "the Skills Store's answer couldn't be read";
/// The most text a preview gives back, all files together.
pub const PREVIEW_MOST: usize = 65_536;

/// Whether the switch is on.
pub fn on_from_environment() -> bool {
    std::env::var(ENVIRONMENT).is_ok_and(|value| value == "on")
}

/// Where the Store is, and the lamp's key for it.
#[derive(Clone, PartialEq, Eq)]
pub struct Store {
    /// The scheme and host of the account's base, nothing after: the
    /// Store's routes sit at the host's root, not under the ping's base,
    /// which ends in `/api/v1/ai/v1` (Backend3 on #4570).
    pub base: String,
    pub key: String,
}

impl std::fmt::Debug for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Store")
            .field("base", &self.base)
            .field("key", &"<hidden>")
            .finish()
    }
}

impl Store {
    /// The account's base and the lamp's key; none without either.
    pub fn of(account: &Account, key: &str) -> Option<Self> {
        let base = reqwest::Url::parse(account.llm_base_url.trim())
            .ok()
            .filter(|url| url.has_host())?
            .origin()
            .ascii_serialization();
        let key = key.trim();
        (!key.is_empty()).then(|| Self {
            base,
            key: key.to_owned(),
        })
    }

    fn url(&self, path: &str) -> String {
        format!("{}/api/v1/skills/{path}", self.base)
    }
}

/// `data`'s skill name, as `skills.remove` takes one.
fn name(data: &Value) -> Result<String, String> {
    data.get("name")
        .and_then(Value::as_str)
        .filter(|name| lamp_skills::package::skill_name_ok(name))
        .map(str::to_owned)
        .ok_or_else(|| crate::skills::NOT_A_NAME.to_owned())
}

/// `data`'s `author`, trimmed; none when it is missing or empty.
pub fn author(data: &Value) -> Result<Option<String>, String> {
    let Some(author) = data.get("author") else {
        return Ok(None);
    };
    let author = author.as_str().ok_or_else(|| BAD_AUTHOR.to_owned())?.trim();
    if author.is_empty() {
        return Ok(None);
    }
    if author.chars().count() > AUTHOR_MOST
        || author
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
    {
        return Err(BAD_AUTHOR.to_owned());
    }
    Ok(Some(author.to_owned()))
}

/// `data`'s `visibility`: one of [`VISIBILITIES`], none when it is missing
/// or null, else [`BAD_VISIBILITY`]. Exactly as written, in lower case.
pub fn visibility(data: &Value) -> Result<Option<&'static str>, String> {
    match data.get("visibility") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(mode)) => VISIBILITIES
            .into_iter()
            .find(|known| known == mode)
            .map(Some)
            .ok_or_else(|| BAD_VISIBILITY.to_owned()),
        Some(_) => Err(BAD_VISIBILITY.to_owned()),
    }
}

/// The line the owner reads before the yes, for `mode` in the owner's
/// `language` (`en`, `vi`, `ja`, `zh` or `ko`; English for any other): where
/// the skill goes, that it is checked, and who can see it. The lamp's own
/// words, because the Store's note (`visibility_note`) only comes with the
/// answer to the upload, after the yes (the first builder on #5209, 6913784919:
/// the lamp's wording is the lamp's to own). The other four languages are
/// machine-written until a reader has read them.
pub fn visibility_note(mode: &str, language: &str) -> &'static str {
    match (language, mode) {
        ("vi", "private") => {
            "Riêng tư: kỹ năng được gửi lên Store và được kiểm duyệt như mọi kỹ năng khác; chỉ bạn xem được và cài được trên các đèn của bạn."
        }
        ("vi", "unlisted") => {
            "Chỉ qua liên kết: kỹ năng được gửi lên Store và được kiểm duyệt như mọi kỹ năng khác; không hiện trong danh sách, ai có liên kết đều cài được."
        }
        ("vi", _) => {
            "Công khai: kỹ năng được gửi lên Store và được kiểm duyệt, sau đó mọi người đều xem và cài được."
        }
        ("ja", "private") => {
            "非公開：スキルはストアに送られ、他のスキルと同じように審査されます。見られるのも、あなたのランプにインストールできるのも、あなただけです。"
        }
        ("ja", "unlisted") => {
            "限定公開：スキルはストアに送られ、他のスキルと同じように審査されます。一覧には表示されず、リンクを知っている人なら誰でもインストールできます。"
        }
        ("ja", _) => {
            "公開：スキルはストアに送られて審査され、その後は誰でも見てインストールできます。"
        }
        ("zh", "private") => {
            "私密：技能会发送到商店，并像其他技能一样接受审核；只有你能查看，也只能安装到你自己的灯上。"
        }
        ("zh", "unlisted") => {
            "仅限链接：技能会发送到商店，并像其他技能一样接受审核；它不会出现在列表中，任何拿到链接的人都能安装。"
        }
        ("zh", _) => "公开：技能会发送到商店并接受审核，之后所有人都能查看和安装。",
        ("ko", "private") => {
            "비공개: 스킬이 스토어로 전송되어 다른 스킬과 똑같이 검토됩니다. 나만 볼 수 있고, 내 램프에만 설치할 수 있습니다."
        }
        ("ko", "unlisted") => {
            "링크 공개: 스킬이 스토어로 전송되어 다른 스킬과 똑같이 검토됩니다. 목록에는 나오지 않고, 링크를 가진 사람은 누구나 설치할 수 있습니다."
        }
        ("ko", _) => "공개: 스킬이 스토어로 전송되어 검토된 뒤, 누구나 보고 설치할 수 있습니다.",
        // French (#8381).
        ("fr", "private") => {
            "Privée : elle est envoyée au Store et vérifiée comme toute autre compétence ; vous seul pouvez la voir et l'installer sur vos lampes."
        }
        ("fr", "unlisted") => {
            "Non répertoriée : elle est envoyée au Store et vérifiée comme toute autre compétence ; elle n'apparaît pas dans la liste, et toute personne qui a son lien peut l'installer."
        }
        ("fr", _) => {
            "Publique : elle est envoyée au Store et vérifiée, puis tout le monde peut la voir et l'installer."
        }
        // Danish (#9703).
        ("da", "private") => {
            "Privat: den sendes til Store og tjekkes som alle andre færdigheder; kun du kan se den og installere den på dine lamper."
        }
        ("da", "unlisted") => {
            "Ikke listet: den sendes til Store og tjekkes som alle andre færdigheder; den står ikke på listen, og alle med dens link kan installere den."
        }
        ("da", _) => {
            "Offentlig: den sendes til Store og tjekkes, og derefter kan alle se og installere den."
        }
        // Spanish (#10520).
        ("es", "private") => {
            "Privada: se envía a la Store y se revisa como cualquier otra habilidad; solo tú puedes verla e instalarla en tus lámparas."
        }
        ("es", "unlisted") => {
            "No listada: se envía a la Store y se revisa como cualquier otra habilidad; no aparece en la lista, y cualquiera que tenga su enlace puede instalarla."
        }
        ("es", _) => {
            "Pública: se envía a la Store y se revisa, y después cualquiera puede verla e instalarla."
        }
        (_, "private") => {
            "Private: it goes to the Store and is checked like any other skill; only you can see it and install it on your lamps."
        }
        (_, "unlisted") => {
            "Unlisted: it goes to the Store and is checked like any other skill; it is not listed, and anyone with its link can install it."
        }
        _ => "Public: it goes to the Store and is checked, then everyone can see and install it.",
    }
}

/// The folder of `name` when it is a skill made on this lamp and on, as
/// `skills.list` shows it; else why not, in plain words.
pub fn made_here_and_on(places: &crate::skills::Places, name: &str) -> Result<PathBuf, String> {
    let page = crate::skills::list(places)?;
    let row = page["skills"]
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["name"] == name))
        .ok_or_else(|| crate::skills::NOT_A_NAME.to_owned())?;
    if row["group"] != "made_here" {
        return Err(NOT_MADE_HERE.to_owned());
    }
    if row["off"] != false {
        return Err(NOT_ON.to_owned());
    }
    Ok(places.folder.join(name))
}

/// The folder of `name` when it can be shared: a skill made on this lamp
/// and on ([`made_here_and_on`]), or a skill a paired computer pushed that
/// is on and not held for the owner's yes to its seeing the picture. Never
/// an installed or core skill; a pushed one is refused, with its reason,
/// when it does not load, is off, or is held. A name that is no pushed
/// skill's gets the first answer.
pub fn shareable(places: &crate::skills::Places, name: &str) -> Result<PathBuf, String> {
    let first = match made_here_and_on(places, name) {
        Ok(folder) => return Ok(folder),
        Err(first) => first,
    };
    if !lamp_skills::package::skill_name_ok(name) {
        return Err(first);
    }
    // The same rows the page lists, judged by the same test, so Share and
    // the row cannot disagree: a pushed skill (a real folder with its
    // `.pushed.json`, never a link) that loads, is on, and, when it asks the
    // picture, has the owner's yes.
    let off = crate::skills::read_off(&places.off);
    let Some(row) = crate::skills::pushed_rows(places, off.as_ref())
        .into_iter()
        .find(|row| row.name == name)
    else {
        return Err(first);
    };
    if let Some(why) = row.why.as_ref().filter(|_| !row.loads) {
        return Err(format!("the skill did not load: {why}"));
    }
    // Off, or not known to be on (the off file unreadable): not shared.
    if row.off != Some(false) {
        return Err(NOT_ON.to_owned());
    }
    if row.camera_allowed == Some(false) {
        return Err(PUSHED_HELD.to_owned());
    }
    Ok(crate::skills::pushed_dir(places).join(name))
}

/// `SKILL.md` with `made: here` and its maker (`made_by`) taken out of its
/// front matter.
fn not_made_here(card: &str) -> String {
    let Some(rest) = card.strip_prefix("---\n") else {
        return card.to_owned();
    };
    let Some((front, after)) = rest.split_once("\n---") else {
        return card.to_owned();
    };
    let kept: Vec<&str> = front
        .lines()
        .filter(|line| {
            line.split_once(':').is_none_or(|(key, value)| {
                key.trim() != "made_by"
                    && (key.trim() != "made" || value.trim() != crate::skills::MADE_HERE)
            })
        })
        .collect();
    format!("---\n{}\n---{after}", kept.join("\n"))
}

/// Copies `from`'s plain files and folders, never a dot file, into `to`.
fn copy_skill(from: &Path, to: &Path) -> Result<(), String> {
    let failed = |error: std::io::Error| format!("the skill could not be read: {error}");
    fs::create_dir_all(to).map_err(failed)?;
    for entry in fs::read_dir(from).map_err(failed)? {
        let entry = entry.map_err(failed)?;
        let file_name = entry.file_name();
        if file_name.to_string_lossy().starts_with('.') {
            continue;
        }
        let kind = entry.file_type().map_err(failed)?;
        let there = to.join(&file_name);
        if kind.is_dir() {
            copy_skill(&entry.path(), &there)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), &there).map_err(failed)?;
        } else {
            return Err("the skill holds something that is not a plain file".to_owned());
        }
    }
    Ok(())
}

/// What the owner is told of a skill kept before #8651 that a trigger
/// starts and whose code would speak on its own: it still runs, but the
/// pack's told-only rule refuses it (#8610, the first builder's call 2 on
/// #8688), and the agent's repair text is not for the person.
pub const SPEAKS_ON_ITS_OWN: &str =
    "This skill speaks when it starts on its own, so it can't be shared yet.";

/// [`SPEAKS_ON_ITS_OWN`] in Vietnamese, as share's other lines are
/// ([`visibility_note`]; El's P3 on #8688). Other languages get the English
/// line.
pub const SPEAKS_ON_ITS_OWN_VI: &str =
    "Kỹ năng này tự nói khi nó tự bắt đầu, nên chưa chia sẻ được.";

/// A share's refusal in the owner's `language`: the told-only line in
/// Vietnamese for `vi`, any other as it is.
fn in_language(why: String, language: &str) -> String {
    if why == SPEAKS_ON_ITS_OWN && language == "vi" {
        SPEAKS_ON_ITS_OWN_VI.to_owned()
    } else {
        why
    }
}

/// A pack refusal as the owner is told it: the told-only one
/// (`lamp_skills::package::refused_told_only`) as [`SPEAKS_ON_ITS_OWN`],
/// any other as it is.
fn plain(why: String) -> String {
    if lamp_skills::package::refused_told_only(&why) {
        SPEAKS_ON_ITS_OWN.to_owned()
    } else {
        why
    }
}

/// The packer's refusals (`lamp_skills::package::pack`, as a preview's copy
/// meets them) that have words of the packer's own, in those words and in
/// Vietnamese (Twelve's P3 on #8670); the first that fits is taken. `{}`
/// stands for what a line names, kept as the packer said it: a skill's
/// name, a path, or words that are not the packer's (the loader's reason,
/// the system's error, the reader's reason). The loader's reasons keep
/// their own words, but for the two a copy meets because a shared skill is
/// made here no more (`made: here` taken out): a skill started by its own
/// words. The four made rules are `lamp_skills::Skill::made_refuses`'s. The
/// told-only refusal is not here: it refuses the preview itself
/// ([`SPEAKS_ON_ITS_OWN_VI`]).
const PACK_REFUSED_VI: [(&str, &str); 16] = [
    (
        "not packed: skill.toml needs a trigger or a tool, and at least one [[do]]",
        "chưa đóng gói được: skill.toml cần một trigger hoặc một tool, và ít nhất một [[do]]",
    ),
    (
        "not packed: asks are the phrases that call the skill's tool with nothing: a skill with a tool and no choice or flag",
        "chưa đóng gói được: asks là những câu gọi tool của kỹ năng mà không kèm gì: chỉ dành cho kỹ năng có tool, không có choice hay flag",
    ),
    (
        "not packed: read: query is only words to search for, never an order or \"latest\": files and mail come newest first, so leave query out to read the latest",
        "chưa đóng gói được: read: query chỉ là những từ để tìm, không bao giờ là một yêu cầu sắp xếp hay \"latest\": tệp và thư luôn đến theo thứ tự mới nhất trước, nên hãy bỏ query để đọc những mục mới nhất",
    ),
    (
        "not packed: a {field} is filled in a note only: say = { note = \"... {field} ...\" }",
        "chưa đóng gói được: một {field} chỉ được điền trong note: say = { note = \"... {field} ...\" }",
    ),
    (
        "not packed: a note's braces are one {field} that every trigger running it tests as a number with above, below or rise; any other brace is said as written",
        "chưa đóng gói được: dấu ngoặc nhọn trong note chỉ là một {field} mà mọi trigger chạy nó đều kiểm tra như một số bằng above, below hoặc rise; mọi dấu ngoặc nhọn khác được nói nguyên văn",
    ),
    (
        "not packed: a task's words: one plain sentence of at most 120 characters, read back whole to the owner for their yes",
        "chưa đóng gói được: lời của một task: một câu đơn giản, tối đa 120 ký tự, được đọc lại trọn vẹn cho chủ đèn để họ đồng ý",
    ),
    (
        "not packed: {} is a core skill: it comes with the lamp (lamp-update install), never as a package",
        "chưa đóng gói được: {} là kỹ năng lõi: nó đi kèm với đèn (lamp-update install), không bao giờ là một gói",
    ),
    (
        "not packed: {}'s skill.toml says no version: a package carries one, as version = \"1.0.0\"",
        "chưa đóng gói được: skill.toml của {} không ghi phiên bản: một gói phải có phiên bản, như version = \"1.0.0\"",
    ),
    // The loader's other reasons, and skill.toml unread: their words kept.
    ("not packed: {}", "chưa đóng gói được: {}"),
    // Before the lines that end as a path's do: the reader's reason after
    // it may end the same way.
    (
        "{}: packed, then not read back: {}",
        "{}: đã đóng gói, rồi không đọc lại được: {}",
    ),
    ("{}: a name that is not UTF-8", "{}: tên không phải UTF-8"),
    (
        "{}: a link: a skill is plain files and folders",
        "{}: là một liên kết: kỹ năng chỉ gồm tệp và thư mục thường",
    ),
    (
        "{}: a skill's paths are at most 4 parts of letters, digits, -, _ and ., none beginning with a dot",
        "{}: đường dẫn trong kỹ năng có tối đa 4 phần, gồm chữ cái, chữ số, -, _ và ., không phần nào bắt đầu bằng dấu chấm",
    ),
    ("{}: not a plain file", "{}: không phải tệp thường"),
    (
        "{}: changed while it was read: not the file its folder listed",
        "{}: đã thay đổi trong lúc đọc: không còn là tệp mà thư mục của nó đã liệt kê",
    ),
    (
        "more than 512 files or 16777216 bytes: too big for a skill",
        "hơn 512 tệp hoặc 16777216 byte: quá lớn cho một kỹ năng",
    ),
];

/// `line` in Vietnamese when it is in the words of `english`: each `{}`
/// there stands for what the line names, put in the same place of
/// `vietnamese`. None when the line is in other words.
fn reworded(line: &str, english: &str, vietnamese: &str) -> Option<String> {
    let mut words = english.split("{}");
    let mut rest = line.strip_prefix(words.next()?)?;
    let mut named = Vec::new();
    let mut words = words.peekable();
    while let Some(fixed) = words.next() {
        if words.peek().is_some() {
            let (part, after) = rest.split_once(fixed)?;
            named.push(part);
            rest = after;
        } else {
            named.push(rest.strip_suffix(fixed)?);
            rest = "";
        }
    }
    if !rest.is_empty() {
        return None;
    }
    let mut said = vietnamese.split("{}");
    let mut line = said.next()?.to_owned();
    for (part, fixed) in named.into_iter().zip(said) {
        line.push_str(part);
        line.push_str(fixed);
    }
    Some(line)
}

/// A preview's `pack_refused` in the owner's `language`, as [`in_language`]
/// gives share's own lines: for `vi`, the packer's refusal in Vietnamese
/// ([`PACK_REFUSED_VI`]); for any other language, or a line in none of its
/// words, as the packer said it.
fn pack_refused_in(why: String, language: &str) -> String {
    if language != "vi" {
        return why;
    }
    PACK_REFUSED_VI
        .iter()
        .find_map(|(english, vietnamese)| reworded(&why, english, vietnamese))
        .unwrap_or(why)
}

/// The package `pack` wrote at `tar`, read whole, or why not: an error of
/// its own on Send and in a preview alike, never the packer's refusal (the
/// Reviewer-lead on #8670).
fn packed_bytes(tar: &Path) -> Result<Vec<u8>, String> {
    // A test's seam (`tests::TAR_GONE`): the package gone before it is read.
    #[cfg(test)]
    if tests::TAR_GONE.with(std::cell::Cell::get) {
        let _ = fs::remove_file(tar);
    }
    fs::read(tar).map_err(|error| format!("the package: {error}"))
}

/// The package of the skill in `folder`, as the Store takes it: its own
/// files, `made: here` taken out, packed unsigned in a fresh folder under
/// `scratch` that is removed after, whatever happens. Its file name and
/// bytes.
pub fn pack(folder: &Path, scratch: &Path) -> Result<(String, Vec<u8>), String> {
    let work = scratch.join(format!("lamp-share-{}", std::process::id()));
    let _ = fs::remove_dir_all(&work);
    let packed = (|| {
        let copy = prepared(folder, &work)?;
        let tar = lamp_skills::package::pack(&copy, &work.join("out")).map_err(plain)?;
        let bytes = packed_bytes(&tar)?;
        let file_name = tar
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        Ok((file_name, bytes))
    })();
    let _ = fs::remove_dir_all(&work);
    packed
}

/// The copy of the skill in `folder` as it would be sent, under `work`: its
/// own files, no dot file, `made: here` taken out of `SKILL.md`.
fn prepared(folder: &Path, work: &Path) -> Result<PathBuf, String> {
    let name = folder
        .file_name()
        .ok_or_else(|| crate::skills::NOT_A_NAME.to_owned())?;
    let copy = work.join("skill").join(name);
    copy_skill(folder, &copy)?;
    let card = copy.join("SKILL.md");
    if let Ok(text) = fs::read_to_string(&card) {
        fs::write(&card, not_made_here(&text))
            .map_err(|error| format!("the skill could not be read: {error}"))?;
    }
    Ok(copy)
}

/// Every file the package of `folder` would hold, by its path in the
/// skill, with its text as it would be sent (not text: its size only), at
/// most [`PREVIEW_MOST`] characters in all. Nothing is sent.
pub fn preview(folder: &Path, scratch: &Path) -> Result<Vec<Value>, String> {
    let work = scratch.join(format!("lamp-preview-{}", std::process::id()));
    let _ = fs::remove_dir_all(&work);
    let read = prepared(folder, &work).and_then(|copy| shown(&copy));
    let _ = fs::remove_dir_all(&work);
    read
}

/// The files of the prepared `copy`, as [`preview`] shows them.
fn shown(copy: &Path) -> Result<Vec<Value>, String> {
    let mut files = Vec::new();
    let mut left = PREVIEW_MOST;
    let mut folders = vec![copy.to_path_buf()];
    while let Some(dir) = folders.pop() {
        let mut entries: Vec<_> = fs::read_dir(&dir)
            .map_err(|error| format!("the skill could not be read: {error}"))?
            .filter_map(Result::ok)
            .collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let shown = path
                .strip_prefix(copy)
                .map(|rest| rest.to_string_lossy().into_owned())
                .unwrap_or_default();
            let bytes =
                fs::read(&path).map_err(|error| format!("the skill could not be read: {error}"))?;
            match String::from_utf8(bytes) {
                Ok(text) => {
                    let kept: String = text.chars().take(left).collect();
                    left -= kept.chars().count();
                    files.push(json!({"path": shown, "text": kept}));
                }
                Err(not_text) => {
                    files.push(json!({"path": shown, "bytes": not_text.as_bytes().len()}))
                }
            }
        }
    }
    files.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
    Ok(files)
}

/// [`preview`]'s files and the SHA-256 of the package they make, both from
/// one copy of `folder` taken once: a skill made again while they are read
/// can't pair one skill's text with another's package (Mobile's P2 on
/// #4965). `copied` runs right after the copy is taken (a test's seam).
/// The files are read as they are, before the package is tried (#8629): a
/// skill the Store's packer refuses (a made skill started only by its own
/// words, with no trigger or tool) still shows its files, and the refusal
/// comes back in the SHA-256's place, for the preview to say. Only the
/// packer's refusal does: a package it wrote that can't be read back is
/// this read's own error, as it is the send's ([`packed_bytes`]).
pub(crate) fn seen(
    folder: &Path,
    scratch: &Path,
    copied: impl FnOnce(),
) -> Result<(Result<String, String>, Vec<Value>), String> {
    let work = scratch.join(format!("lamp-seen-{}", std::process::id()));
    let _ = fs::remove_dir_all(&work);
    let read = (|| {
        let copy = prepared(folder, &work)?;
        copied();
        let files = shown(&copy)?;
        let packed = match lamp_skills::package::pack(&copy, &work.join("out")) {
            Ok(tar) => Ok(lamp_skills::package::sha256_hex(&packed_bytes(&tar)?)),
            Err(why) => Err(plain(why)),
        };
        Ok((packed, files))
    })();
    let _ = fs::remove_dir_all(&work);
    read
}

/// A `multipart/form-data` body: `file` (the package), then `author`,
/// `made_with` and `visibility` when given. The boundary and the body.
pub fn multipart(
    file_name: &str,
    tar: &[u8],
    author: Option<&str>,
    made_with: Option<&str>,
    visibility: Option<&str>,
) -> (String, Vec<u8>) {
    let boundary = format!("lamp-share-{:016x}", seed(tar));
    let mut body = Vec::with_capacity(tar.len() + 512);
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{file_name}\"\r\nContent-Type: application/x-tar\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(tar);
    body.extend_from_slice(b"\r\n");
    if let Some(author) = author {
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"author\"\r\n\r\n{author}\r\n"
            )
            .as_bytes(),
        );
    }
    if let Some(made_with) = made_with {
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"made_with\"\r\n\r\n{made_with}\r\n"
            )
            .as_bytes(),
        );
    }
    if let Some(visibility) = visibility {
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"visibility\"\r\n\r\n{visibility}\r\n"
            )
            .as_bytes(),
        );
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    (boundary, body)
}

/// A boundary that can't be in a package's bytes by chance: their hash.
fn seed(bytes: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

/// What a refusal from the Store says, never the key: `401` is the lamp
/// unknown to it; else its own reason, the most telling first
/// (`error_message`, then `error_code`, then the generic `message`), cut
/// short, or its status.
pub fn reason(status: u16, body: &[u8]) -> String {
    if status == 401 {
        return UNKNOWN_LAMP.to_owned();
    }
    let said = serde_json::from_slice::<Value>(body)
        .ok()
        .and_then(|value| {
            ["error_message", "error_code", "message", "error", "reason"]
                .iter()
                .find_map(|key| value.get(key).and_then(Value::as_str).map(str::to_owned))
                .or_else(|| {
                    value
                        .get("error")
                        .and_then(|error| error.get("message"))
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                })
        });
    match said
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
    {
        Some(text) => format!(
            "the Skills Store said: {}",
            text.chars().take(REASON_MOST).collect::<String>()
        ),
        None => format!("the Skills Store said no ({status})"),
    }
}

/// One shared skill as the app reads it: its id, name, version, the Store's
/// `review_status` and, when there is one, its `review_note`, `visibility`
/// and `visibility_note` (#5209).
pub fn row(entry: &Value) -> Option<Value> {
    let text = |key: &str| {
        entry
            .get(key)
            .and_then(|value| {
                value
                    .as_str()
                    .map(str::to_owned)
                    .or_else(|| value.as_u64().map(|n| n.to_string()))
            })
            .filter(|text| !text.is_empty())
    };
    let mut row = json!({
        "id": text("id")?,
        "name": text("name")?,
        "version": text("version").unwrap_or_default(),
        "review_status": text("review_status")?,
    });
    if let Some(note) = text("review_note") {
        row["review_note"] = json!(note.chars().take(REASON_MOST).collect::<String>());
    }
    keep_visibility(&mut row, entry);
    Some(row)
}

/// `row`'s `visibility` and `visibility_note` from `from`, when it has them:
/// the Store's words, as it said them.
fn keep_visibility(row: &mut Value, from: &Value) {
    for key in ["visibility", "visibility_note"] {
        if let Some(text) = from
            .get(key)
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
        {
            row[key] = json!(text.chars().take(REASON_MOST).collect::<String>());
        }
    }
}

/// The rows in `GET /skills/mine`'s answer, once [`answered`] has taken
/// its `data`: the list under `data` (the Store's page, with `total`), or a
/// list itself.
pub fn rows(answer: &Value) -> Vec<Value> {
    let list = answer.as_array().or_else(|| {
        ["skills", "items", "data"]
            .iter()
            .find_map(|key| answer.get(key)?.as_array())
    });
    list.map(|list| list.iter().filter_map(row).collect())
        .unwrap_or_default()
}

/// An id as the Store gives one: 1 to 64 letters, digits, `-` or `_`.
fn id(data: &Value) -> Result<String, String> {
    data.get("id")
        .and_then(|id| {
            id.as_str()
                .map(str::to_owned)
                .or_else(|| id.as_u64().map(|n| n.to_string()))
        })
        .filter(|id| {
            (1..=64).contains(&id.len())
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
        .ok_or_else(|| BAD_ID.to_owned())
}

/// One exchange with the Store: method, URL, an optional body with its
/// content type. Its status and body, or [`UNREACHED`].
type Exchange = (reqwest::Method, String, Option<(String, Vec<u8>)>);

/// Runs `exchange` on a thread of its own with its own runtime, so the
/// app's request waits on it as `skills.install` waits on the manage
/// helper, never longer than [`WITHIN`].
fn exchange(store: &Store, (method, url, body): Exchange) -> Result<(u16, Vec<u8>), String> {
    let key = store.key.clone();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| UNREACHED.to_owned())?;
        runtime.block_on(async move {
            let client = reqwest::Client::builder()
                .tls_backend_preconfigured(crate::beat::tls()?)
                .https_only(!cfg!(test))
                .redirect(reqwest::redirect::Policy::none())
                .timeout(WITHIN)
                .build()
                .map_err(|_| UNREACHED.to_owned())?;
            let mut request = client
                .request(method, &url)
                .header("authorization", format!("Bearer {key}"));
            if let Some((content_type, bytes)) = body {
                request = request.header("content-type", content_type).body(bytes);
            }
            let mut response = request.send().await.map_err(|_| UNREACHED.to_owned())?;
            let status = response.status().as_u16();
            let mut read = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(|_| UNREACHED.to_owned())? {
                read.extend_from_slice(&chunk);
                if read.len() > 1_048_576 {
                    break;
                }
            }
            Ok((status, read))
        })
    })
    .join()
    .unwrap_or_else(|_| Err(UNREACHED.to_owned()))
}

/// The Store's answer inside its envelope, `{"status": 1, "data": ...}`;
/// a refusal, by its HTTP status or by `"status": 0`, as [`reason`] says it.
fn answered(status: u16, body: &[u8]) -> Result<Value, String> {
    if !(200..300).contains(&status) {
        return Err(reason(status, body));
    }
    let answer: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    if answer.get("status").and_then(Value::as_i64) == Some(0) {
        return Err(reason(status, body));
    }
    Ok(match answer {
        Value::Object(mut fields) if fields.contains_key("data") => {
            fields.remove("data").unwrap_or(Value::Null)
        }
        other => other,
    })
}

/// What a share is told when no `sha256` names the package the owner saw.
pub const NOT_SEEN: &str = "show what would be sent first, then send that";
/// What a share is told when the skill changed after the owner saw it.
pub const CHANGED: &str = "the skill changed since you looked: look again before sending";

/// `skills.share {"name", "author"?, "sha256"}`: `{"sent": {"id", "name",
/// "version", "review_status"}}`, or why not. With `"preview": true`,
/// nothing is sent: `{"preview": {"name", "sha256", "files": [{"path",
/// "text"}]}}`, the text exactly as it would leave and the SHA-256 of the
/// package it would be, both from one copy of the skill, for the app to
/// show before Send. The files are read as they are (#8629): a skill the
/// Store's packer refuses still shows them, with `"sha256": null` and the
/// refusal in `pack_refused`, in the owner's language
/// ([`pack_refused_in`]); a package it wrote that can't be read back fails
/// the preview, as it fails a send. A send must name
/// that same SHA-256, so the lamp sends only the bytes the owner saw: none,
/// [`NOT_SEEN`]; another, as when the skill was made again since,
/// [`CHANGED`] (the Reviewer-lead's P2 on #4948). The package carries no
/// time (`lamp_skills::package`), so packing the same files again gives the
/// same bytes.
pub fn share(
    store: &Store,
    places: &crate::skills::Places,
    data: &Value,
    scratch: &Path,
    language: &str,
) -> Result<Value, String> {
    let name = name(data)?;
    let author = author(data)?;
    let visibility = visibility(data)?;
    let folder = shareable(places, &name)?;
    if data.get("preview").and_then(Value::as_bool) == Some(true) {
        let (packed, files) =
            seen(&folder, scratch, || {}).map_err(|why| in_language(why, language))?;
        let mut preview = json!({"name": name, "files": files});
        // The files as they are, whatever the Store's packer says of them
        // (#8629): refused, the preview still shows them, says why, and
        // names no package, so a send is refused as before. The told-only
        // refusal is the owner's own rule, not the packer's shape (#8610):
        // it refuses the preview too, in the owner's plain line.
        match packed {
            Ok(sha256) => preview["sha256"] = json!(sha256),
            Err(why) if why == SPEAKS_ON_ITS_OWN => return Err(in_language(why, language)),
            Err(why) => {
                preview["sha256"] = Value::Null;
                preview["pack_refused"] = json!(pack_refused_in(why, language));
            }
        }
        // The mode the owner named, and the lamp's line for it in the
        // owner's language, to be read before the yes; none named, none
        // said and none picked for the owner (#5209).
        match visibility {
            Some(mode) => {
                preview["visibility"] = json!(mode);
                preview["visibility_note"] = json!(visibility_note(mode, language));
            }
            None => preview["visibility"] = Value::Null,
        }
        return Ok(json!({ "preview": preview }));
    }
    let seen = data
        .get("sha256")
        .and_then(Value::as_str)
        .ok_or_else(|| NOT_SEEN.to_owned())?;
    let (file_name, tar) = pack(&folder, scratch).map_err(|why| in_language(why, language))?;
    if lamp_skills::package::sha256_hex(&tar) != seen {
        return Err(CHANGED.to_owned());
    }
    // A folder a computer pushed holds `.pushed.json` (a dot file: never in
    // the package); the upload says so beside `author`, in a field of its
    // own and not in `lamp-skill.json`, which the Store refuses a new key in.
    let made_with = fs::symlink_metadata(folder.join(lamp_skills::PUSHED_FROM))
        .is_ok_and(|file| file.is_file())
        .then_some(MADE_WITH_SDK);
    let (boundary, body) = multipart(&file_name, &tar, author.as_deref(), made_with, visibility);
    let (status, reply) = exchange(
        store,
        (
            reqwest::Method::POST,
            store.url("publish"),
            Some((format!("multipart/form-data; boundary={boundary}"), body)),
        ),
    )?;
    let answer = answered(status, &reply)?;
    let sent = answer.get("skill").unwrap_or(&answer);
    // Sent, but with no id the app could never take it back: say so.
    let mut sent_row = row(sent).ok_or_else(|| UNREAD.to_owned())?;
    // The Store says the mode and its line inside the skill or beside it.
    if sent_row.get("visibility").is_none() {
        keep_visibility(&mut sent_row, &answer);
    }
    if sent_row["name"] != json!(name) {
        sent_row["name"] = json!(name);
    }
    Ok(json!({ "sent": sent_row }))
}

/// `skills.shared {}`: `{"shares": [...]}`, this lamp's sent skills.
pub fn shared(store: &Store) -> Result<Value, String> {
    // The Store's largest page, newest first (Backend3 on #4570).
    let (status, reply) = exchange(
        store,
        (reqwest::Method::GET, store.url("mine?limit=100"), None),
    )?;
    Ok(json!({ "shares": rows(&answered(status, &reply)?) }))
}

/// `skills.visibility {"id", "visibility"}`: who can see a sent skill, changed
/// later (`PUT /api/v1/skills/<id>/visibility`, every version of it, no new
/// review). `{"visibility": {"id", "visibility", "visibility_note"?}}`, or
/// why not: the Store's `skill_not_found` for an id that is not this
/// lamp's, told as [`reason`] says it.
pub fn set_visibility(store: &Store, data: &Value) -> Result<Value, String> {
    let id = id(data)?;
    let mode = visibility(data)?.ok_or_else(|| NO_VISIBILITY.to_owned())?;
    let body = json!({ "visibility": mode }).to_string().into_bytes();
    let (status, reply) = exchange(
        store,
        (
            reqwest::Method::PUT,
            store.url(&format!("{id}/visibility")),
            Some(("application/json".to_owned(), body)),
        ),
    )?;
    let answer = answered(status, &reply)?;
    let mut said = json!({ "id": id, "visibility": mode });
    keep_visibility(&mut said, &answer);
    // The mode told is the one the Store holds, when it says one.
    Ok(json!({ "visibility": said }))
}

/// `skills.unshare {"id"}`: the sent skill taken back from the Store.
pub fn unshare(store: &Store, data: &Value) -> Result<Value, String> {
    let id = id(data)?;
    let (status, reply) = exchange(store, (reqwest::Method::DELETE, store.url(&id), None))?;
    answered(status, &reply)?;
    Ok(json!({ "unshared": id }))
}

#[cfg(test)]
mod tests;
