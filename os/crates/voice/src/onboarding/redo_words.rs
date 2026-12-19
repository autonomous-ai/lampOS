//! What a `redo_setup` names, in any language the lamp speaks (English,
//! Vietnamese, Japanese, Chinese, Korean, French, Danish, Spanish): the walk's steps
//! by the words people use for them, and the whole walk by its own words
//! ("the whole setup", "toàn bộ", "từ đầu", "처음부터", "从头", "depuis le
//! début", "forfra", "desde el principio").
//!
//! On lamp-0c89 on 9 Dec (10:35-10:36, Vietnamese) the tester asked to redo
//! the whole setup; the model called `redo_setup` six times with no step or
//! with "chỗ ngồi" ("the seat"), each was refused, and the lamp asked which
//! step again and again. The person's own heard words said it.
//!
//! Each language is read every time, whatever the lamp's setting: the
//! person may say it in another language than the one set, and no word here
//! means a step or the whole walk in two of them. A word is found as its
//! script is written: Latin and Vietnamese words whole, Korean at the start
//! of a word (its endings join it: "이름을"), Japanese and Chinese anywhere
//! (no spaces).
use super::Step;

/// The words for each step that may be redone on its own. Privacy is never
/// here: it is redone only with the whole walk. Words that hold a whole-walk
/// word are left out: Vietnamese "đầu" (head) is in "từ đầu" (from the
/// start), Chinese 头 in 从头, Japanese 頭 in 頭から.
const STEP_WORDS: &[(Step, &[&str])] = &[
    (
        Step::WhereYouSit,
        &[
            // English
            "where you sit",
            "where i sit",
            "where to sit",
            "my seat",
            "seat",
            "sitting",
            // Vietnamese
            "chỗ ngồi",
            "vị trí ngồi",
            "nơi ngồi",
            "ngồi ở đâu",
            "ngồi đâu",
            // Japanese
            "座る場所",
            "座る位置",
            "座席",
            "席",
            // Chinese
            "座位",
            "坐的位置",
            "坐哪",
            "坐在哪",
            // Korean
            "자리",
            "앉는 곳",
            "앉는 위치",
            // French
            "où je m'assois",
            "où je m'assieds",
            "où je suis assis",
            "où je suis assise",
            "ma place",
            // Danish
            "hvor jeg sidder",
            "hvor du sidder",
            "min plads",
            "siddeplads",
            // Spanish
            "dónde me siento",
            "donde me siento",
            "mi sitio",
            "mi asiento",
            "asiento",
        ],
    ),
    (
        Step::WhoYouAre,
        &[
            "who you are",
            "who i am",
            "my name",
            "name",
            "my face",
            "face",
            "tên",
            "khuôn mặt",
            "gương mặt",
            "tôi là ai",
            "bạn là ai",
            "名前",
            "顔",
            "名字",
            "脸",
            "面孔",
            "我是谁",
            "이름",
            "얼굴",
            "qui je suis",
            "mon nom",
            "nom",
            "visage",
            "hvem jeg er",
            "mit navn",
            "navn",
            "navnet",
            "ansigt",
            "ansigtet",
            "quién soy",
            "quien soy",
            "mi nombre",
            "nombre",
            "mi cara",
            "cara",
        ],
    ),
    (
        Step::Touch,
        &[
            "touch",
            "pet",
            "pat",
            "chạm",
            "xoa đầu",
            "vuốt đầu",
            "sờ đầu",
            "タッチ",
            "なでる",
            "撫でる",
            "触る",
            "触摸",
            "摸头",
            "抚摸",
            "터치",
            "쓰다듬",
            "만지",
            "toucher",
            "caresse",
            "caresser",
            "berøring",
            "røre",
            "klappe",
            "tocar",
            "toque",
            "caricia",
            "acariciar",
        ],
    ),
    (
        Step::HowYouSound,
        &[
            "how you sound",
            "how i sound",
            "voice",
            "giọng",
            "giọng nói",
            "声",
            "声音",
            "목소리",
            "voix",
            "stemme",
            "stemmen",
            "voz",
            "mi voz",
        ],
    ),
];

/// Words for the whole walk again, in each language. Never "all" alone in
/// English (it is in too much), nor Korean 다 (it starts 다시, "again").
const WHOLE_WORDS: &[&str] = &[
    // English
    "the whole setup",
    "whole setup",
    "whole set up",
    "whole thing",
    "whole walk",
    "entire setup",
    "everything",
    "all of it",
    "it all",
    "all again",
    "all over again",
    "all the steps",
    "all steps",
    "every step",
    "from the start",
    "from the beginning",
    "from scratch",
    "start over",
    "start again",
    "the setup again",
    "setup again",
    "set up again",
    "redo the setup",
    "redo setup",
    // Vietnamese
    "toàn bộ",
    "tất cả",
    "từ đầu",
    "làm lại hết",
    "lại hết",
    "mọi bước",
    "các bước",
    "cài đặt lại",
    "cài lại",
    "thiết lập lại",
    "làm lại cài đặt",
    // Japanese
    "全部",
    "最初から",
    "初めから",
    "はじめから",
    "一から",
    "すべて",
    "全て",
    "全体",
    "頭から",
    "設定をやり直",
    "セットアップをやり直",
    // Chinese
    "从头",
    "從頭",
    "重新开始",
    "重新開始",
    "所有步骤",
    "整个",
    "整個",
    "重新设置",
    "重新設置",
    // Korean
    "전부",
    "모두",
    "처음부터",
    "전체",
    "모든 단계",
    "설정을 다시",
    "설정 다시",
    // French
    "tout",
    "tout recommencer",
    "depuis le début",
    "du début",
    "à zéro",
    "toute la configuration",
    "toutes les étapes",
    "la configuration",
    // Danish
    "det hele",
    "alt",
    "alt sammen",
    "forfra",
    "fra start",
    "fra begyndelsen",
    "alle trin",
    "hele opsætningen",
    "opsætningen igen",
    // Spanish
    "todo",
    "todo de nuevo",
    "desde el principio",
    "desde cero",
    "empezar de nuevo",
    "toda la configuración",
    "todos los pasos",
    "la configuración otra vez",
];

/// A line lower case, each mark a space, one space between words and one
/// at each end, so a whole word is found by its spaces.
fn plain(text: &str) -> String {
    let mut line = String::from(" ");
    for word in text
        .replace('\u{2019}', "'")
        .split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .map(|word| word.trim_matches('\''))
        .filter(|word| !word.is_empty())
    {
        line.push_str(&word.to_lowercase());
        line.push(' ');
    }
    line
}

/// Japanese and Chinese letters: their words are found anywhere.
fn unspaced(c: char) -> bool {
    matches!(c,
        '\u{3040}'..='\u{30ff}' // hiragana, katakana
        | '\u{3400}'..='\u{4dbf}'
        | '\u{4e00}'..='\u{9fff}')
}

fn hangul(c: char) -> bool {
    matches!(c, '\u{ac00}'..='\u{d7a3}' | '\u{1100}'..='\u{11ff}' | '\u{3130}'..='\u{318f}')
}

/// Where `word` is in `line` (as [`plain`] makes it), found as its script
/// is written; the byte range of the match.
fn find(line: &str, word: &str) -> Option<(usize, usize)> {
    let first = word.chars().next()?;
    if unspaced(first) {
        return line.find(word).map(|at| (at, at + word.len()));
    }
    if hangul(first) {
        let start = format!(" {word}");
        return line.find(&start).map(|at| (at + 1, at + start.len()));
    }
    let whole = format!(" {word} ");
    line.find(&whole).map(|at| (at + 1, at + whole.len() - 1))
}

/// `line` with each of `words` blanked out where found.
fn without(line: &str, words: &[&str]) -> String {
    let mut rest = line.to_owned();
    for word in words {
        while let Some((start, end)) = find(&rest, word) {
            rest.replace_range(start..end, &" ".repeat(end - start));
        }
    }
    rest
}

/// Whether `text` asks for the whole walk in any of the lamp's languages.
pub(crate) fn whole_walk(text: &str) -> bool {
    let line = plain(text);
    WHOLE_WORDS.iter().any(|word| find(&line, word).is_some())
}

/// The steps `text` names, by their words in any of the lamp's languages,
/// in the walk's own order, each once. The whole walk's words are taken
/// out first, so "từ đầu" names no head.
pub(crate) fn steps_named(text: &str) -> Vec<Step> {
    let line = without(&plain(text), WHOLE_WORDS);
    STEP_WORDS
        .iter()
        .filter(|(_, words)| words.iter().any(|word| find(&line, word).is_some()))
        .map(|(step, _)| *step)
        .collect()
}

/// A step's localised name as the model may give it to `redo_setup` or
/// `setup_step` ("chỗ ngồi", "이름", "visage"): exactly one step named
/// and no whole-walk word beside it.
pub(crate) fn step_said(text: &str) -> Option<Step> {
    if whole_walk(text) {
        return None;
    }
    match steps_named(text).as_slice() {
        [step] => Some(*step),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_whole_walk_is_heard_in_each_language() {
        for said in [
            "Lamp, redo the whole setup, from the start.",
            "Let's start over.",
            "Làm lại toàn bộ cài đặt đi.",
            "Cài đặt lại từ đầu nhé.",
            "làm lại hết",
            "最初からやり直して",
            "全部やり直して",
            "从头再来一遍",
            "全部重新设置",
            "처음부터 다시 해줘",
            "전부 다시 해 주세요",
            "On recommence depuis le début.",
            "Refais tout.",
            "Lad os tage det hele forfra.",
        ] {
            assert!(whole_walk(said), "{said}");
            assert!(
                steps_named(said).is_empty(),
                "{said}: {:?}",
                steps_named(said)
            );
        }
    }

    #[test]
    fn one_step_is_heard_in_each_language() {
        for (said, step) in [
            ("Redo the touch step.", Step::Touch),
            ("Làm lại bước chỗ ngồi.", Step::WhereYouSit),
            ("chỗ ngồi", Step::WhereYouSit),
            ("Làm lại phần tên của tôi.", Step::WhoYouAre),
            ("Làm lại bước chạm.", Step::Touch),
            ("名前をもう一度", Step::WhoYouAre),
            ("再做一次触摸", Step::Touch),
            ("이름을 다시 해줘", Step::WhoYouAre),
            ("자리 다시", Step::WhereYouSit),
            ("Refais l'étape du visage.", Step::WhoYouAre),
            ("Gør stemmen igen.", Step::HowYouSound),
        ] {
            assert_eq!(steps_named(said), [step], "{said}");
            assert_eq!(step_said(said), Some(step), "{said}");
            assert!(!whole_walk(said), "{said}");
        }
    }

    #[test]
    fn nothing_is_heard_in_a_line_that_names_neither() {
        for said in [
            "",
            "Redo it.",
            "Làm lại đi.",
            "다시 해줘",
            "Again please.",
            "dance",
        ] {
            assert!(!whole_walk(said), "{said}");
            assert!(steps_named(said).is_empty(), "{said}");
            assert_eq!(step_said(said), None, "{said}");
        }
        // "Từ đầu" names no head, 다시 is no 다, a name holding a word is none.
        assert!(steps_named("từ đầu").is_empty());
        assert!(steps_named("Namely, redo it").is_empty());
    }
}
