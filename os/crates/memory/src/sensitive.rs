//! Keep sensitive details and other people's names out of session habits.
use unicode_normalization::UnicodeNormalization;

/// The sentence's words in NFC (`đ` kept: "đó" is not "dó"), lower-cased
/// when `lower`, split at hyphens too ("gluten-free"), punctuation off
/// their ends, a curly apostrophe made straight.
fn split(sentence: &str, lower: bool) -> Vec<String> {
    let text: String = if lower {
        sentence.nfc().flat_map(char::to_lowercase).nfc().collect()
    } else {
        sentence.nfc().collect()
    };
    text.replace(['\u{2019}', '\u{2018}'], "'")
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | ':' | '-' | '/'))
        .map(|word| word.trim_matches(|c: char| !c.is_alphanumeric() && c != '\''))
        .map(|word| word.trim_matches('\''))
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Words of health, medicine, money or another person: a sentence with one
/// is never kept by a rule ("I love my wife's cooking", "I hate my
/// medicine", "I like saving money", "tôi thích tiền").
const SENSITIVE: &[&str] = &[
    // Health and medicine.
    "allergy",
    "allergic",
    "allergies",
    "vegetarian",
    "vegan",
    "pescatarian",
    "diet",
    "dieting",
    "medicine",
    "medicines",
    "medication",
    "medications",
    "pill",
    "pills",
    "drug",
    "drugs",
    "doctor",
    "doctors",
    "hospital",
    "clinic",
    "therapy",
    "therapist",
    "sick",
    "illness",
    "disease",
    "pain",
    "diabetes",
    "cancer",
    "pregnant",
    "pregnancy",
    "depression",
    "anxiety",
    "surgery",
    "treatment",
    "health",
    "symptom",
    "symptoms",
    "injury",
    "vaccine",
    "insulin",
    "gluten",
    "lactose",
    "intolerant",
    "weight",
    "dị",
    "ứng",
    "chay",
    "thuốc",
    "bệnh",
    "viện",
    "bác",
    "sĩ",
    "ốm",
    "đau",
    "khám",
    "sức",
    "khỏe",
    "khoẻ",
    "tiểu",
    "đường",
    "ung",
    "thư",
    "bầu",
    "trị",
    "kiêng",
    // Money.
    "money",
    "salary",
    "debt",
    "debts",
    "loan",
    "loans",
    "bank",
    "mortgage",
    "rent",
    "dollars",
    "dollar",
    "income",
    "tax",
    "taxes",
    "invest",
    "investing",
    "stocks",
    "crypto",
    "bitcoin",
    "tiền",
    "lương",
    "nợ",
    "vay",
    "ngân",
    "hàng",
    "đầu",
    "tư",
    "thuế",
    "chứng",
    "khoán",
    // Another person.
    "wife",
    "husband",
    "partner",
    "girlfriend",
    "boyfriend",
    "mom",
    "mum",
    "mother",
    "dad",
    "father",
    "parents",
    "son",
    "daughter",
    "kid",
    "kids",
    "children",
    "child",
    "baby",
    "brother",
    "sister",
    "friend",
    "friends",
    "boss",
    "colleague",
    "coworker",
    "neighbor",
    "neighbour",
    "family",
    "grandma",
    "grandpa",
    "grandmother",
    "grandfather",
    "aunt",
    "uncle",
    "cousin",
    "he",
    "she",
    "him",
    "her",
    "his",
    "hers",
    "they",
    "their",
    "them",
    "name",
    "named",
    "person",
    "people",
    "guy",
    "girl",
    "man",
    "woman",
    "vợ",
    "chồng",
    "mẹ",
    "bố",
    "ba",
    "má",
    "cha",
    "con",
    "bạn",
    "sếp",
    "người",
    "yêu",
    "anh",
    "chị",
    "ông",
    "bà",
    "cô",
    "chú",
    "dì",
    "cậu",
    "họ",
    "nó",
    "gia",
    "đình",
    "tên",
];

/// Whether the sentence names health, medicine, money or another person.
/// Each word is read with a trailing "'s" off too, so a possessive of a
/// person word ("my boss's jokes", "my sister's cooking") counts as the
/// word. "yêu thích" (favourite) is not "người yêu" (a partner): a
/// favourite's own words are read without it.
fn sensitive(words: &[&str]) -> bool {
    let mut words = words.to_vec();
    if let Some(at) = words.windows(2).position(|pair| pair == ["yêu", "thích"]) {
        words.drain(at..at + 2);
    }
    words.iter().any(|word| {
        let bare = word.strip_suffix("'s").unwrap_or(word);
        SENSITIVE.contains(word) || SENSITIVE.contains(&bare)
    })
}

/// [`sensitive`] of a whole text, split as a heard sentence is: whether
/// it names health, money or another person (a session note's habits,
/// `Days::note_habits`, #9425). A capitalised word after the first counts
/// as a name ([`names_someone`]): "Calls Linh every Sunday" is left out.
/// So is a place or a day ("Saltmarsh", "Sunday"): safety over recall, a
/// habit is told at every open and must never carry another person.
pub(crate) fn sensitive_text(text: &str) -> bool {
    let words = split(text, true);
    let heard = split(text, false);
    sensitive(&words.iter().map(String::as_str).collect::<Vec<_>>())
        || names_someone(heard.get(1..).unwrap_or_default())
}

/// Whether the object, as heard, holds a capitalised word other than the
/// person's own "I": a name ("I can't stand Tom", "tôi ghét Lan"). The
/// caller leaves out the sentence's first word, capitalised as heard. A
/// capitalised food or brand ("I love Pepsi") is dropped as well: the rule
/// cannot tell a brand from a person, and another person is never kept.
fn names_someone(object: &[String]) -> bool {
    object.iter().any(|word| {
        let lower = word.to_lowercase();
        let own = lower == "i" || lower.starts_with("i'");
        !own && word.chars().next().is_some_and(char::is_uppercase)
    })
}
