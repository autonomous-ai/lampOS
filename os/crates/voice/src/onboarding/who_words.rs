//! "Who you are" answered by the walk itself with the face photos on
//! (`PAI_FACE_ANGLES`, walk v1; the owner, 10 Dec). On lamp-0c89 at 15:3x
//! the model kept the turn: it greeted a name it knew from before ("Dạ,
//! chào Nam."), never said the heard name back, answered the room's talk
//! and the time, and the step looped until the app stopped it. Now each
//! spoken line while the step is open gets the walk's fixed line, no chat:
//! a name heard is said back ("I'll call you {name}. Is that right?"), one
//! yes in any language ends the step with it, a no asks again, and after
//! [`MOST_TRIES`] lines with no name the step ends `later`.
//!
//! Lines with no words never reach here (the second route holds them). The
//! name is personal: the journal gets the word count and whether a name was
//! found, never the words.

use crate::language::Language;

/// Lines with words and no name (or a no to the name said back) before the
/// step ends `later`.
pub const MOST_TRIES: u8 = 3;

/// The longest name read, in words.
const MOST_NAME_WORDS: usize = 3;

/// The read-back, `{name}` filled in.
pub const READ_BACK: &str = "I'll call you {name}. Is that right?";
/// Asked again after a line with no name, or a no to the read-back.
pub const AGAIN: &str = "Sorry, I didn't catch your name. What should I call you?";
/// Said as the yes ends the step, `{name}` filled in.
pub const NICE: &str = "Nice to meet you, {name}.";
/// Said as the step ends `later` after [`MOST_TRIES`].
pub const LATER: &str = "That's okay, we can do your name later in the app.";

/// The lines in Vietnamese, Japanese, Chinese, Korean, French and Danish.
#[rustfmt::skip]
pub const LINES: [(&str, [&str; 7]); 4] = [
    (READ_BACK, [
        "Mình gọi bạn là {name}, đúng không?",
        "{name}さんとお呼びしますね。合っていますか？",
        "我叫你{name}，对吗？",
        "{name}님이라고 부를게요. 맞나요?",
        "Je vous appelle {name}, c'est bien ça ?",
        "Jeg kalder dig {name}. Er det rigtigt?",
        "Te llamaré {name}. ¿Está bien?",
    ]),
    (AGAIN, [
        "Xin lỗi, mình chưa nghe rõ tên. Mình nên gọi bạn là gì?",
        "すみません、お名前が聞き取れませんでした。何とお呼びすればいいですか？",
        "抱歉，我没听清你的名字。我该怎么称呼你？",
        "죄송해요, 이름을 잘 못 들었어요. 뭐라고 불러 드릴까요?",
        "Pardon, je n'ai pas bien entendu votre nom. Comment dois-je vous appeler ?",
        "Undskyld, jeg fangede ikke dit navn. Hvad skal jeg kalde dig?",
        "Perdona, no entendí tu nombre. ¿Cómo debo llamarte?",
    ]),
    (NICE, [
        "Rất vui được gặp {name}.",
        "{name}さん、よろしくお願いします。",
        "很高兴认识你，{name}。",
        "{name}님, 만나서 반가워요.",
        "Ravi de vous rencontrer, {name}.",
        "Rart at møde dig, {name}.",
        "Encantada de conocerte, {name}.",
    ]),
    (LATER, [
        "Không sao, mình làm phần tên sau trong ứng dụng nhé.",
        "大丈夫です。お名前はあとでアプリから設定できます。",
        "没关系，名字可以稍后在应用里设置。",
        "괜찮아요. 이름은 나중에 앱에서 설정할 수 있어요.",
        "Ce n'est pas grave, on fera votre nom plus tard dans l'application.",
        "Det er helt fint, vi tager dit navn senere i appen.",
        "No pasa nada, podemos poner tu nombre más tarde en la app.",
    ]),
];

fn column(language: Language) -> usize {
    match language {
        Language::Vietnamese => 0,
        Language::Japanese => 1,
        Language::Chinese => 2,
        Language::Korean => 3,
        Language::French => 4,
        Language::Danish => 5,
        Language::Spanish => 6,
    }
}

/// `english`, one of [`LINES`], in `language`, `{name}` filled.
pub fn line(language: Option<Language>, english: &str, name: &str) -> String {
    let said = language
        .and_then(|language| {
            LINES
                .iter()
                .find(|(line, _)| *line == english)
                .map(|(_, words)| words[column(language)])
        })
        .unwrap_or(english);
    said.replace("{name}", name)
}

/// What the walk answers a line with, and what it did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// A name heard: said back, asked yes.
    ReadBack(String),
    /// A yes to the name said back: the step ends done with it.
    Confirmed(String),
    /// No name (or a no to the read-back): asked again.
    Again,
    /// [`MOST_TRIES`] lines with no name: the step ends `later`.
    Later,
}

/// The step's state across its lines: the name said back, the tries.
#[derive(Clone, Default, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Turns {
    said_back: Option<String>,
    tries: u8,
}

impl Turns {
    /// The walk's answer to the person's `line`, read in `language`;
    /// `yes`/`no` the walk's own reading of it (any language).
    pub fn answer(
        &mut self,
        line: &str,
        language: Option<Language>,
        yes: bool,
        no: bool,
    ) -> Answer {
        if let Some(name) = self.said_back.clone() {
            if yes && !no {
                self.said_back = None;
                self.tries = 0;
                return Answer::Confirmed(name);
            }
            if no && name_in(line, language).is_none() {
                self.said_back = None;
                return self.no_name();
            }
        }
        match name_in(line, language) {
            Some(name) => {
                self.said_back = Some(name.clone());
                Answer::ReadBack(name)
            }
            None => self.no_name(),
        }
    }

    /// The name said back, if one awaits its yes.
    pub fn said_back(&self) -> Option<&str> {
        self.said_back.as_deref()
    }

    /// The name said back turned down elsewhere (the app's `wrong`): as a
    /// spoken no, it counts as a try and asks again, or ends `later`.
    pub fn turned_down(&mut self) -> Answer {
        self.said_back = None;
        self.no_name()
    }

    fn no_name(&mut self) -> Answer {
        self.tries = self.tries.saturating_add(1);
        if self.tries >= MOST_TRIES {
            *self = Self::default();
            Answer::Later
        } else {
            Answer::Again
        }
    }
}

/// What leads a name in a line, lower-cased, per language (English always).
const LEADS: &[&str] = &[
    "my name is ",
    "my name's ",
    "name is ",
    "call me ",
    "i'm ",
    "i am ",
    "it's ",
    "this is ",
    // Vietnamese
    "tên mình là ",
    "mình tên là ",
    "tôi tên là ",
    "tên tôi là ",
    "em tên là ",
    "tên em là ",
    "anh tên là ",
    "chị tên là ",
    "tên là ",
    "gọi mình là ",
    "gọi tôi là ",
    "gọi em là ",
    "gọi là ",
    "mình là ",
    "tôi là ",
    "em là ",
    // French
    "je m'appelle ",
    "je m’appelle ",
    "appelle-moi ",
    "appelez-moi ",
    "moi c'est ",
    "je suis ",
    "c'est ",
    // Danish
    "jeg hedder ",
    "mit navn er ",
    "kald mig ",
    "jeg er ",
    // Korean
    "제 이름은 ",
    "내 이름은 ",
    "저는 ",
    "나는 ",
];

/// Leads written with no space after them (Chinese, Japanese).
const LEADS_JOINED: &[&str] = &[
    "我的名字是",
    "我叫",
    "叫我",
    "我是",
    "私の名前は",
    "名前は",
    "わたしは",
    "私は",
    "僕は",
    "俺は",
];

/// What ends a name in those languages.
const TAILS: &[&str] = &[
    "と申します",
    "といいます",
    "です",
    "입니다",
    "이에요",
    "예요",
    "이요",
    "요",
    "吧",
    "啊",
    "呀",
];

/// Words that are never a name by themselves: fillers, yes and no, and the
/// small words of a sentence (so the room's talk is not read as one).
const NOT_NAMES: &[&str] = &[
    "yes", "yeah", "no", "ok", "okay", "um", "uh", "hmm", "hello", "hi", "hey", "what", "the", "a",
    "it", "is", "and", "so", "well", "please", "thanks", "sorry", "dạ", "vâng", "ừ", "ờ", "à",
    "ơi", "đúng", "không", "có", "được", "rồi", "luôn", "đây", "đó", "này", "kia", "gì", "sao",
    "nào", "nhé", "nha", "ạ", "vậy", "thế", "đi", "chưa", "bao", "nhiêu", "ai", "là", "mình",
    "tôi", "bạn", "em", "anh", "chị", "nó", "cái", "oui", "non", "bonjour", "merci", "ja", "nej",
    "hej", "tak",
];

/// The name in `line`, if one: after a lead ("my name is …", "tên mình là
/// …", "我叫…", "je m'appelle …"), or the whole line of one or two words
/// that are not everyday words. At most [`MOST_NAME_WORDS`] words, each
/// word's first letter up for a Latin script.
pub fn name_in(line: &str, language: Option<Language>) -> Option<String> {
    let _ = language;
    let trimmed = line.trim();
    if trimmed.chars().any(|c| c.is_ascii_digit()) || trimmed.ends_with('?') {
        return None;
    }
    let lower = trimmed.to_lowercase();
    let after = LEADS
        .iter()
        .filter_map(|lead| lower.find(lead).map(|at| at + lead.len()))
        .chain(
            LEADS_JOINED
                .iter()
                .filter_map(|lead| lower.find(lead).map(|at| at + lead.len())),
        )
        .min();
    let (rest, led) = match after {
        // `lower` keeps `trimmed`'s byte offsets only when lower-casing
        // kept each character's length; else read the lower-cased text.
        Some(at) if lower.len() == trimmed.len() => (&trimmed[at..], true),
        Some(at) => (&lower[at..], true),
        None => (trimmed, false),
    };
    let clause: String = rest
        .chars()
        .take_while(|c| {
            !matches!(
                c,
                '.' | ',' | '!' | '?' | ';' | '。' | '、' | '，' | '！' | '？'
            )
        })
        .collect();
    let mut clause = clause.trim().to_owned();
    for tail in TAILS {
        if let Some(cut) = clause.strip_suffix(tail) {
            clause = cut.trim().to_owned();
        }
    }
    let words: Vec<&str> = clause.split_whitespace().collect();
    if words.is_empty() {
        return None;
    }
    let spaced = words.len() > 1 || clause.chars().any(|c| c.is_ascii_alphabetic());
    let most = if led { MOST_NAME_WORDS } else { 2 };
    if words.len() > most {
        return None;
    }
    if !spaced && clause.chars().count() > 6 {
        return None;
    }
    if words
        .iter()
        .any(|word| NOT_NAMES.contains(&word.to_lowercase().as_str()) || word.chars().count() > 20)
    {
        return None;
    }
    if !words
        .iter()
        .all(|word| word.chars().any(char::is_alphabetic))
    {
        return None;
    }
    Some(
        words
            .iter()
            .map(|word| {
                let mut chars = word.chars();
                chars.next().map_or_else(String::new, |first| {
                    first.to_uppercase().chain(chars).collect()
                })
            })
            .collect::<Vec<_>>()
            .join(" "),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_read_after_a_lead_or_alone() {
        let vi = Some(Language::Vietnamese);
        assert_eq!(name_in("Mình tên là Lamp", vi).as_deref(), Some("Lamp"));
        assert_eq!(
            name_in("Tên tôi là Hoàng Phương.", vi).as_deref(),
            Some("Hoàng Phương")
        );
        assert_eq!(name_in("phương", vi).as_deref(), Some("Phương"));
        assert_eq!(
            name_in("My name is Walter.", None).as_deref(),
            Some("Walter")
        );
        assert_eq!(
            name_in("Je m'appelle Léa.", Some(Language::French)).as_deref(),
            Some("Léa")
        );
        assert_eq!(
            name_in("我叫小明", Some(Language::Chinese)).as_deref(),
            Some("小明")
        );
        assert_eq!(
            name_in("私は田中です", Some(Language::Japanese)).as_deref(),
            Some("田中")
        );
        assert_eq!(
            name_in("제 이름은 민수입니다", Some(Language::Korean)).as_deref(),
            Some("민수")
        );
    }

    #[test]
    fn the_rooms_talk_is_no_name() {
        let vi = Some(Language::Vietnamese);
        for line in [
            "Bao nhiêu đây.",
            "New luôn.",
            "Em cứ web ngồi sao nó được shop đó.",
            "Chẳng giảm như đó. A phố lock rồi đơn vị thì Stop",
            "Như là nó không có chập được lên không không tưới sao?",
            "Dạ.",
            "Vâng.",
            "What time is it?",
        ] {
            assert_eq!(name_in(line, vi), None, "{line}");
        }
    }

    #[test]
    fn a_name_is_said_back_and_one_yes_ends_it() {
        let vi = Some(Language::Vietnamese);
        let mut turns = Turns::default();
        assert_eq!(
            turns.answer("Mình tên là Phương", vi, false, false),
            Answer::ReadBack("Phương".into())
        );
        assert_eq!(
            turns.answer("Đúng rồi", vi, true, false),
            Answer::Confirmed("Phương".into())
        );
        assert_eq!(
            line(vi, READ_BACK, "Phương"),
            "Mình gọi bạn là Phương, đúng không?"
        );
    }

    #[test]
    fn a_no_asks_again_and_three_tries_end_it_later() {
        let vi = Some(Language::Vietnamese);
        let mut turns = Turns::default();
        assert_eq!(
            turns.answer("Lamp.", vi, false, false),
            Answer::ReadBack("Lamp".into())
        );
        assert_eq!(turns.answer("Không phải.", vi, false, true), Answer::Again);
        assert_eq!(
            turns.answer("Bao nhiêu đây.", vi, false, false),
            Answer::Again
        );
        assert_eq!(turns.answer("New luôn.", vi, false, false), Answer::Later);
        // Begun again after.
        assert_eq!(
            turns.answer("Phương", vi, false, false),
            Answer::ReadBack("Phương".into())
        );
    }

    #[test]
    fn a_new_name_after_the_read_back_is_said_back() {
        let mut turns = Turns::default();
        assert_eq!(
            turns.answer("Tom", None, false, false),
            Answer::ReadBack("Tom".into())
        );
        assert_eq!(
            turns.answer("No, my name is Tim", None, false, true),
            Answer::ReadBack("Tim".into())
        );
    }

    #[test]
    fn every_line_has_its_six_languages() {
        for (english, words) in LINES {
            for said in words {
                assert_eq!(
                    english.contains("{name}"),
                    said.contains("{name}"),
                    "{said}"
                );
            }
        }
    }
}
