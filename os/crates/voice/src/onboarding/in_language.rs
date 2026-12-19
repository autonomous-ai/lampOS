//! The walk in the owner's language (#4473 (b), `docs/onboarding.md`, "The
//! owner's language"). English never comes here: its rules and lines are
//! the walk's own, byte for byte. For Vietnamese, Japanese, Chinese, Korean,
//! French, Danish and Spanish ([`crate::language::Language`]):
//! - what the person says is read by the same rules English is read by
//!   (a yes, a no, the hello's answer, a question that is no answer, the
//!   quiet hours), from each language's own words ([`Lexicon`]): whole words
//!   in Vietnamese, French, Danish and Spanish, the start of a word in Korean, whose endings join the
//!   word, and anywhere in the line in Japanese and Chinese, which have no
//!   spaces;
//! - the walk's fixed lines keep their English note around them, the
//!   instruction to the model, and each quoted line in it is said in the
//!   language ([`said`], [`LINES`]). The call name stays "Lamp", written so.
//!
//! A quoted line not in [`LINES`] (an edited skill file) stays English.
use crate::language::Language;

/// What a line says, as the walk's rules read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Reading {
    /// A yes, with no no word.
    pub(super) agrees: bool,
    /// A no word.
    pub(super) refuses: bool,
    /// A name told.
    pub(super) names_someone: bool,
    /// A yes beside a greeting, with no no.
    pub(super) hello_yes: bool,
    /// About the hello, with a yes or a no in it.
    pub(super) about_hello: bool,
    /// A greeting.
    pub(super) greets: bool,
    /// Asking to hear it again.
    pub(super) again: bool,
    /// A question mark.
    pub(super) asks: bool,
    /// No words at all.
    pub(super) empty: bool,
    /// Hours named, in any words.
    pub(super) names_hours: bool,
    /// An answer about the hours to keep quiet: a time, or none.
    pub(super) quiet_hours: bool,
    /// A short line's strict yes or no: never one that puts it off or asks.
    pub(super) yes_or_no: Option<bool>,
    /// A maybe, a filler or a "let me think": no answer yet (English has
    /// none here; its own rules keep such lines out).
    pub(super) puts_off: bool,
    /// Once the hello is asked, this line's yes or no answers it: in
    /// English a short line or one opening with a firm yes or no (#4480); in
    /// the owner's language a short, strict yes or no (#4506).
    pub(super) answers_hello: bool,
    /// The line asks the hello back or puts it off: never its answer.
    pub(super) holds_hello: bool,
}

/// How a language's words are found in a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Found {
    /// Whole words, or whole runs of words (Vietnamese).
    Whole,
    /// At the start of a word: Korean's endings join the word ("밤에").
    WordStart,
    /// Anywhere: Japanese and Chinese have no spaces.
    Anywhere,
}

/// One language's words for the walk's rules, each list as its English
/// counterpart in `onboarding.rs` is used.
struct Lexicon {
    found: Found,
    /// [`super::YES`]: a yes for `agrees`.
    yes: &'static [&'static str],
    /// [`super::NO`].
    no: &'static [&'static str],
    /// [`super::YES_PHRASES`]: a yes that holds a no word.
    yes_phrases: &'static [&'static str],
    /// `yes_or_no`'s yes: no word that is also a polite refusal. A whole
    /// word in Vietnamese and Korean; in Japanese and Chinese only where it
    /// opens the line.
    strict_yes: &'static [&'static str],
    /// A maybe, a filler, a "wait" or a "but": the line is no answer, to the
    /// consents or the hello, whatever yes it holds (Reviewer-three's P1 on
    /// #4506).
    put_off: &'static [&'static str],
    /// The put-offs that are a "but": a strict no after one is a clear no,
    /// at any length ("고마워, 하지만 안 해도 돼", a Korean commenter's note
    /// on #4473). Korean only.
    but: &'static [&'static str],
    /// What may go with a bare yes and nothing else: a politeness ending,
    /// "please" or "thanks" ([`Lexicon::bare_yes`]).
    polite: &'static [&'static str],
    /// What makes a line a question without its mark, found as written in
    /// the plain line: zh 吗, 呢; a ja か ending a phrase; a ko 까요, 나요.
    question: &'static [&'static str],
    /// `yes_or_no`'s no.
    strict_no: &'static [&'static str],
    /// The words of a line about the hello ("hello", "hi", "greet").
    hello: &'static [&'static str],
    /// A greeting, longest first: taken out before a yes or a time is read.
    greet: &'static [&'static str],
    /// Asking to hear it again: taken out before a yes or a no is read.
    again: &'static [&'static str],
    /// Words that hold a no word but are none: taken out first.
    ignore: &'static [&'static str],
    /// `names_a_time`'s words: a part of the day, "after", "before", and an
    /// hour with its own "o'clock" (ten o'clock, 十時, 十点, 열 시).
    when: &'static [&'static str],
    /// `names_hours`' "quiet", "hour", "hours".
    quiet: &'static [&'static str],
    /// What tells a name: "my name is", "call me", "I'm".
    name_marks: &'static [&'static str],
    /// [`super::NOT_A_NAME`] and [`super::NOT_A_NAME_ALONE`].
    not_a_name: &'static [&'static str],
    /// The most words (letters in Japanese and Chinese) of a strict yes or no.
    short_answer: usize,
    /// The most words (letters) of a name said alone.
    short_name: usize,
}

const VIETNAMESE: Lexicon = Lexicon {
    found: Found::Whole,
    yes: &[
        "có",
        "vâng",
        "dạ",
        "ừ",
        "ờ",
        "được",
        "ok",
        "okay",
        "oke",
        "đồng ý",
        "đúng",
        "chắc chắn",
        "tất nhiên",
        "ổn",
    ],
    no: &["không", "ko", "đừng", "chưa", "khỏi"],
    yes_phrases: &[
        "không sao",
        "không vấn đề gì",
        "không phiền",
        "cứ tự nhiên",
        "sao cũng được",
    ],
    strict_yes: &[
        "có",
        "vâng",
        "dạ",
        "ừ",
        "được",
        "đồng ý",
        "đúng",
        "chắc chắn",
    ],
    strict_no: &["không", "ko", "đừng", "sai"],
    put_off: &[
        "có lẽ",
        "có thể",
        "có khi",
        // "Probably"; "chắc chắn" ("surely") is taken out before it is read.
        "chắc",
        "để mình nghĩ",
        "để tôi nghĩ",
        "để em nghĩ",
        "để xem",
        "chờ",
        "đợi",
        "chưa biết",
        "không biết",
        "nhưng",
        "ừm",
        "ờm",
        "ơ",
        // #4480's "later", "slower", "check", "explain".
        "lát nữa",
        "để sau",
        "từ từ",
        "nói chậm",
        "kiểm tra",
        "giải thích",
    ],
    but: &[],
    polite: &["ạ", "nhé", "nha", "rồi", "làm ơn", "cảm ơn"],
    question: &[],
    hello: &["chào", "lời chào"],
    greet: &[
        "chào buổi sáng",
        "chào buổi chiều",
        "chào buổi tối",
        "xin chào",
        "chào",
        "alo",
        "hello",
        "hi",
    ],
    again: &[
        "lặp lại",
        "nói lại",
        "gì cơ",
        "cái gì",
        "nói gì",
        "sao cơ",
        "chưa nghe",
        "không nghe",
        "nghe không rõ",
    ],
    ignore: &["xin lỗi"],
    when: &[
        "sáng",
        "trưa",
        "chiều",
        "tối",
        "đêm",
        "khuya",
        "nửa đêm",
        "sau",
        "trước",
        "hai giờ",
        "ba giờ",
        "bốn giờ",
        "năm giờ",
        "sáu giờ",
        "bảy giờ",
        "tám giờ",
        "chín giờ",
        "mười giờ",
        "mười một giờ",
        "mười hai giờ",
    ],
    quiet: &["yên lặng", "im lặng", "yên tĩnh", "giờ", "tiếng"],
    name_marks: &[
        "tên",
        "gọi tôi",
        "gọi mình",
        "gọi em",
        "gọi anh",
        "gọi chị",
        "tôi là",
        "mình là",
        "em là",
    ],
    not_a_name: &[
        "khỏe",
        "đây",
        "sẵn sàng",
        "bận",
        "mệt",
        "lamp",
        "ừm",
        "à",
        "hả",
    ],
    // Vietnamese words are syllables: "không được đâu" is three.
    short_answer: 6,
    short_name: 3,
};

const JAPANESE: Lexicon = Lexicon {
    found: Found::Anywhere,
    yes: &[
        "はい",
        "うん",
        "ええ",
        "いいよ",
        "いいですよ",
        "どうぞ",
        "オッケー",
        "ok",
        "もちろん",
        "お願い",
        "そうです",
        "了解",
        "わかりました",
    ],
    no: &[
        "いいえ",
        "いや",
        "だめ",
        "ダメ",
        "ない",
        "結構です",
        "やめて",
        "しないで",
        "嫌",
        "やだ",
    ],
    yes_phrases: &[
        "問題ない",
        "問題ありません",
        "構わない",
        "かまわない",
        "構いません",
        "かまいません",
        "気にしない",
    ],
    // "大丈夫です" and "いいです" are as often a polite no: never a yes here.
    strict_yes: &[
        "はい",
        "うん",
        "ええ",
        "いいよ",
        "いいですよ",
        "もちろん",
        "そうです",
    ],
    put_off: &[
        "ちょっと",
        "待って",
        "考え",
        "わから",
        "かな",
        "ええと",
        "えーと",
        "えっと",
        "そうですね",
        "でも",
        "けど",
        "かも",
        "まだ",
        "うーん",
        "ふうん",
        "たぶん",
        "多分",
        "あとで",
        "後で",
        "ゆっくり",
        "確認",
        "説明",
    ],
    but: &[],
    polite: &["お願いします", "お願い", "どうぞ", "です", "よ", "ね"],
    question: &["ですか ", "ますか ", "でしょうか ", "かな "],
    strict_no: &[
        "いいえ",
        "いや",
        "だめ",
        "ダメ",
        "嫌",
        "やだ",
        "違",
        "結構です",
    ],
    hello: &["あいさつ", "挨拶", "こんにちは"],
    greet: &[
        "こんにちは",
        "こんばんは",
        "おはよう",
        "やあ",
        "もしもし",
        "ハロー",
        "hello",
    ],
    again: &[
        "もう一度",
        "もう一回",
        "もういちど",
        "なんて",
        "何て",
        "聞こえない",
        "聞こえなかった",
        "聞き取れない",
        "聞き取れなかった",
        "繰り返",
    ],
    ignore: &[],
    when: &[
        "夜",
        "朝",
        "午前",
        "午後",
        "夕方",
        "昼",
        "深夜",
        "真夜中",
        "以降",
        "以前",
        "過ぎ",
        "二時",
        "三時",
        "四時",
        "五時",
        "六時",
        "七時",
        "八時",
        "九時",
        "十時",
        "十一時",
        "十二時",
    ],
    quiet: &["静か", "時間", "音"],
    name_marks: &[
        "と呼んで",
        "って呼んで",
        "名前は",
        "私は",
        "わたしは",
        "僕は",
        "俺は",
    ],
    not_a_name: &[
        "元気",
        "大丈夫",
        "ここ",
        "すみません",
        "ごめん",
        "忙し",
        "疲れ",
        "lamp",
        "えっと",
        "うーん",
        "あの",
    ],
    short_answer: 12,
    short_name: 6,
};

const CHINESE: Lexicon = Lexicon {
    found: Found::Anywhere,
    yes: &[
        "是的", "是啊", "好", "可以", "行啊", "行吧", "对", "当然", "同意", "ok",
    ],
    no: &["不", "没有", "别", "没"],
    yes_phrases: &[
        "没问题",
        "没关系",
        "没事",
        "不介意",
        "无所谓",
        "不错",
        "没错",
    ],
    strict_yes: &["是的", "是啊", "好", "可以", "对", "当然"],
    put_off: &[
        "想想",
        "想一下",
        "好像",
        "等",
        "不知道",
        "对了",
        "但是",
        "可是",
        "也许",
        "或许",
        "可能",
        "不过",
        "再说",
        "还没",
        "嗯",
        "呃",
        "以后再",
        "稍后",
        "晚点",
        "慢点",
        "解释",
        "一会儿",
    ],
    but: &[],
    polite: &["请", "谢谢", "的", "啊", "呀", "哦"],
    question: &["吗", "呢"],
    strict_no: &["不", "没有", "别", "错"],
    hello: &["打招呼", "招呼", "问好", "你好"],
    greet: &[
        "早上好",
        "下午好",
        "晚上好",
        "你好",
        "您好",
        "早安",
        "晚安",
        "嗨",
        "哈喽",
        "hello",
    ],
    again: &[
        "再说",
        "重复",
        "什么",
        "没听清",
        "没听到",
        "听不清",
        "再一遍",
        "啥",
    ],
    ignore: &["不好意思", "不客气"],
    when: &[
        "晚上",
        "早上",
        "上午",
        "下午",
        "中午",
        "凌晨",
        "半夜",
        "午夜",
        "夜里",
        "以后",
        "之后",
        "以前",
        "之前",
        "两点",
        "二点",
        "三点",
        "四点",
        "五点",
        "六点",
        "七点",
        "八点",
        "九点",
        "十点",
        "十一点",
        "十二点",
        "点钟",
    ],
    quiet: &["安静", "时间", "小时", "时段"],
    name_marks: &["我叫", "叫我", "我是", "名字"],
    not_a_name: &[
        "很好",
        "这里",
        "对不起",
        "抱歉",
        "忙",
        "累",
        "lamp",
        "嗯",
        "呃",
        "那个",
    ],
    short_answer: 12,
    short_name: 6,
};

const KOREAN: Lexicon = Lexicon {
    found: Found::WordStart,
    yes: &[
        "네",
        "예",
        "응",
        // A whole word: "그래요" may be only "I heard you", asked again.
        "그래 ",
        "좋아",
        "좋습니다",
        "물론",
        "맞아",
        "맞습니다",
        "오케이",
        "ok",
        "okay",
        "알겠",
        "돼요",
        "됩니다",
        "그럼요",
        "넵",
        "넹",
        "그러세요",
        "당연",
        "허락",
    ],
    // Hangul is matched by the syllable: "아니" is no "아닙니다", "안 돼" no
    // "안 됩니다".
    no: &[
        "아니",
        "아닙니다",
        "아뇨",
        "싫",
        "안 돼",
        "안돼",
        "안 됩니다",
        "안됩니다",
        "안 해",
        "하지 마",
        "하지마",
        "하지 말아",
        "않",
        "없",
        "말아",
    ],
    yes_phrases: &["상관없", "문제없", "문제 없"],
    // "괜찮아요" is as often a polite no: never a yes here.
    // Whole words only: "그래서요" and "예를 들면" hold no yes.
    strict_yes: &[
        "네",
        "예",
        "응",
        "좋아",
        "좋아요",
        "맞아",
        "맞아요",
        "맞습니다",
        "물론",
        "물론이죠",
        "물론이에요",
        "넵",
        "네네",
        "예예",
        "넹",
        "그럼요",
        "그러세요",
        "당연하죠",
        "당연하지",
        "좋습니다",
        "오케이",
        "허락할게요",
        // Casual, whole words: "그래 맞아" is a yes, "그래요" still none.
        "그래",
        // Said quickly, written as one word.
        "맞아맞아",
    ],
    put_off: &[
        "나중에",
        "천천히",
        "설명",
        "확인",
        "잠시",
        "그래서",
        "글쎄",
        "잠깐",
        "생각",
        "예를",
        "근데",
        "하지만",
        "아마",
        "그런데",
        "그렇지만",
        "그래도",
        "어쩌면",
        "혹시",
        "이따",
        "다음에",
        "모르겠",
        "아직",
        "다만",
        // A whole word: "음악" and "음성" are no "음".
        "음 ",
    ],
    but: &["근데", "하지만", "그런데", "그렇지만", "다만"],
    polite: &[
        "부탁해요",
        "부탁합니다",
        "부탁드려요",
        "주세요",
        "감사합니다",
        "고마워요",
        // A permission after a yes ("네, 그렇게 하세요"), longest first, as
        // each is taken out whole.
        "그렇게 하세요",
        "그러세요",
        "해도 돼요",
        "하세요",
        "돼요",
        "됩니다",
        // Casual "do it" ("어, 해"): a whole word, so "해도" is none.
        "해요",
        "해",
        "요",
    ],
    question: &[
        "까요 ",
        "나요 ",
        "니까 ",
        "인가요 ",
        "건가요 ",
        "는가요 ",
        "래요 ",
        "죠 ",
        "지요 ",
    ],
    strict_no: &[
        "아니",
        "아닙니다",
        "아뇨",
        "싫",
        "안 돼",
        "안돼",
        "안 됩니다",
        "안됩니다",
        "안 해",
        "하지 마",
        "하지마",
        "하지 말아",
        "말아",
        "틀려",
        // "하지 않아도 돼": "you don't have to". Not a bare 않아도: "굳이
        // 묻지 않아도 돼요" is "no need to ask" (Reviewer-lead's P3 on #4858).
        "하지 않아도",
    ],
    hello: &["인사", "안녕"],
    greet: &[
        "좋은 아침",
        "좋은 저녁",
        "안녕",
        "여보세요",
        "반가워",
        "반갑",
        "하이",
        "헬로",
        "hello",
        "hi",
    ],
    again: &[
        "다시",
        "뭐",
        "못 들었",
        "잘 안 들",
        "안 들려",
        "안 들렸",
        "못 알아들",
        "한 번 더",
    ],
    ignore: &[],
    when: &[
        "밤",
        "아침",
        "저녁",
        "오후",
        "오전",
        "새벽",
        "낮",
        "자정",
        "정오",
        "이후",
        "이전",
        "전에",
        "후에",
        // "One o'clock" too: unlike Chinese 一点 ("a little"), "한 시" is
        // only an hour.
        "한 시",
        "두 시",
        "세 시",
        "네 시",
        "다섯 시",
        "여섯 시",
        "일곱 시",
        "여덟 시",
        "아홉 시",
        "열 시",
        "열한 시",
        "열두 시",
        "한시",
        "두시",
        "세시",
        "네시",
        "다섯시",
        "여섯시",
        "일곱시",
        "여덟시",
        "아홉시",
        "열시",
        "열한시",
        "열두시",
    ],
    quiet: &["조용", "시간"],
    name_marks: &["이름", "불러", "저는", "나는"],
    // "음" and "어" whole words: "음악" and "어진" are no filler.
    not_a_name: &[
        "괜찮",
        "여기",
        "미안",
        "죄송",
        "바빠",
        "바쁘",
        "피곤",
        "lamp",
        "음 ",
        "어 ",
        "저기",
        "잠시",
        "잠깐",
        "글쎄",
        "나중",
        "아직",
        "그냥",
        "몰라",
        "모르겠",
        "램프",
        "헤이",
        // "됐어" ("I'm ready" or "no thanks"), "다음" ("next"), "패스".
        "됐",
        "다음",
        "패스",
    ],
    short_answer: 4,
    short_name: 2,
};

// French (#8381): whole words, as Vietnamese. The line is read as
// [`plain`] writes it, so a hyphen is a space ("peut-être" is "peut être",
// "allez-y" "allez y") and a typographic apostrophe splits a word ("d’accord"
// is "d accord"). "pas" is a no word as "không" is; the yes phrases that
// hold it ("pas de problème") and "pas mal" are taken out first. Not checked
// by a French speaker yet.
const FRENCH: Lexicon = Lexicon {
    found: Found::Whole,
    yes: &[
        "oui",
        "ouais",
        "ok",
        "okay",
        "d'accord",
        "d accord",
        "bien sûr",
        "volontiers",
        "avec plaisir",
        "allez y",
        "vas y",
        "carrément",
        "exactement",
        "absolument",
        "parfait",
        "c'est bon",
        "ça marche",
        "entendu",
        "évidemment",
    ],
    no: &["non", "nan", "pas", "jamais", "surtout pas"],
    yes_phrases: &[
        "pas de problème",
        "pas de souci",
        "pas de soucis",
        "aucun problème",
        "aucun souci",
        "ça ne me dérange pas",
        "ça me dérange pas",
        "pourquoi pas",
    ],
    strict_yes: &[
        "oui",
        "ouais",
        "ok",
        "okay",
        "d'accord",
        "d accord",
        "bien sûr",
        "volontiers",
        "avec plaisir",
        "allez y",
        "vas y",
        "absolument",
        "exactement",
        "carrément",
        "c'est bon",
        "ça marche",
        "entendu",
    ],
    strict_no: &["non", "nan", "surtout pas", "jamais", "pas question"],
    put_off: &[
        "peut être",
        "peut etre",
        "probablement",
        "attends",
        "attendez",
        "je ne sais pas",
        "je sais pas",
        "sais pas",
        "aucune idée",
        "euh",
        "hum",
        "bof",
        "mais",
        "laisse moi réfléchir",
        "laissez moi réfléchir",
        "je réfléchis",
        "on verra",
        "plus tard",
        "tout à l'heure",
        "pas encore",
        "plus lentement",
        "explique",
        "expliquez",
        "vérifier",
    ],
    but: &[],
    polite: &[
        "s'il vous plaît",
        "s'il te plaît",
        "s il vous plaît",
        "s il te plaît",
        "merci",
        "merci beaucoup",
        "je vous en prie",
    ],
    question: &[],
    hello: &["bonjour", "salut", "saluer", "salue"],
    greet: &["bonjour", "bonsoir", "salut", "coucou", "hello", "hi"],
    again: &[
        "répète",
        "répétez",
        "répéter",
        "redis",
        "redites",
        "pardon",
        "comment",
        "quoi",
        "hein",
        "pas compris",
        "pas entendu",
    ],
    ignore: &["pas mal", "désolé", "désolée"],
    when: &[
        "matin",
        "midi",
        "après midi",
        "soir",
        "nuit",
        "minuit",
        "après",
        "avant",
        "une heure",
        "deux heures",
        "trois heures",
        "quatre heures",
        "cinq heures",
        "six heures",
        "sept heures",
        "huit heures",
        "neuf heures",
        "dix heures",
        "onze heures",
        "douze heures",
    ],
    quiet: &[
        "calme",
        "silence",
        "silencieuse",
        "silencieux",
        "tranquille",
        "heure",
        "heures",
    ],
    name_marks: &[
        "je m'appelle",
        "je m appelle",
        "mon prénom",
        "mon nom",
        "appelle moi",
        "appelez moi",
        "je suis",
        "moi c'est",
    ],
    not_a_name: &[
        "bien",
        "prêt",
        "prête",
        "là",
        "ici",
        "occupé",
        "occupée",
        "fatigué",
        "fatiguée",
        "lamp",
        "lampe",
        // The call as Deepgram `fr` writes it, as Korean's "헤이" (#8517).
        "hey",
        "hé",
        "euh",
        "hum",
        "merci",
        "rien",
        "super",
        "génial",
        "parfait",
        "ça",
        "moi",
    ],
    short_answer: 5,
    short_name: 2,
};

// Danish (#9703): whole words, as French. "ikke" is a no word as "pas" is;
// the yes phrases that hold it ("hvorfor ikke", "ikke noget problem") and
// "ikke dårligt" are taken out first. Not checked by a Danish speaker yet.
const DANISH: Lexicon = Lexicon {
    found: Found::Whole,
    yes: &[
        "ja",
        "jep",
        "jeps",
        "ok",
        "okay",
        "okej",
        "gerne",
        "fint",
        "selvfølgelig",
        "naturligvis",
        "klart",
        "helt sikkert",
        "bestemt",
        "absolut",
        "præcis",
        "perfekt",
        "i orden",
        "sagtens",
        "gør det",
    ],
    no: &["nej", "nix", "ikke", "aldrig", "ingen", "slet ikke"],
    yes_phrases: &[
        "intet problem",
        "ikke noget problem",
        "ingen problemer",
        "ingen problem",
        "ingen tvivl",
        "hvorfor ikke",
        "det gør ikke noget",
        "det har jeg ikke noget imod",
        "jeg har ikke noget imod det",
        "har ikke noget imod det",
    ],
    strict_yes: &[
        "ja",
        "jep",
        "jeps",
        "ok",
        "okay",
        "okej",
        "ja tak",
        "ja gerne",
        "gerne",
        "fint",
        "det er fint",
        "selvfølgelig",
        "naturligvis",
        "klart",
        "helt sikkert",
        "bestemt",
        "absolut",
        "præcis",
        "i orden",
        "det er i orden",
        "sagtens",
        "gør det",
    ],
    strict_no: &[
        "nej",
        "nix",
        "nej tak",
        "slet ikke",
        "aldrig",
        "på ingen måde",
    ],
    put_off: &[
        "måske",
        "muligvis",
        "sandsynligvis",
        "vent",
        "vent lidt",
        "et øjeblik",
        "jeg ved det ikke",
        "ved det ikke",
        "ved ikke",
        "aner det ikke",
        "ingen anelse",
        "øh",
        "øhm",
        "hmm",
        "hm",
        "men",
        "lad mig tænke",
        "lad mig lige tænke",
        "jeg tænker",
        "vi får se",
        "senere",
        "om lidt",
        "ikke endnu",
        "ikke lige nu",
        "langsommere",
        "forklar",
        "tjekke",
    ],
    but: &[],
    // Longest first: "mange tak" before its "tak".
    polite: &[
        "vær så venlig",
        "mange tak",
        "tusind tak",
        "venligst",
        "tak",
    ],
    question: &[],
    hello: &["hej", "goddag", "hilse", "hils"],
    greet: &[
        "god morgen",
        "god aften",
        "godmorgen",
        "godaften",
        "goddag",
        "hejsa",
        "hej",
        "hallo",
        "dav",
        "davs",
        "hello",
        "hi",
    ],
    again: &[
        "gentag",
        "gentage",
        "sig det igen",
        "en gang til",
        "undskyld",
        "hvad",
        "hva",
        "hvabehar",
        "forstod ikke",
        "hørte ikke",
    ],
    ignore: &["ikke dårligt", "ikke så dårligt"],
    when: &[
        "morgen",
        "morgenen",
        "formiddag",
        "formiddagen",
        "middag",
        "eftermiddag",
        "eftermiddagen",
        "aften",
        "aftenen",
        "nat",
        "natten",
        "midnat",
        "efter",
        "før",
        "inden",
        "klokken",
        "kl",
    ],
    quiet: &["stille", "ro", "rolig", "time", "timer", "timerne"],
    name_marks: &[
        "jeg hedder",
        "mit navn er",
        "mit navn",
        "navnet er",
        "kald mig",
        "jeg er",
    ],
    not_a_name: &[
        "godt",
        "fint",
        "klar",
        "her",
        "travl",
        "optaget",
        "træt",
        "lamp",
        "lampe",
        "lampen",
        // The call as Deepgram `da` may write it, as French's "hé" (#9703).
        "hey",
        "hej",
        "øh",
        "hmm",
        "tak",
        "intet",
        "ingenting",
        "super",
        "fedt",
        "perfekt",
        "det",
        "mig",
    ],
    short_answer: 5,
    short_name: 2,
};

// Spanish (#10520): whole words, as French and Danish; neutral Latin American
// Spanish (the first owner is in Argentina), so "dale", "de una" and the
// voseo "llamame" are heard too. "no" is a no word as "pas" and "ikke" are;
// the yes phrases that hold it ("no hay problema", "por qué no", "cómo no")
// and "no está mal" are taken out first. Not checked by a Spanish speaker yet.
const SPANISH: Lexicon = Lexicon {
    found: Found::Whole,
    yes: &[
        "sí",
        "claro",
        "claro que sí",
        "dale",
        "de una",
        "ok",
        "okay",
        "okey",
        "bueno",
        "de acuerdo",
        "está bien",
        "perfecto",
        "por supuesto",
        "obvio",
        "exacto",
        "seguro",
        "sin duda",
        "adelante",
        "listo",
    ],
    no: &["no", "nunca", "jamás", "para nada"],
    yes_phrases: &[
        "no hay problema",
        "no hay drama",
        "ningún problema",
        "sin problema",
        "sin problemas",
        "no me molesta",
        "no tengo problema",
        "no pasa nada",
        "por qué no",
        "cómo no",
    ],
    strict_yes: &[
        "sí",
        "claro",
        "claro que sí",
        "sí claro",
        "dale",
        "de una",
        "ok",
        "okay",
        "okey",
        "de acuerdo",
        "está bien",
        "perfecto",
        "por supuesto",
        "obvio",
        "exacto",
        "seguro",
        "sin duda",
        "adelante",
        "listo",
    ],
    strict_no: &[
        "no",
        "no gracias",
        "nunca",
        "jamás",
        "para nada",
        "de ninguna manera",
        "ni hablar",
    ],
    put_off: &[
        "quizás",
        "quizá",
        "tal vez",
        "a lo mejor",
        "capaz que",
        "puede ser",
        "probablemente",
        "espera",
        "esperá",
        "espere",
        "un momento",
        "un segundo",
        "no sé",
        "no lo sé",
        "ni idea",
        "eh",
        "em",
        "mmm",
        "hmm",
        "pero",
        "déjame pensar",
        "dejame pensar",
        "lo pienso",
        "lo voy a pensar",
        "vamos a ver",
        "a ver",
        "más tarde",
        "luego",
        "en un rato",
        "todavía no",
        "aún no",
        "más despacio",
        "explica",
        "explícame",
        "explicame",
        "revisar",
    ],
    but: &[],
    // Longest first: "muchas gracias" before its "gracias".
    polite: &["por favor", "muchas gracias", "mil gracias", "gracias"],
    question: &[],
    hello: &["hola", "saludar", "saluda", "salúdame", "saludes"],
    // Longest first: "buenas noches" before "buenas", so its "noches" is
    // never read as a time.
    greet: &[
        "buenos días",
        "buenas tardes",
        "buenas noches",
        "buen día",
        "buenas",
        "hola",
        "hello",
        "hi",
    ],
    again: &[
        "repite",
        "repítelo",
        "repetí",
        "repetir",
        "otra vez",
        "de nuevo",
        "perdón",
        "qué dijiste",
        "cómo dijiste",
        "no entendí",
        "no te entendí",
        "no escuché",
        "no te escuché",
    ],
    ignore: &["no está mal", "nada mal"],
    when: &[
        "mañana",
        "mediodía",
        "tarde",
        "noche",
        "medianoche",
        "madrugada",
        "después",
        "antes",
        "la una",
        "las dos",
        "las tres",
        "las cuatro",
        "las cinco",
        "las seis",
        "las siete",
        "las ocho",
        "las nueve",
        "las diez",
        "las once",
        "las doce",
    ],
    quiet: &[
        "silencio",
        "callada",
        "callado",
        "tranquila",
        "tranquilo",
        "calma",
        "hora",
        "horas",
    ],
    name_marks: &[
        "me llamo",
        "mi nombre es",
        "mi nombre",
        "llámame",
        "llamame",
        "llamarme",
        "me dicen",
        "yo soy",
        "soy",
    ],
    not_a_name: &[
        "bien", "listo", "lista", "aquí", "acá", "ocupado", "ocupada", "cansado", "cansada",
        "lamp", "lámpara", "lampara",
        // The call as Deepgram `es` may write it, as Danish's "hej"
        // (#10520): "Ey", "Hei" or "Hay".
        "hey", "ey", "hei", "hay", "eh", "mmm", "gracias", "nada", "súper", "genial", "perfecto",
        "eso", "yo",
    ],
    short_answer: 5,
    short_name: 2,
};

fn lexicon(language: Language) -> &'static Lexicon {
    match language {
        Language::Vietnamese => &VIETNAMESE,
        Language::Japanese => &JAPANESE,
        Language::Chinese => &CHINESE,
        Language::Korean => &KOREAN,
        Language::French => &FRENCH,
        Language::Danish => &DANISH,
        Language::Spanish => &SPANISH,
    }
}

/// A line lower case, each mark a space, one space between words and one
/// at each end, so a word is found by its spaces.
fn plain(text: &str) -> String {
    let mut line = String::from(" ");
    for word in text
        .split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .filter(|word| !word.is_empty())
    {
        line.push_str(&word.to_lowercase());
        line.push(' ');
    }
    line
}

impl Lexicon {
    fn has(&self, line: &str, word: &str) -> bool {
        match self.found {
            Found::Whole => line.contains(&format!(" {word} ")),
            Found::WordStart => line.contains(&format!(" {word}")),
            Found::Anywhere => line.contains(word),
        }
    }

    fn any(&self, line: &str, words: &[&str]) -> bool {
        words.iter().any(|word| self.has(line, word))
    }

    /// A yes word in the line. A one-syllable Korean yes is a whole word,
    /// alone or with its "요" ("네요"), since a name can start with it:
    /// "예린" is no "예" (a Korean customer's review of #4506, A7).
    fn any_yes(&self, line: &str, words: &[&str]) -> bool {
        words.iter().any(|word| {
            if self.found == Found::WordStart && word.chars().count() == 1 {
                line.contains(&format!(" {word} ")) || line.contains(&format!(" {word}요 "))
            } else {
                self.has(line, word)
            }
        })
    }

    /// `line` with `words` taken out, and whether any was there.
    fn without(&self, line: &str, words: &[&str]) -> (String, bool) {
        let mut rest = line.to_owned();
        let mut found = false;
        for word in words {
            let (whole, by) = match self.found {
                Found::Whole => (format!(" {word} "), "  "),
                Found::WordStart => (format!(" {word}"), " "),
                Found::Anywhere => ((*word).to_owned(), " "),
            };
            while rest.contains(&whole) {
                rest = rest.replacen(&whole, by, 1);
                found = true;
            }
        }
        (rest, found)
    }

    /// Words in the line, or letters where there are no spaces.
    fn size(&self, line: &str) -> usize {
        match self.found {
            Found::Anywhere => line.chars().filter(|c| c.is_alphanumeric()).count(),
            _ => line.split_whitespace().count(),
        }
    }

    /// A bare yes (Reviewer-three's P1 on #4506): the line is only strict
    /// yes words (or a yes phrase) and [`Lexicon::polite`] words, nothing
    /// else, so "Có khi", "はい、後で" or "네, 그런데요" is none.
    fn bare_yes(&self, line: &str) -> bool {
        self.bare_yes_with(line, &[], &[])
    }

    /// [`Lexicon::bare_yes`], with `more_yes` yes words and `more_polite`
    /// words beside them.
    fn bare_yes_with(&self, line: &str, more_yes: &[&str], more_polite: &[&str]) -> bool {
        let mut yes: Vec<&str> = self
            .strict_yes
            .iter()
            .chain(self.yes_phrases)
            .chain(more_yes)
            .copied()
            .collect();
        yes.sort_by_key(|word| std::cmp::Reverse(word.len()));
        let mut polite: Vec<&str> = self.polite.iter().chain(more_polite).copied().collect();
        polite.sort_by_key(|word| std::cmp::Reverse(word.len()));
        let mut said = false;
        let mut rest = line.to_owned();
        for (words, is_yes) in [(&yes[..], true), (&polite[..], false)] {
            for word in words {
                // Whole words, even in Korean: "그래서요" is no "그래".
                let whole = match self.found {
                    Found::Anywhere => (*word).to_owned(),
                    _ => format!(" {word} "),
                };
                while rest.contains(&whole) {
                    rest = rest.replacen(&whole, "  ", 1);
                    said |= is_yes;
                }
            }
        }
        said && rest.trim().is_empty()
    }

    fn read(&self, text: &str) -> Reading {
        let mut line = plain(text);
        // Korean: a casual 어 opening the line is a yes, as 응 is, only
        // when a bare yes follows it ("어, 해", "어 좋아"); otherwise it is
        // a hesitation and drops ("어… 민수예요" is a name, "어, 잠깐만" a
        // put-off). A Korean commenter's note on #4473. A lone 어 is the
        // commonest filler, and "어…" reaches here as "어", so it reads as
        // nothing (Reviewer-lead's P2 on #4856).
        if self.found == Found::WordStart
            && let Some(rest) = line.strip_prefix(" 어 ")
        {
            let yes = format!(" 응 {rest}");
            line = if !rest.trim().is_empty() && self.bare_yes(&yes) {
                yes
            } else {
                format!(" {rest}")
            };
        }
        // A bare yes ending as a question may ("물론이죠") is no question.
        let asks = text.contains('?')
            || text.contains('？')
            || (self.question.iter().any(|mark| line.contains(mark)) && !self.bare_yes(&line));
        // A put-off inside a longer yes is none: vi "chắc chắn" ("surely")
        // holds "chắc" ("probably").
        let longer: Vec<&str> = self
            .strict_yes
            .iter()
            .copied()
            .filter(|word| word.contains(' '))
            .collect();
        // A strict no after a "but" is a clear no, never put off and at any
        // length: "고마워, 하지만 안 해도 돼". Another put-off still holds it
        // ("글쎄, 근데 싫지는 않아요"), and "아니면" ("or else") after the
        // "but" is no 아니 (Reviewer-lead's P3s on #4858).
        let put_off_line = self.without(&line, &longer).0;
        let but_no = !asks
            && !self.any(&self.without(&put_off_line, self.but).0, self.put_off)
            && self.but.iter().any(|word| {
                line.find(&format!(" {word}")).is_some_and(|at| {
                    let after = self.without(&line[at..], &["아니면"]).0;
                    self.any(&after, self.strict_no)
                })
            });
        let puts_off = !but_no && self.any(&put_off_line, self.put_off);
        let greets = self.any(&line, self.greet);
        let again = self.any(&line, self.again);
        // What is left to hold a yes or a no.
        let (line_no_again, _) = self.without(&line, self.again);
        let (answer, _) = self.without(&line_no_again, self.ignore);
        let (rest, phrase) = self.without(&answer, self.yes_phrases);
        let (ungreeted, _) = self.without(&rest, self.greet);
        // A no after a "but" refuses even when its word is only a strict no
        // ("네, 근데 이름이 틀려요", Reviewer-lead's P2 on #4858).
        let refuses = self.any(&rest, self.no) || but_no;
        // A yes asked back ("可以吗", "いいですか") is no consent either.
        let agrees =
            !asks && !puts_off && (phrase || self.any_yes(&ungreeted, self.yes)) && !refuses;
        let size = self.size(&line);
        let (timed, _) = self.without(&line, self.greet);
        let names_a_time = self.any(&timed, self.when) || timed.chars().any(|c| c.is_numeric());
        let yes_or_no = (but_no || (size > 0 && size <= self.short_answer && !asks && !puts_off))
            .then(|| {
                if self.any(&rest, self.strict_no) {
                    Some(false)
                } else if self.bare_yes(&line) {
                    Some(true)
                } else {
                    None
                }
            })
            .flatten();
        // A Korean put-off starts its word, so it is never in a name
        // ("잠시만요"); in Japanese and Chinese one can sit inside one (かな).
        // The words that are no name are looked for after the mark, since
        // a mark can hold one: "Appelez-moi Camille" (#8516).
        let (unmarked, _) = self.without(&line, self.name_marks);
        let names_someone = !asks
            && !greets
            && !again
            && !refuses
            && (!puts_off || self.found != Found::WordStart)
            && !self.any_yes(&ungreeted, self.yes)
            && !self.any_yes(&ungreeted, self.strict_yes)
            && !self.any(&unmarked, self.not_a_name)
            && (self.any(&line, self.name_marks) || (1..=self.short_name).contains(&size));
        Reading {
            agrees,
            refuses,
            names_someone,
            // The hello's yes is the consent's: a bare yes.
            hello_yes: yes_or_no == Some(true),
            about_hello: self.any(&line, self.hello) && yes_or_no.is_some(),
            greets,
            again,
            asks,
            empty: size == 0,
            names_hours: names_a_time || self.any(&line, self.quiet),
            quiet_hours: names_a_time || self.any(&answer, self.no),
            yes_or_no,
            puts_off,
            answers_hello: yes_or_no.is_some(),
            holds_hello: asks || again || puts_off,
        }
    }
}

/// `text` read in `language`.
pub(super) fn read(language: Language, text: &str) -> Reading {
    lexicon(language).read(text)
}

/// What says "that's right" to a name said back, beyond each language's
/// strict yes, and the words that may stand beside it ("tên em là", "je
/// m'appelle"), in [`ALL`]'s order. A name read back is no consent: these
/// never read a consent or the hello.
const READ_BACK: [(&[&str], &[&str]); 7] = [
    (
        &[
            "phải",
            "phải rồi",
            "đúng vậy",
            "đúng thế",
            "đúng rồi",
            "chính xác",
            "chuẩn",
            "ờ",
            "ok",
            "oke",
            "okay",
        ],
        &[
            "tên", "là", "tôi", "em", "mình", "anh", "chị", "gọi", "vậy", "đó", "luôn",
        ],
    ),
    (
        &[
            "そうそう",
            "そうだよ",
            "そうですね",
            "そう",
            "合ってます",
            "合ってる",
            "正解",
            "その通り",
        ],
        &["です", "よ", "ね"],
    ),
    (
        &["对的", "对对", "对啊", "没错", "正确", "是", "嗯嗯", "嗯"],
        &["我叫", "我是", "叫我"],
    ),
    (
        &["맞네요", "맞죠", "정확해요", "정확합니다", "맞아맞아"],
        &["제", "이름", "이름은", "이에요", "예요", "입니다"],
    ),
    (
        &[
            "exact",
            "c'est exact",
            "c'est ça",
            "c est ça",
            "c'est bien ça",
            "c'est correct",
            "c'est juste",
            "correct",
            "voilà",
            "tout à fait",
        ],
        &["je", "m'appelle", "c'est", "mon", "nom"],
    ),
    (
        &[
            "rigtigt",
            "det er rigtigt",
            "korrekt",
            "det er korrekt",
            "det passer",
            "lige præcis",
            "jo",
        ],
        &["jeg", "hedder", "mit", "navn", "er"],
    ),
    (
        &[
            "correcto",
            "es correcto",
            "eso es",
            "exacto",
            "exactamente",
            "así es",
            "claro",
            "vale",
        ],
        &["me", "llamo", "mi", "nombre", "es", "soy", "yo"],
    ),
];

/// The seven languages, in [`READ_BACK`]'s order.
const ALL: [Language; 7] = [
    Language::Vietnamese,
    Language::Japanese,
    Language::Chinese,
    Language::Korean,
    Language::French,
    Language::Danish,
    Language::Spanish,
];

/// Whether `text` is a plain yes to a name said back, in any of the lamp's
/// languages but English: only one language's yes words ([`READ_BACK`]
/// with its strict yes) and words beside them, with no question and no no
/// word left over. `text` comes with the name already taken out. What the
/// setup's name read-back is judged by beside English's own words
/// (`known_faces::plain_yes`; lamp-0c89, 9 Dec, Vietnamese): "Phải rồi.",
/// "네, 맞아요.", "对，没错。", "Oui, c'est ça.", "Ja, det er rigtigt.", "Sí, así es.".
pub(crate) fn yes_to_a_read_back(text: &str) -> bool {
    if text.contains('?') || text.contains('？') {
        return false;
    }
    let line = plain(text);
    ALL.iter().zip(READ_BACK).any(|(language, (yes, beside))| {
        let lexicon = lexicon(*language);
        let asks =
            lexicon.question.iter().any(|mark| line.contains(mark)) && !lexicon.bare_yes(&line);
        !asks && lexicon.bare_yes_with(&line, yes, beside)
    })
}

/// One fixed line in English and in each language, in that order: vi, ja,
/// zh, ko, fr, da, es. A `{slot}` is filled before the line is said, in any language.
type Line = (&'static str, [&'static str; 7]);

/// Every quoted line of the walk's notes: the skill's (`skills/onboarding/
/// skill.toml`) and the code's (`skill.rs`).
#[rustfmt::skip]
pub(super) const LINES: &[Line] = &[
    // The app stopped the walk (`onboarding.stop`, Mobile on #9839, 10 Dec):
    // `closed` pauses it (`app_leads::STOPPED_CLOSED`), `skipped` ends it
    // (`app_leads::STOPPED_SKIPPED`).
    ("Okay, let's finish later. Open the app when you're ready.", [
        "Được rồi, mình làm tiếp sau nhé. Khi nào sẵn sàng thì bạn mở ứng dụng.",
        "わかりました、続きはまた後で。準備ができたらアプリを開いてください。",
        "好的，我们稍后再继续。准备好了就打开应用吧。",
        "알겠어요, 나중에 마저 해요. 준비되면 앱을 열어 주세요.",
        "D'accord, on terminera plus tard. Ouvrez l'application quand vous serez prêt.",
        "Okay, vi gør det færdigt senere. Åbn appen, når du er klar.",
        "De acuerdo, terminamos más tarde. Abre la app cuando estés listo.",
    ]),
    ("Your photos are already taken, so let's go on.", [
        "Ảnh của bạn đã chụp xong rồi, mình làm tiếp nhé.",
        "写真はもう撮ってあるので、先に進みましょう。",
        "你的照片已经拍好了，我们继续吧。",
        "사진은 이미 찍었으니 계속할게요.",
        "Vos photos sont déjà prises, alors continuons.",
        "Dine billeder er allerede taget, så lad os fortsætte.",
        "Tus fotos ya están tomadas, así que sigamos.",
    ]),
    ("No problem, you can set me up again in the app any time.", [
        "Không sao, bạn có thể làm lại phần cài đặt trong app bất cứ lúc nào.",
        "大丈夫です。アプリからいつでも設定し直せます。",
        "没关系，你可以随时在 App 里重新设置我。",
        "괜찮아요. 앱에서 언제든 다시 설정할 수 있어요.",
        "Pas de souci, vous pourrez me configurer à nouveau dans l'app quand vous voulez.",
        "Det gør ikke noget, du kan sætte mig op igen i appen når som helst.",
        "No pasa nada, puedes configurarme de nuevo en la app cuando quieras.",
    ]),
    // A redo asked by voice with the walk led from the app
    // (`app_leads::REDO_IN_THE_APP`): the menu names stay as the app has them.
    ("To set me up again, open the app and choose Onboarding, then Re-onboarding.", [
        "Để cài đặt lại, bạn mở ứng dụng, vào Onboarding rồi chọn Re-onboarding nhé.",
        "もう一度設定するには、アプリを開いて Onboarding から Re-onboarding を選んでください。",
        "重新设置的话，请打开应用，进入 Onboarding，然后选择 Re-onboarding。",
        "다시 설정하려면 앱을 열고 Onboarding에서 Re-onboarding을 선택해 주세요.",
        "Pour me configurer à nouveau, ouvrez l'application et choisissez Onboarding, puis Re-onboarding.",
        "For at sætte mig op igen skal du åbne appen og vælge Onboarding og derefter Re-onboarding.",
        "Para configurarme de nuevo, abre la app y elige Onboarding y luego Re-onboarding.",
    ]),
    ("Let's try another one, like: tell me to stand up every hour.", [
        "Mình thử việc khác nhé, chẳng hạn: nhắc mình đứng dậy mỗi giờ.",
        "別のことを試しましょう。たとえば、1時間ごとに立ち上がるように教えて、と言ってください。",
        "我们试试别的吧，比如：每小时提醒我站起来。",
        "다른 걸 해 봐요. 예를 들어, 한 시간마다 일어서라고 알려 달라고 해 보세요.",
        "Essayons autre chose, par exemple : rappelle-moi de me lever toutes les heures.",
        "Lad os prøve noget andet, for eksempel: mind mig om at rejse mig hver time.",
        "Probemos otra cosa, por ejemplo: recuérdame levantarme cada hora.",
    ]),
    // Approved required-face walk, #8971. Keep older entries unchanged for the
    // switch-off walk; these exact sentences and slots introduce no new cues.
    ("Hi! I'm your lamp. Let's get to know each other. Step one, Wi-Fi, is already done. It takes about five minutes. Sit where you usually sit, and look at me.", [
        "Chào bạn! Mình là đèn của bạn. Mình làm quen nhé. Bước một, Wi-Fi, đã xong rồi. Mất khoảng năm phút thôi. Bạn ngồi chỗ quen thuộc và nhìn mình nhé.",
        "こんにちは！あなたのLampです。お互いを知りましょう。最初のWi-Fi接続はもう完了しています。約5分かかります。いつもの場所に座って、私を見てください。",
        "你好！我是你的台灯。我们互相认识一下吧。第一步Wi-Fi已经完成了。大约需要五分钟。坐在你平时坐的地方，看着我。",
        "안녕하세요! 저는 당신의 램프예요. 서로 알아가 봐요. 첫 단계인 Wi-Fi는 이미 끝났어요. 5분 정도 걸려요. 평소 앉는 자리에 앉아 저를 봐 주세요.",
        "Bonjour ! Je suis votre lampe. Faisons connaissance. La première étape, le Wi-Fi, est déjà faite. Cela prend environ cinq minutes. Asseyez-vous à votre place habituelle et regardez-moi.",
        "Hej! Jeg er din lampe. Lad os lære hinanden at kende. Første trin, Wi-Fi, er allerede klaret. Det tager omkring fem minutter. Sæt dig, hvor du plejer at sidde, og kig på mig.",
        "¡Hola! Soy tu lámpara. Vamos a conocernos. El primer paso, el Wi-Fi, ya está listo. Toma unos cinco minutos. Siéntate donde sueles sentarte y mírame.",
    ]),
    ("I'll learn your face so I know you and keep your memories yours.", [
        "Mình sẽ học khuôn mặt bạn để nhận ra bạn và giữ những ký ức của bạn đúng là của bạn.",
        "あなたを見分けて、あなたの思い出をあなただけのものとして保てるように、顔を覚えますね。",
        "我会记住你的脸，这样就能认出你，让你的记忆只属于你。",
        "당신을 알아보고 당신의 기억을 당신만의 것으로 지킬 수 있도록 얼굴을 익힐게요.",
        "Je vais apprendre à reconnaître votre visage pour savoir qui vous êtes et garder vos souvenirs bien à vous.",
        "Jeg lærer dit ansigt at kende, så jeg ved, at det er dig, og dine minder forbliver dine.",
        "Voy a aprender tu cara para reconocerte y para que tus recuerdos sigan siendo solo tuyos.",
    ]),
    ("Could you scoot a little closer? I'd love a good look at you.", [
        "Bạn nhích lại gần một chút nhé? Mình muốn nhìn bạn rõ hơn.",
        "もう少し近くに来てもらえますか？あなたの顔をよく見たいです。",
        "你能稍微靠近一点吗？我想好好看看你。",
        "조금만 더 가까이 와 주실래요? 얼굴을 잘 보고 싶어요.",
        "Pourriez-vous vous rapprocher un peu ? J'aimerais bien vous voir.",
        "Kan du rykke lidt tættere på? Jeg vil gerne se dig ordentligt.",
        "¿Puedes acercarte un poquito? Me encantaría verte bien.",
    ]),
    ("Now turn your head a little to the left… and to the right. Perfect!", [
        "Giờ bạn quay đầu sang trái một chút… rồi sang phải. Tuyệt rồi!",
        "では、顔を少し左に向けて…次は右に。ばっちりです！",
        "现在把头稍微转向左边……再转向右边。很好！",
        "이제 고개를 왼쪽으로 조금 돌려 주세요… 그리고 오른쪽으로요. 좋아요!",
        "Maintenant, tournez un peu la tête à gauche… puis à droite. Parfait !",
        "Drej nu hovedet lidt til venstre… og til højre. Perfekt!",
        "Ahora gira la cabeza un poco a la izquierda… y a la derecha. ¡Perfecto!",
    ]),
    ("Take your time. Just look my way, like we're chatting.", [
        "Bạn cứ thong thả nhé. Chỉ cần nhìn về phía mình như lúc mình trò chuyện thôi.",
        "ゆっくりで大丈夫です。おしゃべりしているつもりで、こちらを見てください。",
        "慢慢来。像我们聊天时那样，看着我就好。",
        "천천히 하셔도 돼요. 우리 대화하듯이 저를 바라봐 주세요.",
        "Prenez votre temps. Regardez simplement vers moi, comme si nous discutions.",
        "Tag dig god tid. Kig bare hen på mig, som om vi snakker sammen.",
        "Tómate tu tiempo. Solo mírame, como si estuviéramos conversando.",
    ]),
    ("Got it! I'll know you from now on.", [
        "Được rồi! Từ giờ mình sẽ nhận ra bạn.",
        "覚えました！これからはあなたがわかります。",
        "记住了！以后我就认得你了。",
        "기억했어요! 이제부터 당신을 알아볼 거예요.",
        "Ça y est ! Je vous reconnaîtrai désormais.",
        "Sådan! Nu kender jeg dig.",
        "¡Listo! Desde ahora te voy a reconocer.",
    ]),
    ("Got it, {name}! I'll know you from now on.", [
        "Được rồi, {name}! Từ giờ mình sẽ nhận ra bạn.",
        "覚えました、{name}さん！これからはあなたがわかります。",
        "记住了，{name}！以后我就认得你了。",
        "기억했어요, {name}님! 이제부터 당신을 알아볼 거예요.",
        "Ça y est, {name} ! Je vous reconnaîtrai désormais.",
        "Sådan, {name}! Nu kender jeg dig.",
        "¡Listo, {name}! Desde ahora te voy a reconocer.",
    ]),
    ("I couldn't finish learning your face just now. Let's try again.", [
        "Vừa rồi mình chưa học xong khuôn mặt bạn. Mình thử lại nhé.",
        "今は顔を覚えきれませんでした。もう一度やってみましょう。",
        "刚才我没能记好你的脸。我们再试一次吧。",
        "방금은 얼굴을 다 익히지 못했어요. 다시 해 봐요.",
        "Je n'ai pas pu finir d'apprendre à reconnaître votre visage. Essayons encore.",
        "Jeg nåede ikke at lære dit ansigt at kende lige nu. Lad os prøve igen.",
        "No pude terminar de aprender tu cara. Intentémoslo otra vez.",
    ]),
    ("{name}, did I get that right?", [
        "{name}, mình nghe đúng chưa?",
        "{name}さん、で合っていますか？",
        "{name}，我没听错吧？",
        "{name}님, 제가 제대로 들었나요?",
        "{name}, j'ai bien compris ?",
        "{name}, fik jeg det rigtigt?",
        "{name}, ¿lo entendí bien?",
    ]),
    ("Pet my head. A tap wakes me up or gets my attention, and a touch while I talk hushes me.", [
        "Vuốt đầu mình nhé. Chạm nhẹ là mình thức dậy hoặc chú ý tới bạn, còn chạm khi mình đang nói là mình im.",
        "頭をなでてください。軽くたたくと目を覚ましたり気づいたりします。話している最中に触れると静かになります。",
        "摸摸我的头。轻拍一下我就会醒来或注意到你，我说话时摸一下我就会安静。",
        "제 머리를 쓰다듬어 주세요. 톡 치면 깨어나거나 집중하고, 말하는 중에 만지면 조용해져요.",
        "Caressez-moi la tête. Une petite tape me réveille ou attire mon attention, et une caresse pendant que je parle me fait taire.",
        "Ae mit hoved. Et let tryk vækker mig eller fanger min opmærksomhed, og en berøring, mens jeg taler, får mig til at tie stille.",
        "Acaríciame la cabeza. Un toquecito me despierta o llama mi atención, y si me tocas mientras hablo, me callo.",
    ]),
    ("Whenever you want me, start with 'Hey Lamp'. Give it a try when I stop talking.", [
        "Khi nào cần mình, bạn bắt đầu bằng 'Hey Lamp' nhé. Thử nói khi mình ngừng nói nha.",
        "私に用があるときは「Hey Lamp」から始めてください。私が話し終わったら、試してみてください。",
        "需要我时，先说“Hey Lamp”。等我说完，你来试试。",
        "제가 필요할 때는 'Hey Lamp'로 시작해 주세요. 제가 말을 마치면 한번 해 보세요.",
        "Quand vous avez besoin de moi, commencez par « Hey Lamp ». Essayez quand j'aurai fini de parler.",
        "Når du vil have fat i mig, så start med »Hey Lamp«. Prøv det, når jeg er færdig med at tale.",
        "Cuando me necesites, empieza con 'Hey Lamp'. Pruébalo cuando termine de hablar.",
    ]),
    ("That's me! Say 'Hey Lamp' whenever you need me.", [
        "Mình đây! Cứ nói 'Hey Lamp' mỗi khi cần mình nhé.",
        "私です！必要なときはいつでも「Hey Lamp」と呼んでください。",
        "就是我！需要我时，随时说“Hey Lamp”。",
        "저예요! 필요할 때마다 'Hey Lamp'라고 불러 주세요.",
        "C'est moi ! Dites « Hey Lamp » chaque fois que vous avez besoin de moi.",
        "Det er mig! Sig »Hey Lamp«, når du har brug for mig.",
        "¡Esa soy yo! Di 'Hey Lamp' cuando me necesites.",
    ]),
    ("Almost! Say 'Hey Lamp' one more time, a little louder.", [
        "Gần được rồi! Nói 'Hey Lamp' thêm một lần nữa, to hơn chút nhé.",
        "あと少しです！もう一度、少し大きな声で「Hey Lamp」と言ってください。",
        "差一点！再说一次“Hey Lamp”，稍微大声一点。",
        "거의 됐어요! 'Hey Lamp'를 조금 더 크게 한 번만 더 말해 주세요.",
        "Presque ! Dites encore une fois « Hey Lamp », un peu plus fort.",
        "Næsten! Sig »Hey Lamp« én gang til, lidt højere.",
        "¡Casi! Di 'Hey Lamp' una vez más, un poco más fuerte.",
    ]),
    ("No worries. Just say 'Hey Lamp' whenever you need me.", [
        "Không sao đâu. Cứ nói 'Hey Lamp' mỗi khi cần mình nhé.",
        "大丈夫です。必要なときはいつでも「Hey Lamp」と呼んでください。",
        "没关系。需要我时，说“Hey Lamp”就好。",
        "괜찮아요. 필요할 때마다 'Hey Lamp'라고 불러 주세요.",
        "Pas de souci. Dites simplement « Hey Lamp » quand vous avez besoin de moi.",
        "Det gør ikke noget. Sig bare »Hey Lamp«, når du har brug for mig.",
        "No te preocupes. Solo di 'Hey Lamp' cuando me necesites.",
    ]),
    // How to call the lamp, ending the closing of the walk led from the app
    // (`app_leads::CALL_GUIDE`, the owner, 11 Dec): the call and the
    // question in one breath, "Hey Lamp" never translated.
    ("Whenever you need me, just say 'Hey Lamp' and then your question, like 'Hey Lamp, what time is it?'", [
        "Khi cần mình, bạn chỉ cần nói 'Hey Lamp' rồi hỏi luôn điều bạn muốn, ví dụ 'Hey Lamp, mấy giờ rồi?'",
        "私に用があるときは、「Hey Lamp」に続けてそのまま質問してください。たとえば「Hey Lamp、今何時？」のように。",
        "需要我的时候，说“Hey Lamp”，接着直接说你的问题，比如“Hey Lamp，现在几点了？”",
        "제가 필요할 때는 'Hey Lamp'라고 하고 바로 질문해 주세요. 예를 들면 'Hey Lamp, 지금 몇 시야?'처럼요.",
        "Quand vous avez besoin de moi, dites simplement « Hey Lamp » suivi de votre question, par exemple « Hey Lamp, quelle heure est-il ? »",
        "Når du har brug for mig, så sig bare »Hey Lamp« og derefter dit spørgsmål, for eksempel »Hey Lamp, hvad er klokken?«",
        "Cuando me necesites, solo di 'Hey Lamp' y luego tu pregunta, por ejemplo 'Hey Lamp, ¿qué hora es?'",
    ]),
    ("Want to see something fun? Say 'Hey Lamp, turn blue.'", [
        "Muốn xem điều thú vị không? Nói 'Hey Lamp, chuyển sang màu xanh dương.' nhé.",
        "楽しいことを見てみませんか？「Hey Lamp、青にして」と言ってください。",
        "想看点有趣的吗？说“Hey Lamp，变成蓝色。”",
        "재미있는 걸 보고 싶으세요? 'Hey Lamp, 파란색으로 바꿔 줘.'라고 말해 보세요.",
        "Envie de voir quelque chose d'amusant ? Dites « Hey Lamp, passe au bleu. »",
        "Vil du se noget sjovt? Sig »Hey Lamp, bliv blå.«",
        "¿Quieres ver algo divertido? Di 'Hey Lamp, ponte azul.'",
    ]),
    ("Ta-da! That's a skill. I can learn lots of them.", [
        "Ta-da! Đó là một kỹ năng. Mình có thể học nhiều kỹ năng lắm.",
        "じゃーん！これがスキルです。いろいろ覚えられますよ。",
        "看！这就是一个技能。我能学会好多呢。",
        "짜잔! 이런 게 스킬이에요. 저는 많은 스킬을 배울 수 있어요.",
        "Et voilà ! C'est une compétence. Je peux en apprendre plein.",
        "Ta-da! Det er en færdighed. Jeg kan lære en masse af dem.",
        "¡Tadá! Eso es una habilidad. Puedo aprender muchísimas.",
    ]),
    ("Now let's make one together. Tell me something you'd like, like 'Hey Lamp, remind me to drink water every 30 minutes.'", [
        "Giờ mình cùng tạo một kỹ năng nhé. Bạn nói điều bạn muốn, chẳng hạn 'Hey Lamp, nhắc mình uống nước mỗi 30 phút.'",
        "では、一緒に一つ作りましょう。「Hey Lamp、30分ごとに水を飲むように教えて」など、してほしいことを言ってください。",
        "现在我们一起来做一个。告诉我你想要什么，比如“Hey Lamp，每30分钟提醒我喝水。”",
        "이제 함께 하나 만들어 봐요. 'Hey Lamp, 30분마다 물 마시라고 알려 줘.'처럼 원하는 걸 말해 주세요.",
        "Maintenant, créons-en une ensemble. Dites-moi ce que vous aimeriez, par exemple « Hey Lamp, rappelle-moi de boire de l'eau toutes les 30 minutes. »",
        "Lad os nu lave en sammen. Fortæl mig noget, du gerne vil have, for eksempel »Hey Lamp, mind mig om at drikke vand hver 30. minut.«",
        "Ahora hagamos una juntos. Dime algo que te gustaría, por ejemplo 'Hey Lamp, recuérdame tomar agua cada 30 minutos.'",
    ]),
    ("I made {skill}. You can change it any time in the app.", [
        "Mình đã tạo {skill}. Bạn có thể đổi bất cứ lúc nào trong app.",
        "{skill}を作りました。アプリでいつでも変更できます。",
        "我做好了{skill}。你随时可以在 App 里修改。",
        "{skill}을 만들었어요. 언제든 앱에서 바꿀 수 있어요.",
        "J'ai créé {skill}. Vous pouvez la modifier à tout moment dans l'application.",
        "Jeg har lavet {skill}. Du kan ændre den når som helst i appen.",
        "Hice {skill}. Puedes cambiarla cuando quieras en la app.",
    ]),
    ("Just a moment, I'm getting my latest update.", [
        "Chờ mình một chút nhé, mình đang tải bản cập nhật mới nhất.",
        "少しお待ちください。最新の更新を取得しています。",
        "稍等一下，我正在获取最新更新。",
        "잠깐만 기다려 주세요. 최신 업데이트를 받고 있어요.",
        "Un instant, je récupère ma dernière mise à jour.",
        "Et øjeblik, jeg henter min nyeste opdatering.",
        "Un momento, estoy descargando mi última actualización.",
    ]),
    ("My software update is finished.", [
        "Mình đã cập nhật phần mềm xong rồi.",
        "ソフトウェアの更新が終わりました。",
        "我的软件更新完成了。",
        "소프트웨어 업데이트가 끝났어요.",
        "La mise à jour de mon logiciel est terminée.",
        "Min softwareopdatering er færdig.",
        "La actualización de mi software terminó.",
    ]),
    ("All set!", [
        "Xong rồi!", "準備できました！", "准备好了！", "준비됐어요!", "Tout est prêt !",
        "Så er alt klar!",
        "¡Todo listo!",
    ]),
    ("Thanks for your patience. There are lots of skills in the Store, in the app. Now it's your turn: say 'Hey Lamp' and ask me anything. Talk to me often, the more we chat, the better I get to know you. Have fun!", [
        "Cảm ơn bạn đã kiên nhẫn. Có nhiều kỹ năng trong Store ở trong app. Giờ đến lượt bạn: nói 'Hey Lamp' rồi hỏi mình bất cứ điều gì. Nói chuyện với mình thường xuyên nhé, càng trò chuyện mình càng hiểu bạn hơn. Chúc bạn vui!",
        "お付き合いありがとうございました。アプリのStoreにはたくさんのスキルがあります。今度はあなたの番です。「Hey Lamp」と呼んで何でも聞いてください。たくさん話しかけてくださいね。話すほど、あなたのことがわかってきます。楽しんでください！",
        "谢谢你的耐心。App 的 Store 里有很多技能。现在轮到你了：说“Hey Lamp”，问我任何问题。常和我聊天吧，聊得越多，我就越了解你。玩得开心！",
        "기다려 줘서 고마워요. 앱의 Store에는 많은 스킬이 있어요. 이제 당신 차례예요. 'Hey Lamp'라고 말하고 무엇이든 물어보세요. 자주 이야기해 주세요. 대화할수록 당신을 더 잘 알게 돼요. 즐겁게 지내요!",
        "Merci de votre patience. Il y a plein de compétences dans le Store, dans l'app. À vous maintenant : dites « Hey Lamp » et demandez-moi ce que vous voulez. Parlez-moi souvent : plus on discute, mieux je vous connais. Amusez-vous bien !",
        "Tak for din tålmodighed. Der er masser af færdigheder i Store, i appen. Nu er det din tur: sig »Hey Lamp«, og spørg mig om hvad som helst. Snak tit med mig, jo mere vi snakker, jo bedre lærer jeg dig at kende. God fornøjelse!",
        "Gracias por tu paciencia. Hay muchas habilidades en la Store, en la app. Ahora te toca a ti: di 'Hey Lamp' y pregúntame lo que quieras. Háblame seguido: mientras más conversemos, mejor te voy a conocer. ¡Que te diviertas!",
    ]),
    // The walk Lamp leads by voice (#8871, `onboarding::walk_v2`).
    ("Sit where you usually do and look at me, so I always know where to find you.", [
        "Bạn ngồi chỗ quen thuộc và nhìn mình nhé, để mình luôn biết tìm bạn ở đâu.",
        "いつもの場所に座って、私を見てください。いつでもあなたを見つけられるように。",
        "坐在你平时坐的地方，看着我，这样我总能找到你。",
        "평소 앉는 자리에 앉아서 저를 봐 주세요. 그래야 늘 당신을 찾을 수 있어요.",
        "Asseyez-vous à votre place habituelle et regardez-moi, pour que je sache toujours où vous trouver.",
        "Sæt dig, hvor du plejer, og kig på mig, så jeg altid ved, hvor jeg kan finde dig.",
        "Siéntate donde sueles sentarte y mírame, así siempre sé dónde encontrarte.",
    ]),
    ("There you are.", [
        "Thấy bạn rồi.",
        "見えました。",
        "看到你了。",
        "보여요.",
        "Vous voilà.",
        "Der er du.",
        "Ahí estás.",
    ]),
    ("Pet my head. That's how you can say hi or hush me without a word.", [
        "Vuốt đầu mình nhé. Vậy là bạn chào hay bảo mình im mà không cần nói.",
        "頭をなでてください。言葉なしで、あいさつしたり静かにさせたりできます。",
        "摸摸我的头。这样不用说话就能跟我打招呼，或让我安静。",
        "제 머리를 쓰다듬어 주세요. 말없이 인사하거나 조용히 시킬 수 있어요.",
        "Caressez-moi la tête. C'est dire bonjour ou me faire taire sans un mot.",
        "Ae mit hoved. Sådan kan du sige hej eller få mig til at tie stille uden et ord.",
        "Acaríciame la cabeza. Así puedes saludarme o hacerme callar sin decir nada.",
    ]),
    ("Mmm, nice.", [
        "Ưm, dễ chịu quá.",
        "うーん、気持ちいい。",
        "嗯，真舒服。",
        "음, 좋아요.",
        "Mmm, agréable.",
        "Mmm, dejligt.",
        "Mmm, qué lindo.",
    ]),
    // The walk v2's phase 2 (#8871): coached re-asks, missing hardware and
    // Call Lamp.
    ("I can't see you yet. Sit in front of me and look my way.", [
        "Mình chưa thấy bạn. Ngồi trước mặt mình và nhìn về phía mình nhé.",
        "まだ見えません。私の前に座って、こちらを見てください。",
        "我还看不到你。坐到我前面，看着我。",
        "아직 안 보여요. 제 앞에 앉아서 저를 봐 주세요.",
        "Je ne vous vois pas encore. Asseyez-vous devant moi et regardez-moi.",
        "Jeg kan ikke se dig endnu. Sæt dig foran mig, og kig hen på mig.",
        "Todavía no te veo. Siéntate frente a mí y mírame.",
    ]),
    ("Come sit where you usually do, facing me.", [
        "Lại ngồi chỗ quen thuộc của bạn, quay về phía mình nhé.",
        "いつもの場所に座って、こちらを向いてください。",
        "来你平时坐的地方坐下，面向我。",
        "평소 앉는 자리에 앉아서 저를 향해 주세요.",
        "Venez vous asseoir à votre place habituelle, face à moi.",
        "Kom og sæt dig, hvor du plejer, med ansigtet mod mig.",
        "Ven a sentarte donde sueles, de frente a mí.",
    ]),
    ("Just look at me from your seat for a moment.", [
        "Chỉ cần nhìn mình từ chỗ bạn ngồi một chút thôi.",
        "座ったまま、少しだけこちらを見てください。",
        "坐在座位上看我一会儿就好。",
        "앉은 자리에서 잠깐만 저를 봐 주세요.",
        "Regardez-moi juste un instant depuis votre place.",
        "Kig bare på mig fra din plads et øjeblik.",
        "Solo mírame un momento desde tu lugar.",
    ]),
    ("Pet the top of my head, right here.", [
        "Vuốt đỉnh đầu mình nhé, ngay đây này.",
        "頭のてっぺんをなでてください、ここです。",
        "摸摸我的头顶，就是这里。",
        "제 머리 위를 쓰다듬어 주세요, 바로 여기요.",
        "Caressez le haut de ma tête, juste ici.",
        "Ae toppen af mit hoved, lige her.",
        "Acaríciame la parte de arriba de la cabeza, justo aquí.",
    ]),
    ("Just a light tap on top.", [
        "Chỉ cần chạm nhẹ lên đỉnh đầu thôi.",
        "上を軽くトンとたたくだけで大丈夫です。",
        "在顶上轻轻拍一下就好。",
        "위쪽을 가볍게 톡 쳐 주기만 하면 돼요.",
        "Juste une petite tape sur le dessus.",
        "Bare et let tryk på toppen.",
        "Solo un toquecito arriba.",
    ]),
    ("Touch the top of my head, gently.", [
        "Chạm nhẹ nhàng lên đỉnh đầu mình nhé.",
        "頭のてっぺんに、そっと触れてください。",
        "轻轻碰一下我的头顶。",
        "제 머리 위를 살짝 만져 주세요.",
        "Touchez doucement le haut de ma tête.",
        "Rør blidt ved toppen af mit hoved.",
        "Tócame la parte de arriba de la cabeza, con suavidad.",
    ]),
    ("Try it: Hey Lamp, turn blue.", [
        "Thử đi: Hey Lamp, chuyển sang màu xanh dương.",
        "やってみて：Hey Lamp、青にして。",
        "试试看：Hey Lamp，变成蓝色。",
        "해 보세요: Hey Lamp, 파란색으로 바꿔 줘.",
        "Essayez : Hey Lamp, passe au bleu.",
        "Prøv det: Hey Lamp, bliv blå.",
        "Pruébalo: Hey Lamp, ponte azul.",
    ]),
    ("Say 'Hey Lamp, turn blue', and watch my light.", [
        "Nói 'Hey Lamp, chuyển sang màu xanh dương', rồi xem đèn của mình nhé.",
        "「Hey Lamp、青にして」と言って、私の光を見てください。",
        "说“Hey Lamp，变成蓝色”，然后看我的灯光。",
        "'Hey Lamp, 파란색으로 바꿔 줘'라고 말하고 제 불빛을 보세요.",
        "Dites « Hey Lamp, passe au bleu » et regardez ma lumière.",
        "Sig »Hey Lamp, bliv blå«, og hold øje med mit lys.",
        "Di 'Hey Lamp, ponte azul' y mira mi luz.",
    ]),
    ("Just ask me for a colour, like blue.", [
        "Cứ bảo mình đổi màu, ví dụ màu xanh dương.",
        "色をお願いしてみて。たとえば青。",
        "让我换个颜色就行，比如蓝色。",
        "색깔을 말해 보세요. 파란색처럼요.",
        "Demandez-moi juste une couleur, comme le bleu.",
        "Bed mig bare om en farve, for eksempel blå.",
        "Solo pídeme un color, por ejemplo azul.",
    ]),
    ("Try: remind me to drink water every 30 minutes.", [
        "Thử nói: nhắc tôi uống nước mỗi 30 phút.",
        "言ってみて：30分ごとに水を飲むよう知らせて。",
        "试试说：每30分钟提醒我喝水。",
        "이렇게 말해 보세요: 30분마다 물 마시라고 알려 줘.",
        "Essayez : rappelle-moi de boire de l'eau toutes les 30 minutes.",
        "Prøv: mind mig om at drikke vand hver 30. minut.",
        "Prueba: recuérdame tomar agua cada 30 minutos.",
    ]),
    ("Tell me one thing to do for you, like a reminder.", [
        "Nói mình một việc để làm giúp bạn, như một lời nhắc.",
        "私にしてほしいことを一つ教えてください。たとえばリマインダー。",
        "告诉我一件要帮你做的事，比如一个提醒。",
        "제가 해 드릴 일 하나를 말해 주세요. 알림 같은 거요.",
        "Dites-moi une chose à faire pour vous, comme un rappel.",
        "Fortæl mig én ting, jeg kan gøre for dig, for eksempel en påmindelse.",
        "Dime una cosa que pueda hacer por ti, por ejemplo un recordatorio.",
    ]),
    ("My head pads aren't working right now, so we'll skip touch.", [
        "Cảm biến trên đầu mình đang không hoạt động, nên mình bỏ qua bước chạm nhé.",
        "頭のセンサーが今は動いていないので、タッチは飛ばしますね。",
        "我头上的感应区现在不能用，所以我们跳过触摸。",
        "지금 머리 센서가 작동하지 않아서 터치는 건너뛸게요.",
        "Les capteurs de ma tête ne marchent pas pour l'instant, alors on passe le toucher.",
        "Puderne på mit hoved virker ikke lige nu, så vi springer berøring over.",
        "Los sensores de mi cabeza no funcionan ahora, así que nos saltamos el toque.",
    ]),
    ("My camera's off, so I'll learn where you sit later.", [
        "Camera của mình đang tắt, nên mình sẽ học chỗ bạn ngồi sau nhé.",
        "カメラがオフなので、座る場所はあとで覚えますね。",
        "我的摄像头关着，所以之后再记住你坐在哪里。",
        "카메라가 꺼져 있어서 앉는 자리는 나중에 배울게요.",
        "Ma caméra est éteinte, alors j'apprendrai votre place plus tard.",
        "Mit kamera er slukket, så jeg lærer, hvor du sidder, senere.",
        "Mi cámara está apagada, así que más adelante aprendo dónde te sientas.",
    ]),
    ("Say 'Hey Lamp' three times, so I learn your voice from your seat and never miss you.", [
        "Nói 'Hey Lamp' ba lần nhé, để mình học giọng bạn từ chỗ bạn ngồi và không bao giờ bỏ lỡ bạn.",
        "「Hey Lamp」と3回言ってください。座った場所からの声を覚えて、聞き逃さないように。",
        "说三次“Hey Lamp”，让我从你的座位学会你的声音，再也不会错过你。",
        "'Hey Lamp'를 세 번 말해 주세요. 앉은 자리에서 목소리를 배워 절대 놓치지 않을게요.",
        "Dites « Hey Lamp » trois fois, pour que j'apprenne votre voix depuis votre place et ne vous manque jamais.",
        "Sig »Hey Lamp« tre gange, så jeg lærer din stemme at kende fra din plads og aldrig overhører dig.",
        "Di 'Hey Lamp' tres veces, así aprendo tu voz desde tu lugar y nunca dejo de escucharte.",
    ]),
    ("Got it, two more.", [
        "Được rồi, thêm hai lần nữa.",
        "OK、あと2回。",
        "好的，还有两次。",
        "좋아요, 두 번 더요.",
        "C'est noté, encore deux.",
        "Forstået, to gange til.",
        "Listo, dos más.",
    ]),
    ("One more.", [
        "Thêm một lần nữa.",
        "あと1回。",
        "再一次。",
        "한 번 더요.",
        "Encore une.",
        "Én gang til.",
        "Una más.",
    ]),
    ("I didn't catch that. Try again when I stop talking.", [
        "Mình chưa nghe rõ. Thử lại khi mình nói xong nhé.",
        "聞き取れませんでした。私が話し終えたら、もう一度どうぞ。",
        "我没听清。等我说完再试一次。",
        "잘 못 들었어요. 제 말이 끝나면 다시 해 보세요.",
        "Je n'ai pas bien entendu. Réessayez quand j'ai fini de parler.",
        "Det fangede jeg ikke. Prøv igen, når jeg er færdig med at tale.",
        "No te entendí. Inténtalo de nuevo cuando termine de hablar.",
    ]),
    ("Wait till I finish, then say it.", [
        "Đợi mình nói xong rồi hãy nói nhé.",
        "私が話し終わるまで待ってから言ってください。",
        "等我说完再说。",
        "제 말이 끝날 때까지 기다렸다가 말해 주세요.",
        "Attendez que j'aie fini, puis dites-le.",
        "Vent, til jeg er færdig, og sig det så.",
        "Espera a que termine y después dilo.",
    ]),
    ("Say 'Hey Lamp' a bit louder.", [
        "Nói 'Hey Lamp' to hơn một chút nhé.",
        "「Hey Lamp」をもう少し大きな声で。",
        "“Hey Lamp”说得再大声一点。",
        "'Hey Lamp'를 조금 더 크게 말해 주세요.",
        "Dites « Hey Lamp » un peu plus fort.",
        "Sig »Hey Lamp« lidt højere.",
        "Di 'Hey Lamp' un poco más fuerte.",
    ]),
    ("Come a little closer.", [
        "Lại gần mình một chút nhé.",
        "もう少し近くに来てください。",
        "再靠近一点。",
        "조금 더 가까이 와 주세요.",
        "Approchez-vous un peu.",
        "Kom lidt tættere på.",
        "Acércate un poquito.",
    ]),
    ("Just say 'Hey Lamp'.", [
        "Chỉ cần nói 'Hey Lamp'.",
        "「Hey Lamp」と言うだけで大丈夫です。",
        "只要说“Hey Lamp”就行。",
        "'Hey Lamp'라고만 말하면 돼요.",
        "Dites simplement « Hey Lamp ».",
        "Sig bare »Hey Lamp«.",
        "Solo di 'Hey Lamp'.",
    ]),
    ("Can I remember your face? Then I'll know it's you, not a guest. It stays on this lamp.", [
        "Mình nhớ khuôn mặt bạn được không? Vậy mình sẽ biết là bạn, không phải khách. Nó chỉ ở trên đèn này.",
        "お顔を覚えてもいいですか？お客さんではなく、あなただとわかります。このLampの中だけに残ります。",
        "我可以记住你的脸吗？这样我就知道是你，不是客人。它只留在这盏灯上。",
        "얼굴을 기억해도 될까요? 손님이 아니라 당신인 걸 알 수 있어요. 이 램프에만 남아요.",
        "Puis-je retenir votre visage ? Je saurai que c'est vous, pas un invité. Il reste sur cette lampe.",
        "Må jeg huske dit ansigt? Så ved jeg, at det er dig og ikke en gæst. Det bliver på denne lampe.",
        "¿Puedo recordar tu cara? Así sabré que eres tú y no una visita. Se queda en esta lámpara.",
    ]),
    ("We'll do this later.", [
        "Mình làm phần này sau nhé.",
        "これはあとでやりましょう。",
        "这个我们稍后再做。",
        "이건 나중에 해요.",
        "On fera ça plus tard.",
        "Det gør vi senere.",
        "Lo hacemos más tarde.",
    ]),
    ("Say 'Hey Lamp, turn blue.' See how easy asking is.", [
        "Hãy nói 'Hey Lamp, đổi sang màu xanh dương.' Xem nhờ mình dễ thế nào.",
        "「Hey Lamp、青にして」と言ってください。頼むのがどれだけ簡単かわかります。",
        "说'Hey Lamp，变成蓝色。'看看请我帮忙有多简单。",
        "'Hey Lamp, 파란색으로 바꿔 줘'라고 말해 보세요. 부탁이 얼마나 쉬운지 보세요.",
        "Dites « Hey Lamp, passe au bleu. » Vous verrez comme c'est simple.",
        "Sig »Hey Lamp, bliv blå.« Se, hvor nemt det er at spørge.",
        "Di 'Hey Lamp, ponte azul.' Mira qué fácil es pedir algo.",
    ]),
    ("Just say: turn blue.", [
        "Chỉ cần nói: đổi sang màu xanh dương.",
        "「青にして」と言うだけです。",
        "只要说：变成蓝色。",
        "그냥 '파란색으로 바꿔 줘'라고 하세요.",
        "Dites simplement : passe au bleu.",
        "Sig bare: bliv blå.",
        "Solo di: ponte azul.",
    ]),
    ("See? Just ask.", [
        "Thấy chưa? Cứ nhờ là được.",
        "ほらね？頼むだけです。",
        "看到了吗？说一声就行。",
        "봤죠? 말만 하면 돼요.",
        "Vous voyez ? Il suffit de demander.",
        "Kan du se? Bare spørg.",
        "¿Ves? Solo pídelo.",
    ]),
    ("Okay, we'll skip trying a skill for now.", [
        "Được, mình bỏ qua phần thử kỹ năng lúc này nhé.",
        "わかりました、スキルを試すのは今はやめておきましょう。",
        "好的，试技能这一步先跳过。",
        "알겠어요, 스킬 써 보기는 지금은 건너뛸게요.",
        "D'accord, on passe l'essai d'une compétence pour l'instant.",
        "Okay, vi springer over at prøve en færdighed for nu.",
        "Está bien, por ahora nos saltamos probar una habilidad.",
    ]),
    ("Earlier we skipped trying a skill. Let's try it now.", [
        "Lúc nãy mình bỏ qua phần thử kỹ năng. Giờ thử nhé.",
        "さっきはスキルを試すのを飛ばしました。今やってみましょう。",
        "刚才我们跳过了试技能。现在试试吧。",
        "아까 스킬 써 보기를 건너뛰었어요. 지금 해 봐요.",
        "Tout à l'heure, on a passé l'essai d'une compétence. Essayons maintenant.",
        "Før sprang vi over at prøve en færdighed. Lad os prøve det nu.",
        "Antes nos saltamos probar una habilidad. Probemos ahora.",
    ]),
    ("Teach me something you'd like, for example 'remind me to drink water every 30 minutes'.", [
        "Dạy mình một điều bạn thích, ví dụ 'nhắc tôi uống nước mỗi 30 phút'.",
        "やってほしいことを教えてください。たとえば「30分ごとに水を飲むよう知らせて」。",
        "教我一件你想让我做的事，比如'每 30 分钟提醒我喝水'。",
        "원하는 걸 가르쳐 주세요. 예를 들면 '30분마다 물 마시라고 알려 줘'.",
        "Apprenez-moi une chose que vous aimeriez, par exemple « rappelle-moi de boire de l'eau toutes les 30 minutes ».",
        "Lær mig noget, du gerne vil have, for eksempel »mind mig om at drikke vand hver 30. minut«.",
        "Enséñame algo que te gustaría, por ejemplo 'recuérdame tomar agua cada 30 minutos'.",
    ]),
    ("Or: turn the light warm at 8 pm, or tell me to stand up every hour.", [
        "Hoặc: bật đèn vàng ấm lúc 8 giờ tối, hay nhắc tôi đứng dậy mỗi giờ.",
        "ほかにも「夜8時に明かりを暖かくして」や「1時間ごとに立つよう言って」もできます。",
        "或者：晚上 8 点把灯调暖，或者每小时提醒我站起来。",
        "아니면: 저녁 8시에 불빛을 따뜻하게 해 줘, 또는 한 시간마다 일어나라고 말해 줘.",
        "Ou : passe la lumière en chaud à 20 h, ou dis-moi de me lever toutes les heures.",
        "Eller: gør lyset varmt klokken 20, eller sig til mig, at jeg skal rejse mig hver time.",
        "O: pon la luz cálida a las 8 de la noche, o recuérdame levantarme cada hora.",
    ]),
    ("I made {skill}. Change it any time in the app.", [
        "Mình đã tạo {skill}. Bạn đổi được bất cứ lúc nào trong app.",
        "{skill}を作りました。アプリでいつでも変えられます。",
        "我做好了{skill}。随时可以在 App 里修改。",
        "{skill}을(를) 만들었어요. 앱에서 언제든 바꿀 수 있어요.",
        "J'ai créé {skill}. Modifiable à tout moment dans l'app.",
        "Jeg har lavet {skill}. Ret den når som helst i appen.",
        "Hice {skill}. Cámbiala cuando quieras en la app.",
    ]),
    ("Okay, we'll skip making a skill for now.", [
        "Được, mình bỏ qua phần tạo kỹ năng lúc này nhé.",
        "わかりました、スキルを作るのは今はやめておきましょう。",
        "好的，做技能这一步先跳过。",
        "알겠어요, 스킬 만들기는 지금은 건너뛸게요.",
        "D'accord, on passe la création d'une compétence pour l'instant.",
        "Okay, vi springer over at lave en færdighed for nu.",
        "Está bien, por ahora nos saltamos crear una habilidad.",
    ]),
    ("Earlier we skipped making a skill. Let's try it now.", [
        "Lúc nãy mình bỏ qua phần tạo kỹ năng. Giờ thử nhé.",
        "さっきはスキルを作るのを飛ばしました。今やってみましょう。",
        "刚才我们跳过了做技能。现在试试吧。",
        "아까 스킬 만들기를 건너뛰었어요. 지금 해 봐요.",
        "Tout à l'heure, on a passé la création d'une compétence. Essayons maintenant.",
        "Før sprang vi over at lave en færdighed. Lad os prøve det nu.",
        "Antes nos saltamos crear una habilidad. Probemos ahora.",
    ]),
    ("Let's get set up first! It'll only take a few minutes. Please follow my instructions step-by-step, and once we're done, you can ask me anything. Sit where you usually sit and look at me. I'll tell you when I see you.", [
        "Mình cùng cài đặt trước nhé! Chỉ mất vài phút thôi. Bạn làm theo từng bước mình hướng dẫn, xong rồi thì hỏi mình gì cũng được. Bạn ngồi chỗ quen thuộc và nhìn về phía mình. Khi thấy bạn, mình sẽ báo.",
        "まずは設定をしましょう！数分で終わります。私の案内に沿って一つずつ進めてください。終わったら、何でも聞いてくださいね。いつも座る場所に座って、私の方を見てください。見えたらお知らせします。",
        "我们先来设置一下吧！只要几分钟。请按我的提示一步一步来，完成后你可以问我任何问题。请坐在你平时坐的地方，看着我。看到你时我会告诉你。",
        "먼저 설정부터 시작할게요! 몇 분이면 끝나요. 제 안내에 따라 하나씩 해 주세요. 다 끝나면 무엇이든 물어보셔도 돼요. 평소 앉는 자리에 앉아 저를 바라봐 주세요. 얼굴이 보이면 알려 드릴게요.",
        "Commençons par la configuration ! Cela ne prend que quelques minutes. Suivez mes instructions étape par étape, et une fois terminé, vous pourrez me demander ce que vous voulez. Asseyez-vous là où vous vous asseyez d'habitude et regardez-moi. Je vous dirai quand je vous vois.",
        "Lad os komme i gang med opsætningen! Det tager kun et par minutter. Følg mine instruktioner trin for trin, og når vi er færdige, kan du spørge mig om hvad som helst. Sæt dig, hvor du plejer at sidde, og kig på mig. Jeg siger til, når jeg kan se dig.",
        "¡Primero hagamos la configuración! Solo toma unos minutos. Sigue mis instrucciones paso a paso y, cuando terminemos, puedes preguntarme lo que quieras. Siéntate donde sueles sentarte y mírame. Te aviso cuando te vea.",
    ]),
    ("Sit where you usually sit and look at me. I'll tell you when I see you.", [
        "Bạn ngồi chỗ quen thuộc và nhìn về phía mình. Khi thấy bạn, mình sẽ báo.",
        "いつも座る場所に座って、私の方を見てください。見えたらお知らせします。",
        "请坐在你平时坐的地方，看着我。看到你时我会告诉你。",
        "평소 앉는 자리에 앉아 저를 바라봐 주세요. 얼굴이 보이면 알려 드릴게요.",
        "Asseyez-vous là où vous vous asseyez d'habitude et regardez-moi. Je vous dirai quand je vous vois.",
        "Sæt dig, hvor du plejer at sidde, og kig på mig. Jeg siger til, når jeg kan se dig.",
        "Siéntate donde sueles sentarte y mírame. Te aviso cuando te vea.",
    ]),
    ("Okay, we'll skip where you sit for now.", [
        "Được rồi, tạm bỏ qua phần chỗ ngồi nhé.",
        "わかりました。座る場所は、いったん飛ばしますね。",
        "好的，座位这一步我们先跳过。",
        "알겠어요. 앉는 자리는 일단 건너뛸게요.",
        "D'accord, on passe l'étape de votre place pour l'instant.",
        "Okay, vi springer over, hvor du sidder, for nu.",
        "Está bien, por ahora nos saltamos dónde te sientas.",
    ]),
    ("One more thing: sit where you usually sit and look at me. I'll tell you when I see you.", [
        "Còn một việc nữa: bạn ngồi chỗ quen thuộc và nhìn về phía mình. Khi thấy bạn, mình sẽ báo.",
        "もう一つだけ。いつも座る場所に座って、私の方を見てください。見えたらお知らせします。",
        "还有一件事：请坐在你平时坐的地方，看着我。看到你时我会告诉你。",
        "아, 아직 안 한 게 하나 있어요. 평소 앉는 자리에 앉아 저를 바라봐 주세요. 얼굴이 보이면 알려 드릴게요.",
        "Encore une chose : asseyez-vous là où vous vous asseyez d'habitude et regardez-moi. Je vous dirai quand je vous vois.",
        "En ting mere: sæt dig, hvor du plejer at sidde, og kig på mig. Jeg siger til, når jeg kan se dig.",
        "Una cosa más: siéntate donde sueles sentarte y mírame. Te aviso cuando te vea.",
    ]),
    ("What should I call you?", [
        "Mình nên gọi bạn là gì?",
        "何とお呼びすればいいですか？",
        "我该怎么称呼你？",
        "어떻게 불러 드릴까요?",
        "Comment dois-je vous appeler ?",
        "Hvad skal jeg kalde dig?",
        "¿Cómo quieres que te llame?",
    ]),
    ("May I remember your face, so I know you next time?", [
        "Mình nhớ khuôn mặt bạn được không, để lần sau nhận ra bạn?",
        "次に会ったときわかるように、お顔を覚えてもいいですか？",
        "我可以记住你的脸吗？这样下次我就能认出你。",
        "다음에 알아볼 수 있게 얼굴을 기억해도 될까요?",
        "Puis-je retenir votre visage, pour vous reconnaître la prochaine fois ?",
        "Må jeg huske dit ansigt, så jeg kender dig næste gang?",
        "¿Puedo recordar tu cara, para reconocerte la próxima vez?",
    ]),
    ("That's fine. You can tell me your name any time.", [
        "Không sao đâu. Lúc nào bạn cũng có thể cho mình biết tên.",
        "大丈夫です。お名前はいつでも教えてくださいね。",
        "没关系。你随时可以告诉我你的名字。",
        "괜찮아요. 이름은 언제든 알려 주세요.",
        "Pas de souci. Vous pourrez me dire votre prénom quand vous voudrez.",
        "Det er helt fint. Du kan fortælle mig dit navn når som helst.",
        "Está bien. Puedes decirme tu nombre cuando quieras.",
    ]),
    ("Earlier we didn't get to your name. Let's try it now.", [
        "Lúc nãy mình chưa kịp hỏi tên bạn. Giờ mình thử nhé.",
        "さっきはお名前を聞けませんでした。今やってみましょう。",
        "刚才我们还没问到你的名字。现在试试吧。",
        "아까는 이름을 여쭤보지 못했어요. 지금 여쭤볼게요.",
        "Tout à l'heure, on n'a pas eu le temps pour votre prénom. Essayons maintenant.",
        "Før nåede vi ikke til dit navn. Lad os prøve det nu.",
        "Antes no llegamos a tu nombre. Probemos ahora.",
    ]),
    // The lead's lines for the walk (#4080, 9 Nov).
    ("Sit where you usually sit, and look at me.", [
        "Bạn ngồi ở chỗ quen thuộc và nhìn mình nhé.",
        "いつもの席に座って、私を見てください。",
        "坐在你平时坐的地方，看着我。",
        "평소 앉는 자리에 앉아서 저를 봐 주세요.",
        "Asseyez-vous à votre place habituelle, et regardez-moi.",
        "Sæt dig, hvor du plejer at sidde, og kig på mig.",
        "Siéntate donde sueles sentarte y mírame.",
    ]),
    ("One more thing: sit where you usually sit, and look at me.", [
        "Còn một việc nữa: bạn ngồi ở chỗ quen thuộc và nhìn mình nhé.",
        "もう一つだけ。いつもの席に座って、私を見てください。",
        "还有一件事：坐在你平时坐的地方，看着我。",
        "아, 하나 더 있어요. 평소 앉는 자리에 앉아서 저를 봐 주세요.",
        "Encore une chose : asseyez-vous à votre place habituelle, et regardez-moi.",
        "En ting mere: sæt dig, hvor du plejer at sidde, og kig på mig.",
        "Una cosa más: siéntate donde sueles sentarte y mírame.",
    ]),
    ("I can't see you yet. Look at me for a moment.", [
        "Mình chưa thấy bạn. Bạn nhìn mình một chút nhé.",
        "まだ見えません。少しの間、私を見てください。",
        "我还看不到你。看着我一会儿。",
        "아직 안 보여요. 잠깐 저를 봐 주세요.",
        "Je ne vous vois pas encore. Regardez-moi un instant.",
        "Jeg kan ikke se dig endnu. Kig på mig et øjeblik.",
        "Todavía no te veo. Mírame un momento.",
    ]),
    ("There you are. I can see you.", [
        "Thấy bạn rồi. Mình nhìn thấy bạn rồi.",
        "いました。見えますよ。",
        "找到你了。我看到你了。",
        "거기 계셨네요. 잘 보여요.",
        "Vous voilà. Je vous vois.",
        "Der er du. Jeg kan se dig.",
        "Ahí estás. Ya te veo.",
    ]),
    ("No problem. You can turn me toward you any time.", [
        "Không sao. Lúc nào bạn cũng có thể xoay mình về phía bạn.",
        "大丈夫です。いつでも私をあなたの方に向けてください。",
        "没关系。你随时可以把我转向你。",
        "괜찮아요. 언제든 저를 당신 쪽으로 돌려 주세요.",
        "Pas de problème. Vous pourrez me tourner vers vous quand vous voudrez.",
        "Intet problem. Du kan dreje mig hen mod dig når som helst.",
        "No hay problema. Puedes girarme hacia ti cuando quieras.",
    ]),
    ("Pet the top of my head.", [
        "Bạn vuốt nhẹ đỉnh đầu mình nhé.",
        "私の頭のてっぺんをなでてください。",
        "摸摸我的头顶吧。",
        "제 머리 맨 위를 쓰다듬어 주세요.",
        "Caressez le haut de ma tête.",
        "Ae toppen af mit hoved.",
        "Acaríciame la parte de arriba de la cabeza.",
    ]),
    ("Gently, on top of my head.", [
        "Nhẹ nhàng thôi, trên đỉnh đầu mình.",
        "やさしく、頭のてっぺんを。",
        "轻轻地，在我头顶上。",
        "부드럽게, 제 머리 맨 위를요.",
        "Doucement, sur le haut de ma tête.",
        "Blidt, på toppen af mit hoved.",
        "Con suavidad, arriba de mi cabeza.",
    ]),
    ("May I remember your face, so I know you next time?", [
        "Mình nhớ khuôn mặt bạn nhé, để lần sau mình nhận ra bạn?",
        "次に会ったときにわかるように、顔を覚えてもいいですか？",
        "我可以记住你的脸吗？这样下次就能认出你。",
        "다음에 알아볼 수 있게 얼굴을 기억해도 될까요?",
        "Puis-je retenir votre visage, pour vous reconnaître la prochaine fois ?",
        "Må jeg huske dit ansigt, så jeg kender dig næste gang?",
        "¿Puedo recordar tu cara, para reconocerte la próxima vez?",
    ]),
    ("Mmm, that feels nice.", [
        "Ưm, dễ chịu quá.",
        "んー、気持ちいいです。",
        "嗯，好舒服。",
        "음, 기분 좋아요.",
        "Mmm, c'est agréable.",
        "Mmm, det føles dejligt.",
        "Mmm, qué agradable.",
    ]),
    ("That's okay. You can pet my head any time.", [
        "Không sao đâu. Lúc nào bạn cũng có thể vuốt đầu mình.",
        "大丈夫です。いつでも頭をなでてくださいね。",
        "没关系。你随时可以摸摸我的头。",
        "괜찮아요. 언제든 제 머리를 쓰다듬어 주세요.",
        "Pas de souci. Vous pourrez caresser ma tête quand vous voudrez.",
        "Det er okay. Du kan ae mit hoved når som helst.",
        "Está bien. Puedes acariciarme la cabeza cuando quieras.",
    ]),
    ("When you want me, start with 'Hey Lamp'. When I stop talking, give it a try.", [
        "Khi cần mình, bạn hãy bắt đầu bằng 'Hey Lamp'. Khi mình nói xong, bạn thử nhé.",
        "私を呼ぶときは、「Hey Lamp」から始めてください。私が話し終えたら、試してみてください。",
        "想找我的时候，先说“Hey Lamp”。等我说完，试一下吧。",
        "저를 부를 땐 'Hey Lamp'로 시작해 주세요. 제 말이 끝나면 한번 해 보세요.",
        "Quand vous voulez me parler, commencez par 'Hey Lamp'. Quand j'aurai fini de parler, essayez.",
        "Når du vil have fat i mig, så start med 'Hey Lamp'. Prøv det, når jeg er færdig med at tale.",
        "Cuando me necesites, empieza con 'Hey Lamp'. Cuando termine de hablar, pruébalo.",
    ]),
    ("That's me! Say 'Hey Lamp' whenever you need me.", [
        "Là mình đây! Khi nào cần mình, cứ nói 'Hey Lamp' nhé.",
        "はい、私です！用があるときは、いつでも「Hey Lamp」と言ってください。",
        "是我！需要我的时候，就说“Hey Lamp”。",
        "저예요! 제가 필요할 땐 언제든 'Hey Lamp'라고 말해 주세요.",
        "C'est moi ! Dites 'Hey Lamp' dès que vous avez besoin de moi.",
        "Det er mig! Sig 'Hey Lamp', når du har brug for mig.",
        "¡Esa soy yo! Di 'Hey Lamp' cuando me necesites.",
    ]),
    ("I didn't catch that. Try once more when I stop talking.", [
        "Mình chưa nghe rõ. Khi mình nói xong, bạn thử lại lần nữa nhé.",
        "聞き取れませんでした。私が話し終わったら、もう一度試してください。",
        "我没听清。等我说完，再试一次。",
        "잘 못 들었어요. 제가 말을 마치면 한 번 더 해 보세요.",
        "Je n'ai pas bien entendu. Réessayez quand j'aurai fini de parler.",
        "Det fangede jeg ikke. Prøv en gang til, når jeg er færdig med at tale.",
        "No te entendí. Inténtalo una vez más cuando termine de hablar.",
    ]),
    ("No worries. Just say 'Hey Lamp' whenever you need me.", [
        "Không sao. Khi nào cần mình, cứ nói 'Hey Lamp' nhé.",
        "大丈夫です。用があるときは、いつでも「Hey Lamp」と言ってください。",
        "没关系。需要我的时候，就说“Hey Lamp”。",
        "괜찮아요. 제가 필요할 땐 언제든 'Hey Lamp'라고 말해 주세요.",
        "Pas de souci. Dites simplement 'Hey Lamp' dès que vous avez besoin de moi.",
        "Det gør ikke noget. Sig bare 'Hey Lamp', når du har brug for mig.",
        "No te preocupes. Solo di 'Hey Lamp' cuando me necesites.",
    ]),
    // #4080: petting and "Hey Lamp" taught (the lead, 9 Nov).
    ("When you want me, say 'Hey Lamp' first. Try it now.", [
        "Khi cần mình, bạn hãy nói 'Hey Lamp' trước nhé. Thử ngay bây giờ đi.",
        "私を呼びたいときは、最初に「Hey Lamp」と言ってください。今、試してみてください。",
        "想找我的时候，先说“Hey Lamp”。现在试试吧。",
        "저를 부르고 싶을 땐 먼저 'Hey Lamp'라고 말해 주세요. 지금 해 보세요.",
        "Quand vous voulez me parler, dites d'abord 'Hey Lamp'. Essayez maintenant.",
        "Når du vil have fat i mig, så sig 'Hey Lamp' først. Prøv det nu.",
        "Cuando me necesites, di primero 'Hey Lamp'. Pruébalo ahora.",
    ]),
    ("Earlier we skipped saying 'Hey Lamp'. Let's try it now.", [
        "Lúc nãy mình bỏ qua phần nói 'Hey Lamp'. Giờ mình thử nhé.",
        "さっきは「Hey Lamp」を飛ばしました。今やってみましょう。",
        "刚才我们跳过了说“Hey Lamp”。现在试试吧。",
        "아까 'Hey Lamp'라고 말하는 단계를 건너뛰었어요. 지금 해 볼게요.",
        "Tout à l'heure, on a passé 'Hey Lamp'. Essayons maintenant.",
        "Før sprang vi over at sige 'Hey Lamp'. Lad os prøve det nu.",
        "Antes nos saltamos decir 'Hey Lamp'. Probemos ahora.",
    ]),
    ("I didn't catch that. Say 'Hey Lamp' once more.", [
        "Mình chưa nghe rõ. Bạn nói 'Hey Lamp' thêm lần nữa nhé.",
        "聞き取れませんでした。もう一度「Hey Lamp」と言ってください。",
        "我没听清。再说一次“Hey Lamp”。",
        "잘 못 들었어요. 'Hey Lamp'라고 한 번 더 말해 주세요.",
        "Je n'ai pas bien entendu. Dites encore une fois 'Hey Lamp'.",
        "Det fangede jeg ikke. Sig 'Hey Lamp' en gang til.",
        "No te entendí. Di 'Hey Lamp' una vez más.",
    ]),
    ("Got it. Just say 'Hey Lamp' whenever you want me.", [
        "Rồi. Khi nào cần mình, bạn chỉ cần nói 'Hey Lamp'.",
        "はい。用があるときは、いつでも「Hey Lamp」と言ってください。",
        "好的。想找我的时候，说“Hey Lamp”就行。",
        "좋아요. 저를 부르고 싶을 땐 언제든 'Hey Lamp'라고 말해 주세요.",
        "C'est noté. Dites simplement 'Hey Lamp' quand vous voulez me parler.",
        "Forstået. Sig bare 'Hey Lamp', når du vil have fat i mig.",
        "Entendido. Solo di 'Hey Lamp' cuando me necesites.",
    ]),
    ("Try petting the top of my head.", [
        "Bạn thử vuốt nhẹ đỉnh đầu mình xem.",
        "私の頭のてっぺんをなでてみてください。",
        "试着摸摸我的头顶吧。",
        "제 머리 맨 위를 쓰다듬어 보세요.",
        "Essayez de caresser le haut de ma tête.",
        "Prøv at ae toppen af mit hoved.",
        "Prueba acariciarme la parte de arriba de la cabeza.",
    ]),
    ("One more thing: try petting the top of my head.", [
        "Còn một việc nữa: bạn thử vuốt nhẹ đỉnh đầu mình xem.",
        "もう一つだけ。私の頭のてっぺんをなでてみてください。",
        "还有一件事：试着摸摸我的头顶吧。",
        "아, 아직 안 한 게 하나 있어요. 제 머리 맨 위를 쓰다듬어 보세요.",
        "Encore une chose : essayez de caresser le haut de ma tête.",
        "En ting mere: prøv at ae toppen af mit hoved.",
        "Una cosa más: prueba acariciarme la parte de arriba de la cabeza.",
    ]),
    ("Earlier we skipped petting my head. Let's try it now.", [
        "Lúc nãy mình bỏ qua phần vuốt đầu. Giờ mình thử nhé.",
        "さっきは頭をなでるところを飛ばしました。今やってみましょう。",
        "刚才我们跳过了摸头。现在试试吧。",
        "아까 제 머리를 쓰다듬는 단계를 건너뛰었어요. 지금 해 볼게요.",
        "Tout à l'heure, on a passé la caresse sur la tête. Essayons maintenant.",
        "Før sprang vi over at ae mit hoved. Lad os prøve det nu.",
        "Antes nos saltamos acariciarme la cabeza. Probemos ahora.",
    ]),
    ("I didn't feel that. Try petting the top of my head.", [
        "Mình chưa cảm thấy. Bạn thử vuốt nhẹ đỉnh đầu mình xem.",
        "感じませんでした。私の頭のてっぺんをなでてみてください。",
        "我没感觉到。试着摸摸我的头顶吧。",
        "방금은 느껴지지 않았어요. 제 머리 맨 위를 쓰다듬어 보세요.",
        "Je n'ai rien senti. Essayez de caresser le haut de ma tête.",
        "Det mærkede jeg ikke. Prøv at ae toppen af mit hoved.",
        "No lo sentí. Prueba acariciarme la parte de arriba de la cabeza.",
    ]),
    ("That feels nice.", [
        "Dễ chịu quá.",
        "気持ちいいです。",
        "好舒服。",
        "기분 좋아요.",
        "C'est agréable.",
        "Det føles dejligt.",
        "Qué agradable se siente.",
    ]),
    ("Now I'll learn how you call me. When I stop talking, say 'Hey Lamp' from your seat, the way you'd get my attention. I'll ask until I've heard you three times.", [
        "Giờ mình sẽ học cách bạn gọi mình. Khi mình nói xong, bạn ngồi tại chỗ và nói 'Hey Lamp', như khi muốn gọi mình. Mình sẽ nhờ bạn cho đến khi nghe được ba lần.",
        "次は、呼びかけ方を覚えます。私が話し終えたら、座ったまま、呼びかけるように「Hey Lamp」と言ってください。三回聞こえるまでお願いします。",
        "现在我来学习你怎么叫我。我说完后，请坐在原位说“Hey Lamp”，就像平时叫我那样。我会一直请你说，直到听到三次。",
        "이제 저를 부르는 목소리를 익혀 볼게요. 제 말이 끝나면 평소처럼 앉은 자리에서 'Hey Lamp'라고 불러 주세요. 제가 세 번 들을 때까지 다시 부탁드릴게요.",
        "Maintenant, je vais apprendre comment vous m'appelez. Quand j'aurai fini de parler, dites 'Hey Lamp' depuis votre place, comme pour attirer mon attention. Je vous le redemanderai jusqu'à vous avoir entendu trois fois.",
        "Nu lærer jeg, hvordan du kalder på mig. Når jeg er færdig med at tale, så sig 'Hey Lamp' fra din plads, ligesom når du vil have min opmærksomhed. Jeg spørger, indtil jeg har hørt dig tre gange.",
        "Ahora voy a aprender cómo me llamas. Cuando termine de hablar, di 'Hey Lamp' desde tu lugar, como cuando quieres mi atención. Te lo voy a pedir hasta escucharte tres veces.",
    ]),
    ("Earlier we skipped how you call me. Let's try it now.", [
        "Lúc nãy mình bỏ qua phần bạn gọi mình. Giờ mình thử nhé.",
        "さっきは呼びかけ方を飛ばしました。今やってみましょう。",
        "刚才我们跳过了你怎么叫我。现在试试吧。",
        "아까 저를 부르는 단계를 건너뛰었어요. 지금 해 볼게요.",
        "Tout à l'heure, on a passé la façon dont vous m'appelez. Essayons maintenant.",
        "Før sprang vi over, hvordan du kalder på mig. Lad os prøve det nu.",
        "Antes nos saltamos cómo me llamas. Probemos ahora.",
    ]),
    ("Okay, we'll skip how you call me for now.", [
        "Được rồi, tạm bỏ qua phần bạn gọi mình nhé.",
        "わかりました。呼びかけ方は、いったん飛ばしますね。",
        "好的，叫我这一步我们先跳过。",
        "알겠어요. 부르는 단계는 일단 건너뛸게요.",
        "D'accord, on passe pour l'instant la façon dont vous m'appelez.",
        "Okay, vi springer over, hvordan du kalder på mig, for nu.",
        "Está bien, por ahora nos saltamos cómo me llamas.",
    ]),
    ("OK, next step. Tap the top of my head once, then let go.", [
        "Được rồi, bước tiếp theo. Bạn chạm nhẹ lên đỉnh đầu mình một lần, rồi buông tay ra.",
        "では、次です。私の頭のてっぺんを一回軽くたたいて、手を離してください。",
        "好，下一步。轻点一下我的头顶，然后松手。",
        "좋아요. 다음 단계예요. 제 머리 맨 위를 한 번 톡 두드리고 손을 떼 주세요.",
        "D'accord, étape suivante. Tapotez une fois le haut de ma tête, puis lâchez.",
        "Okay, næste trin. Tryk én gang på toppen af mit hoved, og slip så.",
        "Bien, siguiente paso. Toca una vez la parte de arriba de mi cabeza y luego suelta.",
    ]),
    ("One more thing: tap the top of my head once, then let go.", [
        "Còn một việc nữa: bạn chạm nhẹ lên đỉnh đầu mình một lần, rồi buông tay ra.",
        "もう一つだけ。私の頭のてっぺんを一回軽くたたいて、手を離してください。",
        "还有一件事：轻点一下我的头顶，然后松手。",
        "아, 아직 안 한 게 하나 있어요. 제 머리 맨 위를 한 번 톡 두드리고 손을 떼 주세요.",
        "Encore une chose : tapotez une fois le haut de ma tête, puis lâchez.",
        "En ting mere: tryk én gang på toppen af mit hoved, og slip så.",
        "Una cosa más: toca una vez la parte de arriba de mi cabeza y luego suelta.",
    ]),
    ("Earlier we skipped the tap on my head. Let's try it now.", [
        "Lúc nãy mình bỏ qua phần chạm đầu. Giờ mình thử nhé.",
        "さっきは頭をたたくところを飛ばしました。今やってみましょう。",
        "刚才我们跳过了轻点头顶。现在试试吧。",
        "아까 제 머리를 톡 두드리는 단계를 건너뛰었어요. 지금 해 볼게요.",
        "Tout à l'heure, on a passé le tapotement sur ma tête. Essayons maintenant.",
        "Før sprang vi over trykket på mit hoved. Lad os prøve det nu.",
        "Antes nos saltamos el toque en mi cabeza. Probemos ahora.",
    ]),
    ("Okay, we'll skip the touch for now.", [
        "Được rồi, tạm bỏ qua phần chạm nhé.",
        "わかりました。タッチは、いったん飛ばしますね。",
        "好的，触摸这一步我们先跳过。",
        "알겠어요. 터치는 일단 건너뛸게요.",
        "D'accord, on passe le toucher pour l'instant.",
        "Okay, vi springer berøringen over for nu.",
        "Está bien, por ahora nos saltamos el toque.",
    ]),
    ("Find my privacy switch {location}. Close it, then open it again.", [
        "Bạn tìm công tắc riêng tư của mình ({location}). Gạt đóng lại, rồi mở ra lại.",
        "プライバシースイッチを探してください（{location}）。一度閉じてから、また開けてください。",
        "请找到我的隐私开关（{location}）。把它关上，再打开。",
        "제 프라이버시 스위치를 찾아 주세요({location}). 밀어서 닫았다가 다시 열어 주세요.",
        "Trouvez mon interrupteur de confidentialité ({location}). Fermez-le, puis rouvrez-le.",
        "Find min privatlivskontakt ({location}). Luk den, og åbn den så igen.",
        "Busca mi interruptor de privacidad ({location}). Ciérralo y luego ábrelo otra vez.",
    ]),
    ("Earlier we skipped my privacy switch. Let's try it now.", [
        "Lúc nãy mình bỏ qua công tắc riêng tư. Giờ mình thử nhé.",
        "さっきはプライバシースイッチを飛ばしました。今やってみましょう。",
        "刚才我们跳过了隐私开关。现在试试吧。",
        "아까 프라이버시 스위치를 건너뛰었어요. 지금 해 볼게요.",
        "Tout à l'heure, on a passé mon interrupteur de confidentialité. Essayons maintenant.",
        "Før sprang vi over min privatlivskontakt. Lad os prøve det nu.",
        "Antes nos saltamos mi interruptor de privacidad. Probemos ahora.",
    ]),
    ("Hold my base with one hand. With the other, tilt my head gently to one side. Let go when I say so.", [
        "Một tay giữ đế của mình. Tay kia nhẹ nhàng nghiêng đầu mình sang một bên. Khi mình bảo thì buông tay.",
        "片手で私の台座を押さえて、もう片方の手で頭をそっと横に傾けてください。私が言ったら手を離してください。",
        "一只手扶住我的底座，另一只手轻轻把我的头歪向一边。我说好了再松手。",
        "한 손으로 제 받침대를 잡고, 다른 손으로 제 머리를 한쪽으로 살짝 기울여 주세요. 제가 손을 떼라고 하면 떼 주세요.",
        "Tenez mon socle d'une main. De l'autre, inclinez doucement ma tête sur le côté. Lâchez quand je vous le dirai.",
        "Hold på min fod med den ene hånd. Med den anden vipper du forsigtigt mit hoved til den ene side. Slip, når jeg siger til.",
        "Sostén mi base con una mano. Con la otra, inclina mi cabeza suavemente hacia un lado. Suelta cuando te diga.",
    ]),
    ("Earlier we skipped my head giving way. Let's try it now.", [
        "Lúc nãy mình bỏ qua phần đầu mình đi theo tay bạn. Giờ mình thử nhé.",
        "さっきは頭を動かすところを飛ばしました。今やってみましょう。",
        "刚才我们跳过了让我的头顺着你的手动。现在试试吧。",
        "아까 제 머리가 손을 따라 움직이는지 확인하는 단계를 건너뛰었어요. 지금 해 볼게요.",
        "Tout à l'heure, on a passé l'étape où ma tête suit votre main. Essayons maintenant.",
        "Før sprang vi over, at mit hoved følger med din hånd. Lad os prøve det nu.",
        "Antes nos saltamos que mi cabeza siga tu mano. Probemos ahora.",
    ]),
    ("Okay, we'll skip my head giving way for now.", [
        "Được rồi, tạm bỏ qua phần đầu mình đi theo tay bạn nhé.",
        "わかりました。頭を動かすところは、いったん飛ばしますね。",
        "好的，让我的头顺着你的手动这一步我们先跳过。",
        "알겠어요. 머리를 움직이는 단계는 일단 건너뛸게요.",
        "D'accord, on passe pour l'instant l'étape où ma tête suit votre main.",
        "Okay, vi springer over, at mit hoved følger med din hånd, for nu.",
        "Está bien, por ahora nos saltamos que mi cabeza siga tu mano.",
    ]),
    ("May I notice music and laughter in the room? Nothing is recorded. Just say yes or no.", [
        "Mình để ý tiếng nhạc và tiếng cười trong phòng được không? Không có gì bị ghi lại đâu. Bạn chỉ cần nói có hoặc không.",
        "部屋の音楽や笑い声に気づくようにしてもいいですか？録音はしません。はいか、いいえで答えてください。",
        "我可以留意房间里的音乐和笑声吗？不会录下任何东西。请说好或者不好。",
        "방 안에서 음악이나 웃음소리가 나는지 알아봐도 될까요? 아무것도 녹음하지 않아요. '네' 또는 '아니요'로 대답해 주세요.",
        "Puis-je remarquer la musique et les rires dans la pièce ? Rien n'est enregistré. Répondez simplement oui ou non.",
        "Må jeg lægge mærke til musik og latter i rummet? Intet bliver optaget. Sig bare ja eller nej.",
        "¿Puedo notar la música y las risas en la habitación? No se graba nada. Solo di sí o no.",
    ]),
    ("Sorry, was that a yes or a no?", [
        "Xin lỗi, vậy là có hay không?",
        "すみません、はいですか、いいえですか？",
        "不好意思，是好还是不好？",
        "죄송해요. '네'라고 하셨나요, '아니요'라고 하셨나요?",
        "Pardon, c'était oui ou non ?",
        "Undskyld, var det et ja eller et nej?",
        "Perdón, ¿eso fue un sí o un no?",
    ]),
    ("Got it, I'll notice music and laughter.", [
        "Rồi, mình sẽ để ý tiếng nhạc và tiếng cười.",
        "わかりました。音楽や笑い声に気づくようにしますね。",
        "好的，我会留意音乐和笑声。",
        "알겠어요. 음악이나 웃음소리가 나는지 알아볼게요.",
        "C'est noté, je remarquerai la musique et les rires.",
        "Forstået, jeg lægger mærke til musik og latter.",
        "Entendido, voy a notar la música y las risas.",
    ]),
    ("Okay, I won't.", [
        "Được rồi, mình sẽ không làm vậy.",
        "わかりました、しませんね。",
        "好的，我不会的。",
        "알겠어요, 안 할게요.",
        "D'accord, je ne le ferai pas.",
        "Okay, det gør jeg ikke.",
        "Está bien, no lo haré.",
    ]),
    ("May I notice when people look happy or upset, so I can answer more warmly? A yes covers everyone at this lamp. I never say it aloud and keep no pictures. Just say yes or no.", [
        "Mình để ý khi mọi người trông vui hay buồn được không, để trả lời ấm áp hơn? Đồng ý là áp dụng cho mọi người ở đây. Mình không bao giờ nói ra và không lưu ảnh nào. Bạn chỉ cần nói có hoặc không.",
        "もっと温かく応えられるように、人がうれしそうか、つらそうかに気づいてもいいですか？はいと答えると、ここにいる全員が対象になります。口に出すことはなく、写真も残しません。はいか、いいえで答えてください。",
        "我可以留意大家看起来开心还是难过吗？这样我能回应得更贴心。同意的话，对我身边的每个人都适用。我从不说出来，也不保存任何照片。请说好或者不好。",
        "사람들이 기뻐 보이는지 속상해 보이는지 알아봐도 될까요? 그러면 더 다정하게 대답할 수 있어요. '네'라고 하시면 여기 계신 모든 분께 적용돼요. 제가 알아챈 감정은 소리 내어 말하지 않고, 사진도 저장하지 않아요. '네' 또는 '아니요'로 대답해 주세요.",
        "Puis-je remarquer quand les gens ont l'air heureux ou contrariés, pour répondre avec plus de chaleur ? Un oui vaut pour tout le monde près de cette lampe. Je ne le dis jamais à voix haute et je ne garde aucune photo. Répondez simplement oui ou non.",
        "Må jeg lægge mærke til, når folk ser glade eller kede af det ud, så jeg kan svare varmere? Et ja gælder for alle ved denne lampe. Jeg siger det aldrig højt og gemmer ingen billeder. Sig bare ja eller nej.",
        "¿Puedo notar cuando las personas se ven contentas o molestas, para responder con más cariño? Un sí vale para todos los que usan esta lámpara. Nunca lo digo en voz alta y no guardo fotos. Solo di sí o no.",
    ]),
    ("Got it, I'll notice how people look.", [
        "Rồi, mình sẽ để ý vẻ mặt mọi người.",
        "わかりました。みなさんの表情に気づくようにしますね。",
        "好的，我会留意大家的表情。",
        "알겠어요. 사람들의 표정을 살펴볼게요.",
        "C'est noté, je ferai attention à l'expression des gens.",
        "Forstået, jeg lægger mærke til, hvordan folk ser ud.",
        "Entendido, voy a notar cómo se ven las personas.",
    ]),
    ("Are there hours when I should keep quiet? For example, 'after ten at night', or 'no'.", [
        "Có khung giờ nào mình nên giữ yên lặng không? Ví dụ: 'sau mười giờ tối', hoặc 'không'.",
        "静かにしていてほしい時間はありますか？たとえば「夜十時以降」や「ない」などです。",
        "有没有需要我保持安静的时间？比如“晚上十点以后”，或者“没有”。",
        "제가 조용히 해야 하는 시간이 있나요? 예를 들어 '밤 열 시 이후'라고 하시거나, 없으면 '없어요'라고 말씀해 주세요.",
        "Y a-t-il des heures où je dois rester silencieuse ? Par exemple, 'après dix heures du soir', ou 'non'.",
        "Er der tidspunkter, hvor jeg skal være stille? For eksempel 'efter klokken ti om aftenen' eller 'nej'.",
        "¿Hay horas en las que debo quedarme callada? Por ejemplo, 'después de las diez de la noche', o 'no'.",
    ]),
    ("Earlier we didn't get to your preferences. Let's do them now.", [
        "Lúc nãy mình chưa kịp hỏi bạn thích thế nào. Giờ mình làm nhé.",
        "さっきはお好みの設定まで進めませんでした。今やりましょう。",
        "刚才我们还没来得及设置你的偏好。现在来吧。",
        "아까는 원하시는 설정을 여쭤보지 못했어요. 지금 해 볼게요.",
        "Tout à l'heure, on n'a pas eu le temps pour vos préférences. Faisons-les maintenant.",
        "Før nåede vi ikke til dine indstillinger. Lad os tage dem nu.",
        "Antes no llegamos a tus preferencias. Hagámoslas ahora.",
    ]),
    ("I can't see your face yet. Sit where you usually sit, and look at me.", [
        "Mình chưa thấy mặt bạn. Bạn ngồi chỗ quen thuộc và nhìn về phía mình nhé.",
        "まだお顔が見えません。いつも座る場所に座って、私の方を見てください。",
        "我还看不到你的脸。请坐在你平时坐的地方，看着我。",
        "아직 얼굴이 안 보여요. 평소에 앉는 자리에 앉아서 저를 봐 주세요.",
        "Je ne vois pas encore votre visage. Asseyez-vous à votre place habituelle, et regardez-moi.",
        "Jeg kan ikke se dit ansigt endnu. Sæt dig, hvor du plejer at sidde, og kig på mig.",
        "Todavía no veo tu cara. Siéntate donde sueles sentarte y mírame.",
    ]),
    ("You're a little far. Move me closer to you, or stay as you are.", [
        "Bạn hơi xa. Bạn dời mình lại gần hơn, hoặc cứ giữ nguyên cũng được.",
        "少し遠いです。私をもう少し近くに動かすか、そのままでも大丈夫です。",
        "你离得有点远。把我挪近一点，或者保持现在这样也行。",
        "조금 멀리 계시네요. 저를 더 가까이 옮겨 주셔도 되고, 지금 그대로 계셔도 돼요.",
        "Vous êtes un peu loin. Rapprochez-moi de vous, ou restez comme vous êtes.",
        "Du er lidt langt væk. Flyt mig tættere på dig, eller bliv, hvor du er.",
        "Estás un poco lejos. Acércame a ti, o quédate como estás.",
    ]),
    ("I can see you at the edge of my view. Turn my head toward you until I'm facing you, or stay as you are.", [
        "Mình thấy bạn ở rìa tầm nhìn. Bạn xoay đầu mình về phía bạn cho tới khi mình nhìn thẳng vào bạn, hoặc cứ giữ nguyên cũng được.",
        "視界のはしに見えています。私の頭を、正面になるまであなたの方に向けてください。そのままでも大丈夫です。",
        "我在视野边缘看到你了。把我的头转向你，直到我正对着你，或者保持现在这样也行。",
        "제 시야 가장자리에 보여요. 제 머리를 돌려 저와 마주 보게 해 주시거나, 그대로 계셔도 돼요.",
        "Je vous vois au bord de mon champ de vision. Tournez ma tête vers vous jusqu'à ce que je sois face à vous, ou restez comme vous êtes.",
        "Jeg kan se dig i kanten af mit synsfelt. Drej mit hoved hen mod dig, til jeg kigger på dig, eller bliv, hvor du er.",
        "Te veo en el borde de mi vista. Gira mi cabeza hacia ti hasta que te esté mirando, o quédate como estás.",
    ]),
    ("Got it, I can see you well there.", [
        "Rồi, ở đó mình thấy bạn rõ lắm.",
        "はい、そこならよく見えます。",
        "好的，在那里我能看清你。",
        "좋아요. 그 자리에서는 얼굴이 잘 보여요.",
        "C'est noté, je vous vois bien de là.",
        "Forstået, jeg kan se dig godt der.",
        "Entendido, ahí te veo bien.",
    ]),
    ("I still can't see you well there. That's fine, you can turn me toward your seat later.", [
        "Ở đó mình vẫn chưa thấy rõ bạn. Không sao, lát nữa bạn xoay mình về phía chỗ ngồi cũng được.",
        "そこだとまだよく見えません。大丈夫です、あとで私を席の方に向けてください。",
        "在那里我还是看不清你。没关系，你之后可以把我转向你的座位。",
        "거기서는 아직 잘 안 보여요. 괜찮아요, 나중에 저를 자리 쪽으로 돌려 주세요.",
        "Je ne vous vois toujours pas bien de là. Ce n'est pas grave, vous pourrez me tourner vers votre place plus tard.",
        "Jeg kan stadig ikke se dig godt der. Det er helt fint, du kan dreje mig hen mod din plads senere.",
        "Todavía no te veo bien ahí. No pasa nada, puedes girarme hacia tu lugar más tarde.",
    ]),
    ("Sorry, what should I call you?", [
        "Xin lỗi, mình nên gọi bạn là gì?",
        "すみません、何とお呼びすればいいですか？",
        "不好意思，我该怎么称呼你？",
        "죄송해요, 어떻게 불러 드릴까요?",
        "Pardon, comment dois-je vous appeler ?",
        "Undskyld, hvad skal jeg kalde dig?",
        "Perdón, ¿cómo quieres que te llame?",
    ]),
    ("I didn't feel that. Touch the very top of my head with your fingertip, once.", [
        "Mình chưa cảm thấy. Bạn dùng đầu ngón tay chạm lên chính giữa đỉnh đầu mình một lần nhé.",
        "感じませんでした。指先で私の頭のいちばん上を一回さわってください。",
        "我没感觉到。用指尖碰一下我头顶最上面，一次就好。",
        "방금은 터치가 느껴지지 않았어요. 손끝으로 제 머리 맨 위를 한 번 톡 건드려 주세요.",
        "Je n'ai rien senti. Touchez une fois le sommet de ma tête du bout du doigt.",
        "Det mærkede jeg ikke. Rør én gang ved det øverste af mit hoved med fingerspidsen.",
        "No lo sentí. Toca una vez la parte más alta de mi cabeza con la punta del dedo.",
    ]),
    ("Got it, I felt that.", [
        "Rồi, mình cảm thấy rồi.",
        "はい、感じました。",
        "好的，我感觉到了。",
        "좋아요, 느꼈어요.",
        "C'est noté, je l'ai senti.",
        "Forstået, det mærkede jeg.",
        "Entendido, lo sentí.",
    ]),
    ("I didn't feel a tap this time. That's fine, you can redo the setup later. Just ask me to redo the setup.", [
        "Lần này mình chưa cảm thấy cái chạm. Không sao, bạn có thể cài đặt lại sau. Chỉ cần bảo mình cài đặt lại.",
        "今回はタッチを感じませんでした。大丈夫です、設定はあとでやり直せます。「設定をやり直して」と言ってください。",
        "这次我没感觉到触碰。没关系，你可以稍后重新设置。只要让我重新设置就行。",
        "이번에는 터치를 못 느꼈어요. 괜찮아요. 설정은 나중에 다시 하실 수 있어요. 다시 설정하고 싶을 땐 저에게 말씀해 주세요.",
        "Je n'ai pas senti de tapotement cette fois. Ce n'est pas grave, vous pourrez refaire la configuration plus tard. Demandez-moi simplement de refaire la configuration.",
        "Jeg mærkede ikke noget tryk denne gang. Det er helt fint, du kan lave opsætningen igen senere. Bed mig bare om at lave opsætningen igen.",
        "Esta vez no sentí ningún toque. No pasa nada, puedes repetir la configuración más tarde. Solo pídeme que repita la configuración.",
    ]),
    ("Got it, the switch closes my microphones.", [
        "Rồi, công tắc đó tắt micrô của mình.",
        "はい、スイッチでマイクが閉じます。",
        "好的，这个开关会关闭我的麦克风。",
        "좋아요. 스위치를 닫으면 제 마이크가 차단돼요.",
        "C'est noté, l'interrupteur coupe mes micros.",
        "Forstået, kontakten slukker mine mikrofoner.",
        "Entendido, el interruptor apaga mis micrófonos.",
    ]),
    ("Got it, the switch closes my microphones and my camera.", [
        "Rồi, công tắc đó tắt micrô và camera của mình.",
        "はい、スイッチでマイクとカメラが閉じます。",
        "好的，这个开关会关闭我的麦克风和摄像头。",
        "좋아요. 스위치를 닫으면 제 마이크와 카메라가 차단돼요.",
        "C'est noté, l'interrupteur coupe mes micros et ma caméra.",
        "Forstået, kontakten slukker mine mikrofoner og mit kamera.",
        "Entendido, el interruptor apaga mis micrófonos y mi cámara.",
    ]),
    ("The switch check didn't finish. You can try it again later by redoing the setup. Just ask me to redo the setup.", [
        "Phần kiểm tra công tắc chưa xong. Bạn có thể thử lại sau bằng cách cài đặt lại. Chỉ cần bảo mình cài đặt lại.",
        "スイッチの確認が終わりませんでした。あとで設定をやり直せば、もう一度試せます。「設定をやり直して」と言ってください。",
        "开关检查没有完成。你可以稍后重新设置再试一次。只要让我重新设置就行。",
        "스위치 확인을 끝내지 못했어요. 나중에 설정을 다시 하면 이 단계도 다시 해 볼 수 있어요. 다시 설정하고 싶을 땐 저에게 말씀해 주세요.",
        "La vérification de l'interrupteur n'est pas terminée. Vous pourrez réessayer plus tard en refaisant la configuration. Demandez-moi simplement de refaire la configuration.",
        "Tjekket af kontakten blev ikke færdigt. Du kan prøve igen senere ved at lave opsætningen igen. Bed mig bare om at lave opsætningen igen.",
        "La prueba del interruptor no terminó. Puedes intentarlo otra vez más tarde repitiendo la configuración. Solo pídeme que repita la configuración.",
    ]),
    ("Got it. Say 'Hey Lamp' once more.", [
        "Rồi. Bạn nói 'Hey Lamp' thêm lần nữa nhé.",
        "はい。もう一度「Hey Lamp」と言ってください。",
        "好的。再说一次“Hey Lamp”。",
        "좋아요. 'Hey Lamp'라고 한 번 더 말해 주세요.",
        "C'est noté. Dites encore une fois 'Hey Lamp'.",
        "Forstået. Sig 'Hey Lamp' en gang til.",
        "Entendido. Di 'Hey Lamp' una vez más.",
    ]),
    ("I didn't catch that. Say 'Hey Lamp' again, from your seat.", [
        "Mình chưa nghe rõ. Bạn ngồi tại chỗ nói lại 'Hey Lamp' nhé.",
        "聞き取れませんでした。座ったまま、もう一度「Hey Lamp」と言ってください。",
        "我没听清。请坐在原位再说一次“Hey Lamp”。",
        "잘 못 들었어요. 자리에서 다시 'Hey Lamp'라고 말해 주세요.",
        "Je n'ai pas bien entendu. Redites 'Hey Lamp', depuis votre place.",
        "Det fangede jeg ikke. Sig 'Hey Lamp' igen, fra din plads.",
        "No te entendí. Di 'Hey Lamp' otra vez, desde tu lugar.",
    ]),
    ("Got it, that's three.", [
        "Rồi, đủ ba lần rồi.",
        "はい、これで三回です。",
        "好的，三次了。",
        "좋아요, 세 번 들었어요.",
        "C'est noté, ça fait trois.",
        "Forstået, det var tre.",
        "Entendido, ya van tres.",
    ]),
    ("I couldn't learn how you call me this time. That's fine, you can redo the setup later. Just ask me to redo the setup.", [
        "Lần này mình chưa học được cách bạn gọi mình. Không sao, bạn có thể cài đặt lại sau. Chỉ cần bảo mình cài đặt lại.",
        "今回は呼びかけ方を覚えられませんでした。大丈夫です、設定はあとでやり直せます。「設定をやり直して」と言ってください。",
        "这次我没学会你怎么叫我。没关系，你可以稍后重新设置。只要让我重新设置就行。",
        "이번에는 저를 부르는 목소리를 익히지 못했어요. 괜찮아요. 나중에 설정을 다시 하실 수 있어요. 다시 설정하고 싶을 땐 저에게 말씀해 주세요.",
        "Je n'ai pas pu apprendre comment vous m'appelez cette fois. Ce n'est pas grave, vous pourrez refaire la configuration plus tard. Demandez-moi simplement de refaire la configuration.",
        "Jeg kunne ikke lære, hvordan du kalder på mig, denne gang. Det er helt fint, du kan lave opsætningen igen senere. Bed mig bare om at lave opsætningen igen.",
        "Esta vez no pude aprender cómo me llamas. No pasa nada, puedes repetir la configuración más tarde. Solo pídeme que repita la configuración.",
    ]),
    ("Now say any sentence to me, the way you'd talk to me.", [
        "Giờ bạn nói với mình một câu bất kỳ, như lúc bình thường nói chuyện với mình.",
        "では、ふだん話しかけるように、何か一言話しかけてください。",
        "现在随便对我说一句话，就像平时跟我说话那样。",
        "이제 평소 저에게 이야기하듯 아무 문장이나 하나 말해 주세요.",
        "Maintenant, dites-moi n'importe quelle phrase, comme quand vous me parlez.",
        "Sig nu en hvilken som helst sætning til mig, ligesom når du taler med mig.",
        "Ahora dime cualquier frase, como si me estuvieras hablando.",
    ]),
    ("Say another sentence from your seat, a little louder.", [
        "Bạn ngồi tại chỗ nói thêm một câu nữa, to hơn một chút nhé.",
        "座ったまま、もう少し大きな声でもう一言話してください。",
        "请坐在原位再说一句，声音大一点。",
        "앉은 자리에서 조금 더 큰 목소리로 다른 문장 하나를 말해 주세요.",
        "Dites une autre phrase depuis votre place, un peu plus fort.",
        "Sig en sætning til fra din plads, lidt højere.",
        "Di otra frase desde tu lugar, un poco más fuerte.",
    ]),
    ("Come a little closer and say another sentence.", [
        "Bạn lại gần hơn một chút và nói thêm một câu nữa nhé.",
        "もう少し近づいて、もう一言話してください。",
        "请再靠近一点，再说一句。",
        "조금 더 가까이 오셔서 다른 문장 하나를 말해 주세요.",
        "Approchez-vous un peu et dites une autre phrase.",
        "Kom lidt tættere på, og sig en sætning til.",
        "Acércate un poquito y di otra frase.",
    ]),
    ("Say another sentence from your seat.", [
        "Bạn ngồi tại chỗ nói thêm một câu nữa nhé.",
        "座ったまま、もう一言話してください。",
        "请坐在原位再说一句。",
        "앉은 자리에서 다른 문장 하나를 말해 주세요.",
        "Dites une autre phrase depuis votre place.",
        "Sig en sætning til fra din plads.",
        "Di otra frase desde tu lugar.",
    ]),
    ("Got it, I hear you well from there.", [
        "Rồi, từ chỗ đó mình nghe bạn rõ lắm.",
        "はい、そこからよく聞こえます。",
        "好的，在那里我能听清你。",
        "좋아요, 거기서 잘 들려요.",
        "C'est noté, je vous entends bien de là.",
        "Forstået, jeg kan høre dig godt derfra.",
        "Entendido, desde ahí te escucho bien.",
    ]),
    ("I couldn't hear you well enough this time. I'll get used to your voice as we talk.", [
        "Lần này mình chưa nghe bạn đủ rõ. Mình sẽ quen dần với giọng bạn khi mình trò chuyện.",
        "今回は十分に聞き取れませんでした。話しているうちに、あなたの声に慣れていきますね。",
        "这次我没能听清楚。我们多聊聊，我会慢慢熟悉你的声音。",
        "이번에는 말씀을 충분히 또렷하게 듣지 못했어요. 앞으로 대화하면서 목소리에 익숙해질게요.",
        "Je n'ai pas pu vous entendre assez bien cette fois. Je m'habituerai à votre voix au fil de nos conversations.",
        "Jeg kunne ikke høre dig godt nok denne gang. Jeg vænner mig til din stemme, efterhånden som vi snakker.",
        "Esta vez no pude escucharte lo suficientemente bien. Me voy a ir acostumbrando a tu voz mientras conversamos.",
    ]),
    ("I didn't feel my head move. Hold my base with one hand. With the other, tilt my head gently to one side. Let go when I say so.", [
        "Mình chưa thấy đầu mình chuyển động. Một tay giữ đế của mình. Tay kia nhẹ nhàng nghiêng đầu mình sang một bên. Khi mình bảo thì buông tay.",
        "頭が動いたのを感じませんでした。片手で私の台座を押さえて、もう片方の手で頭をそっと横に傾けてください。私が言ったら手を離してください。",
        "我没感觉到头在动。一只手扶住我的底座，另一只手轻轻把我的头歪向一边。我说好了再松手。",
        "제 머리가 움직이는 걸 느끼지 못했어요. 한 손으로 제 받침대를 잡고, 다른 손으로 제 머리를 한쪽으로 살짝 기울여 주세요. 제가 손을 떼라고 하면 떼 주세요.",
        "Je n'ai pas senti ma tête bouger. Tenez mon socle d'une main. De l'autre, inclinez doucement ma tête sur le côté. Lâchez quand je vous le dirai.",
        "Jeg mærkede ikke mit hoved bevæge sig. Hold på min fod med den ene hånd. Med den anden vipper du forsigtigt mit hoved til den ene side. Slip, når jeg siger til.",
        "No sentí que mi cabeza se moviera. Sostén mi base con una mano. Con la otra, inclina mi cabeza suavemente hacia un lado. Suelta cuando te diga.",
    ]),
    ("That's it, now let go.", [
        "Đúng rồi, giờ buông tay ra nhé.",
        "そうです、では手を離してください。",
        "对，现在松手吧。",
        "바로 그거예요. 이제 손을 떼 주세요.",
        "C'est ça, maintenant lâchez.",
        "Sådan, slip nu.",
        "Eso es, ahora suelta.",
    ]),
    ("Hold my base with one hand. With the other, tilt my head gently to one side, then let go.", [
        "Một tay giữ đế của mình. Tay kia nhẹ nhàng nghiêng đầu mình sang một bên, rồi buông tay.",
        "片手で私の台座を押さえて、もう片方の手で頭をそっと横に傾けてから、手を離してください。",
        "一只手扶住我的底座，另一只手轻轻把我的头歪向一边，然后松手。",
        "한 손으로 제 받침대를 잡고, 다른 손으로 제 머리를 한쪽으로 살짝 기울인 다음 손을 떼 주세요.",
        "Tenez mon socle d'une main. De l'autre, inclinez doucement ma tête sur le côté, puis lâchez.",
        "Hold på min fod med den ene hånd. Med den anden vipper du forsigtigt mit hoved til den ene side, og så slipper du.",
        "Sostén mi base con una mano. Con la otra, inclina mi cabeza suavemente hacia un lado y luego suelta.",
    ]),
    ("A little more, then let go.", [
        "Thêm chút nữa, rồi buông tay nhé.",
        "もう少しだけ。それから手を離してください。",
        "再多一点，然后松手。",
        "조금만 더 기울인 다음 손을 떼 주세요.",
        "Encore un peu, puis lâchez.",
        "Lidt mere, og slip så.",
        "Un poco más, y luego suelta.",
    ]),
    ("No problem, we'll try that one later.", [
        "Không sao, mình sẽ thử lại phần đó sau nhé.",
        "大丈夫です、それはあとでやりましょう。",
        "没问题，这一步我们稍后再试。",
        "괜찮아요, 그건 나중에 해 볼게요.",
        "Pas de problème, on réessaiera plus tard.",
        "Intet problem, vi prøver den senere.",
        "No hay problema, eso lo intentamos más tarde.",
    ]),
    ("Got it, my head moved with your hand.", [
        "Rồi, đầu mình đã đi theo tay bạn.",
        "はい、手に合わせて頭が動きました。",
        "好的，我的头跟着你的手动了。",
        "좋아요, 손을 따라 머리가 움직였어요.",
        "C'est noté, ma tête a suivi votre main.",
        "Forstået, mit hoved fulgte med din hånd.",
        "Entendido, mi cabeza se movió con tu mano.",
    ]),
    ("I didn't feel my head move this time. That's fine, you can redo the setup later. Just ask me to redo the setup.", [
        "Lần này mình chưa thấy đầu mình chuyển động. Không sao, bạn có thể cài đặt lại sau. Chỉ cần bảo mình cài đặt lại.",
        "今回は頭が動いたのを感じませんでした。大丈夫です、設定はあとでやり直せます。「設定をやり直して」と言ってください。",
        "这次我没感觉到头在动。没关系，你可以稍后重新设置。只要让我重新设置就行。",
        "이번에는 제 머리가 움직이는 걸 느끼지 못했어요. 괜찮아요. 나중에 설정을 다시 하실 수 있어요. 다시 설정하고 싶을 땐 저에게 말씀해 주세요.",
        "Je n'ai pas senti ma tête bouger cette fois. Ce n'est pas grave, vous pourrez refaire la configuration plus tard. Demandez-moi simplement de refaire la configuration.",
        "Jeg mærkede ikke mit hoved bevæge sig denne gang. Det er helt fint, du kan lave opsætningen igen senere. Bed mig bare om at lave opsætningen igen.",
        "Esta vez no sentí que mi cabeza se moviera. No pasa nada, puedes repetir la configuración más tarde. Solo pídeme que repita la configuración.",
    ]),
    ("Did I get that right, {name}?", [
        "{name}, mình nghe đúng chưa?",
        "{name}さん、で合っていますか？",
        "{name}，我没听错吧？",
        "{name} 님이라고 들었는데, 맞나요?",
        "J'ai bien compris, {name} ?",
        "Fik jeg det rigtigt, {name}?",
        "¿Lo entendí bien, {name}?",
    ]),
    ("May I say hello when you sit down?", [
        "Khi bạn ngồi xuống, mình chào bạn được không?",
        "座ったときに、あいさつしてもいいですか？",
        "你坐下的时候，我可以跟你打个招呼吗？",
        "자리에 앉으시면 인사해도 될까요?",
        "Puis-je vous dire bonjour quand vous vous asseyez ?",
        "Må jeg sige hej, når du sætter dig?",
        "¿Puedo saludarte cuando te sientes?",
    ]),
    ("You can add more skills in the Autonomous app. Now, ask me anything.", [
        "Bạn có thể thêm kỹ năng trong app Autonomous. Giờ thì hỏi mình bất cứ điều gì nhé.",
        "Autonomous アプリでスキルを追加できます。では、何でも聞いてください。",
        "你可以在 Autonomous App 里添加更多技能。现在，问我什么都行。",
        "Autonomous 앱에서 스킬을 더 추가할 수 있어요. 이제 무엇이든 물어보세요.",
        "Vous pouvez ajouter d'autres compétences dans l'application Autonomous. Maintenant, demandez-moi ce que vous voulez.",
        "Du kan tilføje flere færdigheder i Autonomous-appen. Spørg mig nu om hvad som helst.",
        "Puedes agregar más habilidades en la app de Autonomous. Ahora, pregúntame lo que quieras.",
    ]),
    // The sentence about Harness (#5488, `harness_line::SENTENCE`), alone
    // and ending each closing it goes into.
    ("If you work on a computer, I can take on tasks for you: open Harness in the app to connect.", [
        "Nếu bạn làm việc trên máy tính, mình có thể nhận việc giúp bạn: mở mục Harness trong app để kết nối nhé.",
        "パソコンでお仕事をしているなら、アプリの Harness でつなぐと、私が作業を引き受けられますよ。",
        "如果你在电脑上工作，我可以帮你接手任务：在 App 里打开 Harness 就能连接。",
        "컴퓨터로 일하신다면 앱의 Harness에서 연결해 주세요, 제가 일을 맡아 드릴게요.",
        "Si vous travaillez sur un ordinateur, je peux prendre des tâches en charge pour vous : ouvrez Harness dans l'application pour vous connecter.",
        "Hvis du arbejder ved en computer, kan jeg tage opgaver for dig: åbn Harness i appen for at forbinde.",
        "Si trabajas en una computadora, puedo encargarme de tareas por ti: abre Harness en la app para conectarte.",
    ]),
    ("You can add more skills in the Autonomous app. Now, ask me anything. If you work on a computer, I can take on tasks for you: open Harness in the app to connect.", [
        "Bạn có thể thêm kỹ năng trong app Autonomous. Giờ thì hỏi mình bất cứ điều gì nhé. Nếu bạn làm việc trên máy tính, mình có thể nhận việc giúp bạn: mở mục Harness trong app để kết nối nhé.",
        "Autonomous アプリでスキルを追加できます。では、何でも聞いてください。パソコンでお仕事をしているなら、アプリの Harness でつなぐと、私が作業を引き受けられますよ。",
        "你可以在 Autonomous App 里添加更多技能。现在，问我什么都行。如果你在电脑上工作，我可以帮你接手任务：在 App 里打开 Harness 就能连接。",
        "Autonomous 앱에서 스킬을 더 추가할 수 있어요. 이제 무엇이든 물어보세요. 컴퓨터로 일하신다면 앱의 Harness에서 연결해 주세요, 제가 일을 맡아 드릴게요.",
        "Vous pouvez ajouter d'autres compétences dans l'application Autonomous. Maintenant, demandez-moi ce que vous voulez. Si vous travaillez sur un ordinateur, je peux prendre des tâches en charge pour vous : ouvrez Harness dans l'application pour vous connecter.",
        "Du kan tilføje flere færdigheder i Autonomous-appen. Spørg mig nu om hvad som helst. Hvis du arbejder ved en computer, kan jeg tage opgaver for dig: åbn Harness i appen for at forbinde.",
        "Puedes agregar más habilidades en la app de Autonomous. Ahora, pregúntame lo que quieras. Si trabajas en una computadora, puedo encargarme de tareas por ti: abre Harness en la app para conectarte.",
    ]),
    // The first update's line (#6284, `FIRST_UPDATE_LINE`), said while the
    // walk waits for it.
    ("I'm updating my software first. This takes a few minutes.", [
        "Mình cập nhật phần mềm trước nhé, mất vài phút thôi.",
        "先にソフトウェアを更新しますね。数分かかります。",
        "我先更新一下软件，需要几分钟。",
        "먼저 소프트웨어를 업데이트할게요. 몇 분 걸려요.",
        "Je mets d'abord mon logiciel à jour. Cela prend quelques minutes.",
        "Jeg opdaterer min software først. Det tager et par minutter.",
        "Primero estoy actualizando mi software. Esto toma unos minutos.",
    ]),
    // Said to a person who talks to the lamp while that first update holds
    // the walk (#6284, `FIRST_UPDATE_WAIT_LINE`).
    ("I'm still updating my software. Please wait a moment, I'll be ready soon.", [
        "Mình vẫn đang cập nhật phần mềm. Bạn chờ mình một chút nhé, mình sắp xong rồi.",
        "まだソフトウェアを更新しています。少しお待ちください、もうすぐ準備できます。",
        "我还在更新软件，请稍等一下，马上就好。",
        "아직 소프트웨어를 업데이트하고 있어요. 조금만 기다려 주세요, 곧 준비돼요.",
        "Je suis encore en train de mettre mon logiciel à jour. Patientez un instant, je serai bientôt prête.",
        "Jeg er stadig ved at opdatere min software. Vent et øjeblik, jeg er snart klar.",
        "Todavía estoy actualizando mi software. Espera un momento, ya casi termino.",
    ]),
    // Said once that first update has switched the lamp (#6284,
    // `FIRST_UPDATE_DONE_LINE`), just before the walk begins.
    ("My software update is finished, and I'm ready now.", [
        "Mình đã cập nhật phần mềm xong rồi, giờ mình sẵn sàng rồi nhé.",
        "ソフトウェアの更新が終わりました。もう準備できましたよ。",
        "我的软件更新完成了，现在准备好了。",
        "소프트웨어 업데이트가 끝났어요. 이제 준비됐어요.",
        "La mise à jour de mon logiciel est terminée, et je suis prête.",
        "Min softwareopdatering er færdig, og nu er jeg klar.",
        "La actualización de mi software terminó y ya estoy lista.",
    ]),
    ("That's fine, you can redo the setup later. Just ask me to redo the setup.", [
        "Không sao, bạn có thể cài đặt lại sau. Chỉ cần bảo mình cài đặt lại.",
        "大丈夫です、設定はあとでやり直せます。「設定をやり直して」と言ってください。",
        "没关系，你可以稍后重新设置。只要让我重新设置就行。",
        "괜찮아요. 나중에 다시 설정하실 수 있어요. 다시 설정하고 싶을 땐 저에게 말씀해 주세요.",
        "Ce n'est pas grave, vous pourrez refaire la configuration plus tard. Demandez-moi simplement de refaire la configuration.",
        "Det er helt fint, du kan lave opsætningen igen senere. Bed mig bare om at lave opsætningen igen.",
        "No pasa nada, puedes repetir la configuración más tarde. Solo pídeme que repita la configuración.",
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

/// One quoted line in `language`: a line of [`LINES`], its one slot filled
/// as it was; anything else as it is.
fn line_in(quoted: &str, language: Language) -> Option<String> {
    // The face photos' lines are kept with their phase
    // (`face_angles::FIXED`), each said in the language too.
    LINES
        .iter()
        .chain(&super::face_angles::FIXED)
        .find_map(|(english, said)| {
            let said = said[column(language)];
            let Some((before, rest)) = english.split_once('{') else {
                return (quoted == *english).then(|| said.to_owned());
            };
            let (slot, after) = rest.split_once('}')?;
            let filled = quoted
                .strip_prefix(before)?
                .strip_suffix(after)
                .filter(|_| quoted.len() >= before.len() + after.len())?;
            Some(said.replace(&format!("{{{slot}}}"), filled))
        })
}

/// A note of the walk as said in `language`: its instruction as it is,
/// each quoted line in the language. English is the note itself. A step
/// counter in a quoted line ([`with_counter`]) is said in the language too,
/// where it stood, around the line's own words.
pub(super) fn said(note: String, language: Option<Language>) -> String {
    // Fixed coaching lines are translated by exact match before inserting the name.
    let line = translated(note, language);
    if crate::call_name::robot().is_some() && line.contains("Hey Lamp") {
        return line.replace("Hey Lamp", &format!("Hey {}", crate::call_name::name()));
    }
    line
}

fn translated(note: String, language: Option<Language>) -> String {
    let Some(language) = language else {
        return note;
    };
    note.split('"')
        .enumerate()
        .map(|(at, part)| {
            if at % 2 == 0 {
                return part.to_owned();
            }
            // The closing ending with how to call the lamp (the walk led
            // from the app, `app_leads::CALL_GUIDE`): each part in the
            // language.
            if let Some(head) = part
                .strip_suffix(super::app_leads::CALL_GUIDE)
                .and_then(|head| head.strip_suffix(' '))
                .filter(|head| !head.trim().is_empty())
                && let Some(guide) = line_in(super::app_leads::CALL_GUIDE, language)
            {
                let gap = match language {
                    Language::Japanese | Language::Chinese => "",
                    _ => " ",
                };
                return format!("{}{gap}{guide}", quoted_in(head, language));
            }
            quoted_in(part, language)
        })
        .collect::<Vec<_>>()
        .join("\"")
}

/// One quoted line of a note in `language` ([`said`]).
fn quoted_in(part: &str, language: Language) -> String {
    if let Some((counter, line)) = Counter::find(part) {
        return line_in(&line, language).map_or_else(
            || part.to_owned(),
            |said| {
                let said = match language {
                    Language::Vietnamese
                    | Language::French
                    | Language::Danish
                    | Language::Spanish => first_letter(&said, false),
                    _ => said,
                };
                format!("{}{said}", counter.said(Some(language)))
            },
        );
    }
    // The walk Lamp leads by voice (#8871): "All set!" and what it
    // learned, said as its parts are.
    if let Some((name, rest)) = find_all_set(part) {
        return super::walk_v2::done_rest_in(rest, language).map_or_else(
            || part.to_owned(),
            |said| format!("{}{said}", super::walk_v2::all_set(language, name)),
        );
    }
    if let Some((name, rest)) = find_all_done(part) {
        return line_in(rest, language).map_or_else(
            || part.to_owned(),
            |said| format!("{}{said}", all_done(language, name)),
        );
    }
    line_in(part, language).unwrap_or_else(|| part.to_owned())
}

/// The walk's step words (#4080, the lead, 9 Nov): "Step one: " ...
/// "Last step: " before a step's first line, and with `intro` the walk's
/// opening before it ("... Four quick steps, just a few minutes. ").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Counter {
    Step {
        at: usize,
        of: usize,
        intro: bool,
    },
    /// The walk Lamp leads by voice (#8871, `PAI_ONBOARDING_WALK_V2`):
    /// Wi-Fi counted as step one, so the walk's first ask is "Step 2 of
    /// 7: " and its last "Step 7 of 7, the last one: ", after the opening
    /// "Hi! Let's get to know each other. About three minutes. ".
    Wifi {
        at: usize,
        of: usize,
        intro: bool,
    },
}

const EN_INTRO: &str = "Hi! I'm your lamp. Let's get to know each other. ";
const EN_WIFI_INTRO: &str = "Hi! Let's get to know each other. It takes a few minutes, but it helps me work well for you. We have ";
const EN_WIFI_DONE: &str = " steps. Wi-Fi is done. Now step ";
const EN_NUMBERS: [&str; 9] = [
    "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
];
const VI_NUMBERS: [&str; 9] = [
    "một", "hai", "ba", "bốn", "năm", "sáu", "bảy", "tám", "chín",
];
const ZH_NUMBERS: [&str; 9] = ["一", "二", "三", "四", "五", "六", "七", "八", "九"];
const FR_NUMBERS: [&str; 9] = [
    "un", "deux", "trois", "quatre", "cinq", "six", "sept", "huit", "neuf",
];
/// Danish's, for "trin" (a neuter word: "trin et").
const DA_NUMBERS: [&str; 9] = [
    "et", "to", "tre", "fire", "fem", "seks", "syv", "otte", "ni",
];
const ES_NUMBERS: [&str; 9] = [
    "uno", "dos", "tres", "cuatro", "cinco", "seis", "siete", "ocho", "nueve",
];

fn number(words: &[&str; 9], count: usize) -> String {
    words
        .get(count.wrapping_sub(1))
        .map_or_else(|| count.to_string(), |word| (*word).to_owned())
}

/// The first letter in upper case (`upper`) or lower case.
fn first_letter(line: &str, upper: bool) -> String {
    let mut chars = line.chars();
    match chars.next() {
        Some(first) if upper => first.to_uppercase().chain(chars).collect(),
        Some(first) => first.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}

impl Counter {
    /// Its words in `language`, English with none, ending where the
    /// step's own line begins.
    fn said(self, language: Option<Language>) -> String {
        let (at, of, intro) = match self {
            Self::Step { at, of, intro } => (at, of, intro),
            Self::Wifi { at, of, intro } => {
                return if intro {
                    wifi_opening(at, of, language)
                } else {
                    wifi_step(at, of, language)
                };
            }
        };
        let last = at == of;
        let (opening, step) = match language {
            None => {
                let count = first_letter(&number(&EN_NUMBERS, of), true);
                let steps = if of == 1 { "step" } else { "steps" };
                (
                    format!("{EN_INTRO}{count} quick {steps}, just a few minutes. "),
                    if last {
                        "Last step: ".to_owned()
                    } else {
                        format!("Step {}: ", number(&EN_NUMBERS, at))
                    },
                )
            }
            Some(Language::Vietnamese) => (
                format!(
                    "Chào bạn! Mình là chiếc đèn của bạn. Mình làm quen nhau nhé. Có {} bước nhanh, chỉ vài phút thôi. ",
                    number(&VI_NUMBERS, of)
                ),
                if last {
                    "Bước cuối: ".to_owned()
                } else {
                    format!("Bước {}: ", number(&VI_NUMBERS, at))
                },
            ),
            Some(Language::Japanese) => (
                format!(
                    "こんにちは！あなたのランプです。仲良くなりましょう。かんたんな{of}ステップで、ほんの数分です。"
                ),
                if last {
                    "最後のステップ：".to_owned()
                } else {
                    format!("ステップ{at}：")
                },
            ),
            Some(Language::Chinese) => (
                format!(
                    "你好！我是你的台灯。我们来认识一下吧。一共{}个简单步骤，只要几分钟。",
                    number(&ZH_NUMBERS, of)
                ),
                if last {
                    "最后一步：".to_owned()
                } else {
                    format!("第{}步：", number(&ZH_NUMBERS, at))
                },
            ),
            Some(Language::Korean) => (
                format!(
                    "안녕하세요! 저는 당신의 램프예요. 서로 알아가 봐요. 간단한 {of}단계, 몇 분이면 돼요. "
                ),
                if last {
                    "마지막 단계: ".to_owned()
                } else {
                    format!("{at}단계: ")
                },
            ),
            Some(Language::French) => (
                if of == 1 {
                    "Bonjour ! Je suis votre lampe. Faisons connaissance. Une étape rapide, juste quelques minutes. ".to_owned()
                } else {
                    format!(
                        "Bonjour ! Je suis votre lampe. Faisons connaissance. {} étapes rapides, juste quelques minutes. ",
                        first_letter(&number(&FR_NUMBERS, of), true)
                    )
                },
                if last {
                    "Dernière étape : ".to_owned()
                } else {
                    format!("Étape {} : ", number(&FR_NUMBERS, at))
                },
            ),
            Some(Language::Danish) => (
                if of == 1 {
                    "Hej! Jeg er din lampe. Lad os lære hinanden at kende. Ét hurtigt trin, bare et par minutter. ".to_owned()
                } else {
                    format!(
                        "Hej! Jeg er din lampe. Lad os lære hinanden at kende. {} hurtige trin, bare et par minutter. ",
                        first_letter(&number(&DA_NUMBERS, of), true)
                    )
                },
                if last {
                    "Sidste trin: ".to_owned()
                } else {
                    format!("Trin {}: ", number(&DA_NUMBERS, at))
                },
            ),
            Some(Language::Spanish) => (
                if of == 1 {
                    "¡Hola! Soy tu lámpara. Vamos a conocernos. Un paso rápido, solo unos minutos. "
                        .to_owned()
                } else {
                    format!(
                        "¡Hola! Soy tu lámpara. Vamos a conocernos. {} pasos rápidos, solo unos minutos. ",
                        first_letter(&number(&ES_NUMBERS, of), true)
                    )
                },
                if last {
                    "Último paso: ".to_owned()
                } else {
                    format!("Paso {}: ", number(&ES_NUMBERS, at))
                },
            ),
        };
        if intro { opening + &step } else { step }
    }

    /// The English step words at the start of a quoted line, and the
    /// line's own words after them, as the skill keeps them (first letter
    /// in upper case). `at` and `of` are read back only as far as the
    /// words say them: the last step is `at == of`.
    fn find(quoted: &str) -> Option<(Self, String)> {
        if let Some(found) = Self::find_wifi(quoted) {
            return Some(found);
        }
        let (intro, of, rest) = match quoted.strip_prefix(EN_INTRO) {
            Some(rest) => {
                let (count, rest) = rest.split_once(" quick step")?;
                let of = 1 + EN_NUMBERS
                    .iter()
                    .position(|word| first_letter(word, true) == count)?;
                let rest = rest
                    .strip_prefix("s, just a few minutes. ")
                    .or_else(|| rest.strip_prefix(", just a few minutes. "))?;
                (true, Some(of), rest)
            }
            None => (false, None, quoted),
        };
        let (at, line) = if let Some(line) = rest.strip_prefix("Last step: ") {
            (None, line)
        } else {
            let rest = rest.strip_prefix("Step ")?;
            let (word, line) = rest.split_once(": ")?;
            (
                Some(1 + EN_NUMBERS.iter().position(|number| *number == word)?),
                line,
            )
        };
        // Not the last: any count past it; the last: its own place.
        let (at, of) = match (at, of) {
            (Some(at), Some(of)) => (at, of),
            (Some(at), None) => (at, at + 1),
            (None, Some(of)) => (of, of),
            (None, None) => (1, 1),
        };
        Some((Self::Step { at, of, intro }, first_letter(line, true)))
    }
}

impl Counter {
    /// [`Self::find`] for the walk Lamp leads by voice's words: the
    /// opening ("Hi! Let's get to know each other. We have seven steps.
    /// Wi-Fi is done. Now step two: "), or "Step 3 of 7: " or "Step 7 of 7, the last one: ".
    fn find_wifi(quoted: &str) -> Option<(Self, String)> {
        if let Some(rest) = quoted.strip_prefix(EN_WIFI_INTRO) {
            let (of, rest) = rest.split_once(EN_WIFI_DONE)?;
            let (at, line) = rest.split_once(": ")?;
            let word = |said: &str| Some(1 + EN_NUMBERS.iter().position(|number| *number == said)?);
            let (of, at) = (word(of)?, word(at)?);
            return (1..=of).contains(&at).then(|| {
                (
                    Self::Wifi {
                        at,
                        of,
                        intro: true,
                    },
                    first_letter(line, true),
                )
            });
        }
        let (intro, rest) = (false, quoted);
        let rest = rest.strip_prefix("Step ")?;
        let (at, rest) = rest.split_once(" of ")?;
        let at: usize = at.parse().ok()?;
        let (of, line) = match rest.split_once(", the last one: ") {
            Some((of, line)) if !of.contains(':') => (of, line),
            _ => rest.split_once(": ")?,
        };
        let of: usize = of.parse().ok()?;
        (1..=of)
            .contains(&at)
            .then(|| (Self::Wifi { at, of, intro }, first_letter(line, true)))
    }
}

/// The walk Lamp leads by voice's step words (#8871, the owner: "saying
/// the step matters"): "Step 2 of 7: ", the last "Step 7 of 7, the last
/// one: ", in `language`.
fn wifi_step(at: usize, of: usize, language: Option<Language>) -> String {
    let last = at == of;
    match (language, last) {
        (None, false) => format!("Step {at} of {of}: "),
        (None, true) => format!("Step {at} of {of}, the last one: "),
        (Some(Language::Vietnamese), false) => format!("Bước {at} trên {of}: "),
        (Some(Language::Vietnamese), true) => format!("Bước {at} trên {of}, bước cuối: "),
        (Some(Language::Japanese), false) => format!("ステップ{at}/{of}："),
        (Some(Language::Japanese), true) => format!("ステップ{at}/{of}、最後です："),
        (Some(Language::Chinese), false) => format!("第{at}步，共{of}步："),
        (Some(Language::Chinese), true) => format!("第{at}步，共{of}步，最后一步："),
        (Some(Language::Korean), false) => format!("{of}단계 중 {at}단계: "),
        (Some(Language::Korean), true) => format!("{of}단계 중 {at}단계, 마지막이에요: "),
        (Some(Language::French), false) => format!("Étape {at} sur {of} : "),
        (Some(Language::French), true) => format!("Étape {at} sur {of}, la dernière : "),
        (Some(Language::Danish), false) => format!("Trin {at} af {of}: "),
        (Some(Language::Danish), true) => format!("Trin {at} af {of}, det sidste: "),
        (Some(Language::Spanish), false) => format!("Paso {at} de {of}: "),
        (Some(Language::Spanish), true) => format!("Paso {at} de {of}, el último: "),
    }
}

/// The walk's opening with Wi-Fi counted (#8871, the owner's words), `of`
/// steps in all, the first ask step `at`: "Hi! Let's get to know each
/// other. We have seven steps. Wi-Fi is done. Now step two: ", in
/// `language`.
fn wifi_opening(at: usize, of: usize, language: Option<Language>) -> String {
    match language {
        None => format!(
            "{EN_WIFI_INTRO}{}{EN_WIFI_DONE}{}: ",
            number(&EN_NUMBERS, of),
            number(&EN_NUMBERS, at)
        ),
        Some(Language::Vietnamese) => format!(
            "Chào bạn! Mình làm quen nhau nhé. Mất vài phút thôi, nhưng giúp mình hiểu bạn hơn. Mình có {} bước. Wi-Fi xong rồi. Giờ là bước {}: ",
            number(&VI_NUMBERS, of),
            number(&VI_NUMBERS, at)
        ),
        Some(Language::Japanese) => format!(
            "こんにちは！仲良くなりましょう。数分かかりますが、あなたのお役に立つためです。全部で{of}ステップです。Wi-Fiは完了です。では、ステップ{at}："
        ),
        Some(Language::Chinese) => format!(
            "你好！我们来认识一下吧。要花几分钟，但能让我更好地帮你。一共{}步。Wi-Fi 已经好了。现在第{}步：",
            number(&ZH_NUMBERS, of),
            number(&ZH_NUMBERS, at)
        ),
        Some(Language::Korean) => format!(
            "안녕하세요! 서로 알아가 봐요. 몇 분 걸리지만, 제가 더 잘 도와드릴 수 있어요. 모두 {of}단계예요. Wi-Fi는 끝났어요. 이제 {at}단계: "
        ),
        Some(Language::French) => format!(
            "Bonjour ! Faisons connaissance. Ça prend quelques minutes, mais ça m'aide à bien vous servir. Il y a {} étapes. Le Wi-Fi est fait. Maintenant, étape {} : ",
            number(&FR_NUMBERS, of),
            number(&FR_NUMBERS, at)
        ),
        Some(Language::Danish) => format!(
            "Hej! Lad os lære hinanden at kende. Det tager et par minutter, men det hjælper mig med at gøre det godt for dig. Der er {} trin. Wi-Fi er klaret. Nu kommer trin {}: ",
            number(&DA_NUMBERS, of),
            number(&DA_NUMBERS, at)
        ),
        Some(Language::Spanish) => format!(
            "¡Hola! Vamos a conocernos. Toma unos minutos, pero me ayuda a funcionar bien para ti. Tenemos {} pasos. El Wi-Fi ya está listo. Ahora, el paso {}: ",
            number(&ES_NUMBERS, of),
            number(&ES_NUMBERS, at)
        ),
    }
}

/// `text` without the step words ([`Counter`], every language) that `line`
/// does not say: anywhere in it, or cut off at its end ("Step three:").
pub(super) fn without_step_words(text: &str, line: &str) -> String {
    let mut text = text.to_owned();
    for words in step_words() {
        if let Some(at) = line.find(&words) {
            // The line's own step: kept only with its own ask after it;
            // a step word opening some other ask goes with that ask
            // (tonight's B: "Step three: tell me one thing..." 12 s
            // before the walk's "Step three: pet the top of my head.").
            text = without_other_asks(&text, &words, clause(&line[at + words.len()..]));
            continue;
        }
        if line.contains(words.trim_end()) {
            continue;
        }
        text = text.replace(&words, "");
        if let Some(kept) = text.strip_suffix(words.trim_end()) {
            text = kept.trim_end().to_owned();
        }
    }
    text
}

/// Every step word, every language: "Step one: " .. "Step nine: ", then
/// "Last step: ".
fn step_words() -> Vec<String> {
    let languages = [
        None,
        Some(Language::Vietnamese),
        Some(Language::Japanese),
        Some(Language::Chinese),
        Some(Language::Korean),
        Some(Language::French),
        Some(Language::Danish),
        Some(Language::Spanish),
    ];
    languages
        .into_iter()
        .flat_map(|language| {
            (1..=9)
                .map(|at| Counter::Step {
                    at,
                    of: 10,
                    intro: false,
                })
                .chain([Counter::Step {
                    at: 1,
                    of: 1,
                    intro: false,
                }])
                // The walk Lamp leads by voice's (#8871): "Step 2 of 7: "
                // .. "Step 7 of 7, the last one: ".
                .chain((2..=9).flat_map(|of| {
                    (2..=of).map(move |at| Counter::Wifi {
                        at,
                        of,
                        intro: false,
                    })
                }))
                .map(move |counter| counter.said(language))
        })
        .collect()
}

/// Whether `pending`, a reply's opening not yet said, opens with a step
/// word or may still become one ("Step th"): its clause is then held to its
/// end, so [`without_step_words`] reads the whole ask (Reviewer-lead's P2 on
/// #5890: the first piece cut at 4 words, "Step three: tell me").
pub(super) fn may_open_a_step(pending: &str) -> bool {
    let pending = pending.trim_start();
    !pending.is_empty()
        && step_words()
            .iter()
            .any(|words| pending.starts_with(words.trim_end()) || words.starts_with(pending))
}

/// The clause `text` opens with: up to its first sentence end, kept.
fn clause(text: &str) -> &str {
    let end = text
        .char_indices()
        .find(|(_, c)| matches!(c, '.' | '!' | '?' | '。' | '！' | '？'))
        .map_or(text.len(), |(at, c)| at + c.len_utf8());
    &text[..end]
}

/// Its words, lowercased; a clause written without spaces (Japanese,
/// Chinese) by its letters.
fn words_of(clause: &str) -> Vec<String> {
    let clause = clause.to_lowercase();
    let words: Vec<String> = clause
        .split_whitespace()
        .map(|word| word.trim_matches(|c: char| !c.is_alphanumeric()).to_owned())
        .filter(|word| !word.is_empty())
        .collect();
    if words.len() > 1 {
        return words;
    }
    clause
        .chars()
        .filter(|c| c.is_alphanumeric())
        .map(String::from)
        .collect()
}

/// `text` with each `step` word whose clause is not `ask` dropped with that
/// clause. A clause is `ask` when at least half its words are `ask`'s, so the
/// model's own wording of the walk's ask keeps it.
// ponytail: a word-overlap test, not meaning; an ask reworded past half its
// words is dropped, the walk's next poll asks it again.
fn without_other_asks(text: &str, step: &str, ask: &str) -> String {
    let asked = words_of(ask);
    let mut kept = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(step) {
        kept.push_str(&rest[..at]);
        let after = &rest[at + step.len()..];
        let own = clause(after);
        let words = words_of(own);
        let same = words.iter().filter(|word| asked.contains(word)).count();
        if words.is_empty() || same * 2 >= words.len() {
            kept.push_str(&rest[at..at + step.len() + own.len()]);
        } else if kept.ends_with(' ') && after[own.len()..].is_empty() {
            kept.truncate(kept.trim_end().len());
        }
        rest = &after[own.len()..];
        if kept.is_empty() || kept.ends_with(' ') {
            rest = rest.trim_start();
        }
    }
    kept.push_str(rest);
    kept
}

/// "All done!" opening the walk's done line, with the owner's name when
/// the walk knows it: "All done, Mia!" (#4080).
pub(super) fn with_name(note: &str, name: Option<&str>) -> String {
    match name.filter(|name| !name.trim().is_empty()) {
        Some(name) => note
            .replacen("\"All done! ", &format!("\"All done, {}! ", name.trim()), 1)
            .replacen(
                "\"All set! ",
                &if super::walk_v2::short_name(name) {
                    format!("\"All set, {}! ", name.trim())
                } else {
                    "\"All set! ".to_owned()
                },
                1,
            ),
        None => note.to_owned(),
    }
}

/// The done line's opening in `language`, with or without the name.
fn all_done(language: Language, name: Option<&str>) -> String {
    match (language, name) {
        (Language::Vietnamese, None) => "Xong hết rồi! ".into(),
        (Language::Vietnamese, Some(name)) => format!("Xong hết rồi, {name}! "),
        (Language::Japanese, None) => "全部終わりました！".into(),
        (Language::Japanese, Some(name)) => format!("{name}さん、全部終わりました！"),
        (Language::Chinese, None) => "全部完成！".into(),
        (Language::Chinese, Some(name)) => format!("{name}，全部完成！"),
        (Language::Korean, None) => "모두 끝났어요! ".into(),
        (Language::Korean, Some(name)) => format!("{name}님, 모두 끝났어요! "),
        (Language::French, None) => "C'est terminé ! ".into(),
        (Language::French, Some(name)) => format!("C'est terminé, {name} ! "),
        (Language::Danish, None) => "Så er vi færdige! ".into(),
        (Language::Danish, Some(name)) => format!("Så er vi færdige, {name}! "),
        (Language::Spanish, None) => "¡Terminamos! ".into(),
        (Language::Spanish, Some(name)) => format!("¡Terminamos, {name}! "),
    }
}

/// "All done!" or "All done, X!" at a quoted line's start: the name, and
/// the rest of the line.
fn find_all_set(quoted: &str) -> Option<(Option<&str>, &str)> {
    if let Some(rest) = quoted.strip_prefix("All set! ") {
        return Some((None, rest));
    }
    let rest = quoted.strip_prefix("All set, ")?;
    let (name, rest) = rest.split_once("! ")?;
    Some((Some(name), rest))
}

fn find_all_done(quoted: &str) -> Option<(Option<&str>, &str)> {
    if let Some(rest) = quoted.strip_prefix("All done! ") {
        return Some((None, rest));
    }
    let rest = quoted.strip_prefix("All done, ")?;
    let (name, rest) = rest.split_once("! ")?;
    Some((Some(name), rest))
}

/// A note with the step words in its first quoted line (#4080), the
/// line's first letter in lower case after them. Kept in English here;
/// [`said`] says it in the owner's language.
pub(super) fn with_counter(note: &str, counter: Counter) -> String {
    let Some((head, rest)) = note.split_once('"') else {
        return note.to_owned();
    };
    let Some((quoted, tail)) = rest.split_once('"') else {
        return note.to_owned();
    };
    format!(
        "{head}\"{}{}\"{tail}",
        counter.said(None),
        first_letter(quoted, false)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Language; 7] = [
        Language::Vietnamese,
        Language::Japanese,
        Language::Chinese,
        Language::Korean,
        Language::French,
        Language::Danish,
        Language::Spanish,
    ];

    /// Every note the walk can say: the shipped skill's, and the code's.
    fn notes() -> Vec<String> {
        fn strings(value: &toml::Value, into: &mut Vec<String>) {
            match value {
                toml::Value::String(text) if text.starts_with('(') => into.push(text.clone()),
                toml::Value::Table(table) => table.values().for_each(|v| strings(v, into)),
                toml::Value::Array(list) => list.iter().for_each(|v| strings(v, into)),
                _ => {}
            }
        }
        let file: toml::Table =
            toml::from_str(include_str!("../../../../../skills/onboarding/skill.toml")).unwrap();
        let mut notes = Vec::new();
        strings(&toml::Value::Table(file), &mut notes);
        notes.extend(
            [
                super::super::skill::PREFERENCES_HELLO,
                super::super::skill::PREFERENCES_DONE,
                super::super::skill::LATER,
                super::super::skill::LAST_LATER,
                super::super::skill::PREFERENCES_DONE_HARNESS,
            ]
            .map(str::to_owned),
        );
        notes.extend(super::super::walk_v2::NOTES.map(str::to_owned));
        notes.extend(
            super::super::walk_v2::coached_notes()
                .into_iter()
                .map(str::to_owned),
        );
        notes.push(super::super::walk_v2::MAKE_DONE.replace("{skill}", "drink water"));
        // These are the runtime bridge's actual fixed utterances, not new
        // coaching. Keep the inventory tied to its source until its constants
        // become a shared public script definition.
        let face_source = include_str!("required_face_flow.rs");
        for line in [
            "I'll learn your face so I know you and keep your memories yours.",
            "Could you scoot a little closer? I'd love a good look at you.",
            "Now turn your head a little to the left… and to the right. Perfect!",
            "Take your time. Just look my way, like we're chatting.",
            "I couldn't finish learning your face just now. Let's try again.",
            "Got it! I'll know you from now on.",
        ] {
            assert!(face_source.contains(line), "face script changed: {line}");
            notes.push(format!(
                "(Say only this, nothing before or after it: \"{line}\")"
            ));
        }
        // The four-angle face photos' fixed lines (`PAI_FACE_ANGLES`).
        for line in super::super::face_angles::LINES {
            notes.push(format!(
                "(Say only this, nothing before or after it: \"{line}\")"
            ));
        }
        for line in [
            "Got it, Generated! I'll know you from now on.",
            "Generated, did I get that right?",
            "Just a moment, I'm getting my latest update.",
            "All set!",
            "What should I call you?",
        ] {
            notes.push(format!(
                "(Say only this, nothing before or after it: \"{line}\")"
            ));
        }
        assert!(notes.len() > 60, "{}", notes.len());
        notes
    }

    /// Each quoted line of a note that is a sentence, not a step's name.
    fn sentences(note: &str) -> Vec<&str> {
        note.split('"')
            .skip(1)
            .step_by(2)
            .filter(|part| part.contains(' '))
            .collect()
    }

    /// Each fixed line comes out in each language, inside the same note: the
    /// instruction as it is, its quoted lines translated, and the note
    /// still fits one written turn and still reads as a fixed line.
    #[test]
    fn every_fixed_line_is_said_in_each_language() {
        for note in notes() {
            assert_eq!(said(note.clone(), None), note);
            for language in ALL {
                let told = said(note.clone(), Some(language));
                assert!(told.len() <= pai_gemini::wire::MAX_NOTE_BYTES, "{told}");
                assert_eq!(
                    told.matches('"').count(),
                    note.matches('"').count(),
                    "{told}"
                );
                for english in sentences(&note) {
                    assert!(!told.contains(english), "{language:?}: {english}");
                }
                assert_eq!(
                    super::super::fixed_words(&told).is_some(),
                    super::super::fixed_words(&note).is_some(),
                    "{told}"
                );
            }
        }
    }

    #[test]
    fn required_face_dynamic_slots_and_done_keep_names_exactly_once() {
        for language in ALL {
            for english in [
                "Generated, did I get that right?",
                "Got it, Generated! I'll know you from now on.",
                "I made Generated. You can change it any time in the app.",
            ] {
                let translated = line_in(english, language).unwrap();
                assert_eq!(translated.matches("Generated").count(), 1, "{translated}");
                assert!(!translated.contains('{') && !translated.contains('}'));
                assert_ne!(translated, english);
            }
            let done = super::super::walk_v2::done_line();
            let done = with_name(&done, Some("Generated"));
            let translated = said(done.clone(), Some(language));
            assert_eq!(translated.matches("Generated").count(), 1, "{translated}");
            assert!(!translated.contains("Try asking me anything"));
            assert_eq!(said(done.clone(), None), done);
        }
    }

    /// The walk's last words (#4080, the lead, 9 Nov; before, where the
    /// app's buttons guide is, #1711 item 1), in each of the five
    /// languages, opening "All done!".
    #[test]
    fn the_walks_done_line_ends_with_where_the_buttons_guide_is() {
        let done = super::super::skill::PREFERENCES_DONE;
        let closing = [
            (
                None,
                "All done! You can add more skills in the Autonomous app. Now, ask me anything.",
            ),
            (
                Some(Language::Vietnamese),
                "Xong hết rồi! Bạn có thể thêm kỹ năng trong app Autonomous. Giờ thì hỏi mình bất cứ điều gì nhé.",
            ),
            (
                Some(Language::Japanese),
                "全部終わりました！Autonomous アプリでスキルを追加できます。では、何でも聞いてください。",
            ),
            (
                Some(Language::Chinese),
                "全部完成！你可以在 Autonomous App 里添加更多技能。现在，问我什么都行。",
            ),
            (
                Some(Language::Korean),
                "모두 끝났어요! Autonomous 앱에서 스킬을 더 추가할 수 있어요. 이제 무엇이든 물어보세요.",
            ),
            (
                Some(Language::French),
                "C'est terminé ! Vous pouvez ajouter d'autres compétences dans l'application Autonomous. Maintenant, demandez-moi ce que vous voulez.",
            ),
            (
                Some(Language::Danish),
                "Så er vi færdige! Du kan tilføje flere færdigheder i Autonomous-appen. Spørg mig nu om hvad som helst.",
            ),
            (
                Some(Language::Spanish),
                "¡Terminamos! Puedes agregar más habilidades en la app de Autonomous. Ahora, pregúntame lo que quieras.",
            ),
        ];
        for (language, line) in closing {
            let told = said(done.to_owned(), language);
            let words = super::super::fixed_words(&told).unwrap();
            assert!(words.ends_with(line), "{language:?}: {words}");
        }
    }

    /// #5488: each closing with the sentence about Harness is that closing,
    /// word for word, then the sentence, in English and in each language.
    #[test]
    fn a_closing_with_harness_is_the_closing_then_the_sentence() {
        let sentence = super::super::harness_line::SENTENCE;
        let plain = super::super::skill::PREFERENCES_DONE;
        let with = super::super::skill::PREFERENCES_DONE_HARNESS;
        for language in std::iter::once(None).chain(ALL.into_iter().map(Some)) {
            let words = |note: &str| {
                let told = said(note.to_owned(), language);
                super::super::fixed_words(&told).unwrap().to_owned()
            };
            let alone = language.map_or_else(
                || sentence.to_owned(),
                |language| line_in(sentence, language).unwrap(),
            );
            // Japanese and Chinese write no space after their full stop.
            let plain = words(plain);
            let space = if plain.ends_with('。') { "" } else { " " };
            assert_eq!(
                words(with),
                format!("{plain}{space}{alone}"),
                "{language:?}"
            );
        }
    }

    #[test]
    fn the_call_name_stays_lamp_and_no_line_breaks_its_quotes() {
        for (english, said) in LINES {
            for line in said {
                assert!(!line.contains('"'), "{line}");
                assert!(!line.contains("ランプ"), "{line}");
                assert_eq!(line.contains("Hey Lamp"), english.contains("Hey Lamp"));
                assert_eq!(line.matches('{').count(), english.matches('{').count());
            }
        }
    }

    #[test]
    fn a_slot_is_filled_in_the_language() {
        let privacy = "(Say only this, nothing before or after it: \"Find my privacy switch on my back. Close it, then open it again.\" Do not explain it, claim success or ask a tool to mark privacy done.)";
        let told = said(privacy.into(), Some(Language::Japanese));
        assert!(told.contains("プライバシースイッチを探してください（on my back）。"));
        assert!(
            told.ends_with(
                "\" Do not explain it, claim success or ask a tool to mark privacy done.)"
            )
        );
        let confirm =
            "(Otherwise ask them, in a few words: \"Did I get that right, Linh?\" Nothing more.)";
        assert_eq!(
            said(confirm.into(), Some(Language::Vietnamese)),
            "(Otherwise ask them, in a few words: \"Linh, mình nghe đúng chưa?\" Nothing more.)"
        );
    }

    /// An unknown language is English: nothing here changes.
    #[test]
    fn an_unknown_language_falls_back_to_english() {
        let chosen = Language::parse("de").ok().flatten();
        assert_eq!(chosen, None);
        let note = super::super::skill::PREFERENCES_HELLO.to_owned();
        assert_eq!(said(note.clone(), chosen), note);
    }

    /// Lines in one language: a plain yes, a plain no, a question, the
    /// hello's yes, a quiet-hours answer naming a time, a greeting.
    struct Said {
        yes: &'static [&'static str],
        no: &'static [&'static str],
        questions: &'static [&'static str],
        hello_yes: &'static [&'static str],
        times: &'static [&'static str],
        greetings: &'static [&'static str],
        names: &'static [&'static str],
    }

    fn said_in(language: Language) -> Said {
        match language {
            Language::Vietnamese => Said {
                yes: &["Có.", "Vâng.", "Được, không sao.", "Ừ, đúng rồi"],
                no: &["Không.", "Không, cảm ơn.", "Đừng nhé."],
                questions: &["Giờ yên lặng là gì?", "Bạn nói gì cơ?", "Nghĩa là sao?"],
                hello_yes: &["Có, làm ơn.", "Được ạ."],
                times: &[
                    "Sau mười giờ tối.",
                    "Từ 10 giờ đêm đến 6 giờ sáng.",
                    "sau mười giờ tối",
                ],
                greetings: &["Xin chào Lamp.", "Chào buổi tối."],
                names: &["Linh", "Tên mình là Linh."],
            },
            Language::Japanese => Said {
                yes: &["はい。", "うん、いいよ。", "はい、問題ないです。"],
                no: &["いいえ。", "いや、やめてください。", "だめです。"],
                questions: &[
                    "静かな時間って何？",
                    "もう一度言ってもらえますか",
                    "何時から？",
                ],
                hello_yes: &["はい、お願いします。", "いいですよ。"],
                times: &["夜十時以降。", "夜10時から朝6時まで。", "夜十時以降"],
                greetings: &["こんにちは、Lamp。", "こんばんは。"],
                names: &["さくら", "名前はさくらです。"],
            },
            Language::Chinese => Said {
                yes: &["好的。", "可以。", "是的，没问题。"],
                no: &["不。", "不要。", "不用了，谢谢。"],
                questions: &["安静时间是什么？", "你说什么", "什么时候？"],
                hello_yes: &["好的，可以。", "可以啊。"],
                times: &["晚上十点以后。", "晚上10点到早上6点。", "晚上十点以后"],
                greetings: &["你好，Lamp。", "晚上好。"],
                names: &["小明", "我叫小明。"],
            },
            Language::Korean => Said {
                yes: &["네.", "네, 좋아요.", "물론이죠."],
                no: &["아니요.", "아니요, 괜찮아요.", "싫어요."],
                questions: &["조용한 시간이 뭐예요?", "다시 말해 주세요", "뭐라고요"],
                hello_yes: &["네, 부탁해요.", "좋아요."],
                times: &[
                    "밤 열 시 이후요.",
                    "밤 10시부터 아침 6시까지.",
                    "밤 열 시 이후",
                ],
                greetings: &["안녕하세요, Lamp.", "좋은 아침이에요."],
                names: &["민수", "제 이름은 민수예요."],
            },
            Language::French => Said {
                yes: &["Oui.", "Oui, bien sûr.", "D'accord, pas de problème."],
                no: &["Non.", "Non, merci.", "Surtout pas."],
                questions: &[
                    "C'est quoi, les heures calmes ?",
                    "Vous avez dit quoi ?",
                    "Ça veut dire quoi ?",
                ],
                hello_yes: &["Oui, s'il vous plaît.", "Volontiers."],
                times: &[
                    "Après dix heures du soir.",
                    "De 22 heures à 6 heures du matin.",
                    "après dix heures du soir",
                ],
                greetings: &["Bonjour Lamp.", "Bonsoir."],
                names: &["Camille", "Je m'appelle Camille."],
            },
            Language::Danish => Said {
                yes: &["Ja.", "Ja, selvfølgelig.", "Okay, intet problem."],
                no: &["Nej.", "Nej tak.", "Slet ikke."],
                questions: &[
                    "Hvad er stille timer?",
                    "Hvad sagde du?",
                    "Hvad betyder det?",
                ],
                hello_yes: &["Ja tak.", "Ja, gerne."],
                times: &[
                    "Efter klokken ti om aftenen.",
                    "Fra klokken 22 til 6 om morgenen.",
                    "efter klokken ti om aftenen",
                ],
                greetings: &["Hej Lamp.", "Godaften."],
                names: &["Mads", "Jeg hedder Mads."],
            },
            Language::Spanish => Said {
                yes: &["Sí.", "Sí, claro.", "Dale, no hay problema."],
                no: &["No.", "No, gracias.", "Para nada."],
                questions: &[
                    "¿Qué son las horas de silencio?",
                    "¿Qué dijiste?",
                    "¿Qué significa eso?",
                ],
                hello_yes: &["Sí, por favor.", "Sí, dale."],
                times: &[
                    "Después de las diez de la noche.",
                    "De 22 a 6 de la mañana.",
                    "después de las diez de la noche",
                ],
                greetings: &["Hola Lamp.", "Buenas noches."],
                names: &["Camila", "Me llamo Camila."],
            },
        }
    }

    #[test]
    fn each_language_reads_a_plain_yes_and_a_plain_no() {
        for language in ALL {
            let lines = said_in(language);
            for line in lines.yes {
                let read = read(language, line);
                assert_eq!(read.yes_or_no, Some(true), "{language:?}: {line}");
                assert!(read.agrees && !read.refuses, "{language:?}: {line}");
            }
            for line in lines.no {
                let read = read(language, line);
                assert_eq!(read.yes_or_no, Some(false), "{language:?}: {line}");
                assert!(read.refuses && !read.agrees, "{language:?}: {line}");
                // A no answers the quiet hours: none.
                assert!(read.quiet_hours, "{language:?}: {line}");
            }
        }
    }

    #[test]
    fn a_french_mark_with_moi_still_names_someone() {
        for line in [
            "Appelez-moi Camille.",
            "Appelle-moi Camille.",
            "Moi c'est Camille.",
            "Moi, c'est Camille.",
            "Je m'appelle Camille.",
        ] {
            assert!(read(Language::French, line).names_someone, "{line}");
        }
        // "moi" alone, or a word that is no name after the mark, still isn't.
        for line in ["Moi.", "C'est moi.", "Je suis prêt.", "Moi c'est bien."] {
            assert!(!read(Language::French, line).names_someone, "{line}");
        }
    }

    /// #10520: a Spanish name told the ways a Spanish speaker tells it
    /// ("Llámame Camila", as #8516's "Appelez-moi Camille"), the voseo's
    /// "Llamame" too; the call as Deepgram `es` may write it is no name.
    #[test]
    fn a_spanish_mark_names_someone() {
        for line in [
            "Llámame Camila.",
            "Llamame Camila.",
            "Me llamo Camila.",
            "Mi nombre es Camila.",
            "Soy Camila.",
            "Me dicen Cami.",
        ] {
            assert!(read(Language::Spanish, line).names_someone, "{line}");
        }
        for line in ["Soy yo.", "Estoy lista.", "Ey.", "Hay.", "Lámpara."] {
            assert!(!read(Language::Spanish, line).names_someone, "{line}");
        }
    }

    #[test]
    fn each_language_takes_a_question_as_no_answer() {
        for language in ALL {
            for line in said_in(language).questions {
                let read = read(language, line);
                assert!(read.asks || read.again, "{language:?}: {line}");
                assert!(!read.names_someone, "{language:?}: {line}");
            }
        }
        // A full-width mark is a question too.
        assert!(read(Language::Japanese, "本当？").asks);
        assert!(read(Language::Chinese, "真的？").asks);
        // The question's own words name no time.
        assert!(!read(Language::Vietnamese, "Giờ yên lặng là gì?").quiet_hours);
        assert!(!read(Language::Japanese, "静かな時間って何？").quiet_hours);
        assert!(!read(Language::Chinese, "安静时间是什么？").quiet_hours);
        assert!(!read(Language::Korean, "조용한 시간이 뭐예요?").quiet_hours);
    }

    #[test]
    fn each_language_answers_the_hello_and_greets() {
        for language in ALL {
            let lines = said_in(language);
            for line in lines.hello_yes {
                let read = read(language, line);
                assert!(read.hello_yes && !read.names_hours, "{language:?}: {line}");
            }
            for line in lines.greetings {
                let read = read(language, line);
                assert!(read.greets, "{language:?}: {line}");
                // A greeting is neither the hello's yes nor a time.
                assert!(!read.hello_yes && !read.quiet_hours, "{language:?}: {line}");
            }
        }
    }

    #[test]
    fn each_language_takes_a_quiet_hours_answer_naming_a_time() {
        for language in ALL {
            for line in said_in(language).times {
                let read = read(language, line);
                assert!(read.quiet_hours && read.names_hours, "{language:?}: {line}");
                assert!(
                    !read.asks && !read.again && !read.greets,
                    "{language:?}: {line}"
                );
            }
        }
    }

    /// Reviewer-three's P1 and Fourth's P2 on #4506: a maybe, a filler, a
    /// "let me think" or a question without its mark is never a consent and
    /// never the hello's answer, whatever yes word it holds; a plain no
    /// still is one.
    #[test]
    fn a_maybe_a_filler_or_a_question_never_consents() {
        for (language, lines) in [
            (
                Language::Vietnamese,
                &[
                    "Có lẽ",
                    "Có lẽ vậy",
                    "Có thể",
                    "Được rồi, để mình nghĩ đã",
                    "Ừ, để mình nghĩ đã",
                    "Để sau nhé",
                    "Được, nhưng giải thích thêm đã",
                    "Có khi",
                    "Chắc là được",
                    "Vâng, để sau nhé",
                    "Có, có khi",
                    "Có, chắc vậy",
                    "Được, chưa chắc",
                    "Có, nhưng để sau",
                    "Vâng, lát nữa",
                    "Có, không biết nữa",
                ][..],
            ),
            (
                Language::Japanese,
                &[
                    "そうですね",
                    "ええと",
                    "ええと、わからない",
                    "ふうん",
                    "はい、でもちょっと待って",
                    "はい、ちょっと考えさせて",
                    "うーん",
                    "ちょっと待って",
                    "いいですか",
                    "あとでね",
                    "はい、説明してください",
                    "はい、わかんない",
                    "はい、後で",
                    "はい、たぶん",
                    "うん、多分",
                    "はい、かも",
                    "はい、でも",
                    "はい、いいけど",
                    "はい、あとで",
                    "はい、まだ",
                    "はい、わからない",
                ][..],
            ),
            (
                Language::Chinese,
                &[
                    "可以吗",
                    "好吗",
                    "对了",
                    "好像是吧",
                    "好吧，我想想",
                    "嗯，好像是",
                    "让我想一下",
                    "等一下",
                    "稍后再说",
                    "好的，你先解释一下",
                    "好，或许吧",
                    "好，以后再说",
                    "好，也许",
                    "好的，可能吧",
                    "可以，但是",
                    "好，不过",
                    "好，等一下",
                    "好，再说吧",
                    "好，不知道",
                    "好，还没",
                ][..],
            ),
            (
                Language::Korean,
                &[
                    "그래서요",
                    "예를 들면요",
                    "그래요",
                    "음, 글쎄요",
                    "잠깐만요",
                    "생각해 볼게요",
                    "나중에요",
                    "네, 설명해 주세요",
                    "네, 그런데요",
                    "네, 어쩌면요",
                    "네, 나중에요",
                    "네, 그렇지만요",
                    "네, 그래도요",
                    "네, 혹시요",
                    "네, 이따가요",
                    "네, 다음에요",
                    "네, 모르겠어요",
                    "네, 아직요",
                    "네, 다만요",
                    "네, 음",
                    "됩니까",
                    "그런 건가요",
                    "할래요",
                    "그렇죠",
                ][..],
            ),
            (
                Language::French,
                &[
                    "Peut-être",
                    "Oui, peut-être",
                    "Euh",
                    "Je ne sais pas",
                    "Oui, mais plus tard",
                    "Attendez",
                    "Laissez-moi réfléchir",
                    "Oui, plus tard",
                    "On verra",
                    "D'accord, mais expliquez d'abord",
                    "Oui, euh",
                    "Bof",
                ][..],
            ),
            (
                Language::Danish,
                &[
                    "Måske",
                    "Ja, måske",
                    "Øh",
                    "Jeg ved det ikke",
                    "Ja, men senere",
                    "Vent lidt",
                    "Lad mig tænke",
                    "Ja, senere",
                    "Vi får se",
                    "Okay, men forklar først",
                    "Ja, øh",
                    "Hmm",
                ][..],
            ),
            (
                Language::Spanish,
                &[
                    "Quizás",
                    "Sí, tal vez",
                    "Eh",
                    "No sé",
                    "Sí, pero más tarde",
                    "Espera un momento",
                    "Déjame pensar",
                    "Sí, más tarde",
                    "Vamos a ver",
                    "Dale, pero explícame primero",
                    "Sí, eh",
                    "Mmm",
                ][..],
            ),
        ] {
            for line in lines {
                let read = read(language, line);
                // Neither the consent's yes nor any answer to the hello,
                // nor the yes that ends "who you are" (a Korean customer's
                // review of #4506, A1, and #4768's P1 in each language).
                assert_eq!(read.yes_or_no, None, "{language:?}: {line}");
                assert!(!read.agrees, "{language:?}: {line}");
                assert!(!read.hello_yes && !read.about_hello, "{language:?}: {line}");
            }
        }
        for (language, no) in [
            (Language::Vietnamese, "Không"),
            (Language::Japanese, "いいえ"),
            (Language::Chinese, "不要"),
            (Language::Korean, "아니요"),
            (Language::French, "Non"),
            (Language::Danish, "Nej"),
            (Language::Spanish, "No"),
        ] {
            assert_eq!(read(language, no).yes_or_no, Some(false), "{language:?}");
        }
        // A plain yes still agrees.
        for (language, lines) in [
            (
                Language::Vietnamese,
                &[
                    "Có",
                    "Được",
                    "Chắc chắn",
                    "Chắc chắn rồi",
                    "Được mà",
                    "Có mà",
                ][..],
            ),
            (Language::Japanese, &["はい", "うん", "もちろん"][..]),
            (Language::Chinese, &["好的", "可以", "是的", "当然"][..]),
            (Language::Korean, &["네", "좋아요"][..]),
            (
                Language::French,
                &["Oui", "D'accord", "Bien sûr", "Ouais", "Pas de problème"][..],
            ),
            (
                Language::Danish,
                &["Ja", "Okay", "Selvfølgelig", "Jep", "Intet problem"][..],
            ),
            (
                Language::Spanish,
                &["Sí", "Dale", "Claro", "De acuerdo", "No hay problema"][..],
            ),
        ] {
            for line in lines {
                assert!(read(language, line).agrees, "{language:?}: {line}");
            }
        }
    }

    /// A bare yes with a politeness ending, "please" or "thanks" is still a
    /// bare yes: it consents and answers the hello.
    #[test]
    fn a_bare_yes_with_please_or_politeness_consents() {
        for (language, lines) in [
            (
                Language::Vietnamese,
                &["Vâng ạ", "Có, làm ơn", "Được nhé", "Dạ vâng ạ"][..],
            ),
            (
                Language::Japanese,
                &[
                    "はい、お願いします",
                    "うん、いいよ",
                    "ええ、どうぞ",
                    "はい、そうです",
                ][..],
            ),
            (
                Language::Chinese,
                &["好的，谢谢", "可以，请", "对的", "是的呀"][..],
            ),
            (
                Language::Korean,
                &[
                    "네, 부탁해요",
                    "네, 좋아요",
                    "예, 감사합니다",
                    "네, 주세요",
                    // A Korean customer's review of #4506, A2.
                    "넵",
                    "네네",
                    "예예",
                    "넹",
                    "그럼요",
                    "당연하죠",
                    "당연하지",
                    "좋습니다",
                    "오케이",
                    "허락할게요",
                    "물론이죠",
                    "네, 그렇게 하세요",
                    "네, 그러세요",
                    "네, 하세요",
                    "네, 해도 돼요",
                    "네, 돼요",
                    "네, 됩니다",
                ][..],
            ),
            (
                Language::French,
                &[
                    "Oui, merci",
                    "Oui, s'il vous plaît",
                    "D'accord, merci",
                    "Avec plaisir",
                    "Oui, d’accord",
                    "Allez-y",
                ][..],
            ),
            (
                Language::Danish,
                &[
                    "Ja tak",
                    "Ja, mange tak",
                    "Okay, tak",
                    "Gerne",
                    "Ja, gerne",
                    "Ja, det er fint",
                ][..],
            ),
            (
                Language::Spanish,
                &[
                    "Sí, gracias",
                    "Sí, por favor",
                    "Dale, gracias",
                    "Claro que sí",
                    "Sí, dale",
                    "Sí, está bien",
                ][..],
            ),
        ] {
            for line in lines {
                let read = read(language, line);
                assert_eq!(read.yes_or_no, Some(true), "{language:?}: {line}");
                assert!(read.answers_hello && read.hello_yes, "{language:?}: {line}");
                assert!(!read.holds_hello, "{language:?}: {line}");
            }
        }
    }

    /// A Korean customer's review of #4506: what a Korean speaker means.
    #[test]
    fn korean_reads_as_a_korean_speaker_means_it() {
        let ko = |line| read(Language::Korean, line);
        // A2: maybe "no thanks" or "I heard you": asked again.
        for line in ["괜찮아요", "괜찮습니다", "알겠어요", "알겠습니다", "그래요"]
        {
            assert_eq!(ko(line).yes_or_no, None, "{line}");
        }
        assert!(!ko("그래요").agrees && ko("그래").agrees);
        // A5: a question without its mark; a bare yes ending so is none.
        for line in [
            "됩니까",
            "그런 건가요",
            "할래요",
            "그렇죠",
            "그렇지요",
            "맞는가요",
        ] {
            assert!(ko(line).asks, "{line}");
        }
        assert!(!ko("물론이죠").asks);
        // A3: a refusal, by its own syllables.
        for line in [
            "아닙니다",
            "안 됩니다",
            "하지 마세요",
            "하지 말아 주세요",
            "하지마",
            "안 해요",
            "말아 주세요",
        ] {
            let read = ko(line);
            assert_eq!(read.yes_or_no, Some(false), "{line}");
            assert!(read.refuses && !read.agrees, "{line}");
        }
        // A4: "음악" and "음성" are no "음".
        for line in ["네, 음악", "음성 좋아요"] {
            assert!(!ko(line).puts_off, "{line}");
        }
        assert!(ko("음").puts_off);
        // A6: a filler is no name.
        for line in [
            "잠시만요",
            "글쎄요",
            "나중에요",
            "그냥요",
            "몰라요",
            "램프",
            "헤이",
            "어쩌면요",
            "어",
        ] {
            assert!(!ko(line).names_someone, "{line}");
        }
        // A4 and A7: a name may start with a yes or a filler syllable.
        for line in ["예린", "저는 예린이에요", "예준", "응수", "음석", "어진"] {
            let read = ko(line);
            assert!(read.names_someone && !read.agrees, "{line}");
        }
        assert!(ko("네요").agrees && !ko("네요").names_someone);
        // A8: asking to hear it again.
        for line in [
            "안 들려요",
            "안 들렸어요",
            "못 알아들었어요",
            "한 번 더요",
            "다시 한 번",
        ] {
            let read = ko(line);
            assert!(read.again && read.holds_hello, "{line}");
            assert_eq!(read.yes_or_no, None, "{line}");
        }
        // A9: one o'clock is an hour.
        for line in ["새벽 한 시까지", "한시 이후"] {
            assert!(ko(line).quiet_hours, "{line}");
        }
        // A11: a greeting.
        for line in ["반가워요", "반갑습니다"] {
            let read = ko(line);
            assert!(read.greets && !read.names_someone, "{line}");
        }
        // A Korean commenter's note on #4473: a casual 어 opening the line
        // is a yes when a bare yes follows it.
        for line in ["어, 해", "어 좋아", "어, 네", "어 응"] {
            let read = ko(line);
            assert!(read.agrees, "{line}");
            assert_eq!(read.yes_or_no, Some(true), "{line}");
            assert!(read.hello_yes && !read.names_someone, "{line}");
        }
        // Before a wait, a "but" or a no, or inside a longer line, it is a
        // hesitation, no yes.
        // Alone it is the commonest filler, and "어…" with a pause is heard
        // as "어" (Reviewer-lead's P2 on #4856): it reads as nothing.
        for line in [
            "어",
            "어.",
            "어…",
            "어, 잠깐만",
            "어, 근데",
            "어 잠시만요",
            "음 어 좋아",
        ] {
            let read = ko(line);
            assert!(!read.agrees && read.yes_or_no.is_none(), "{line}");
            assert!(!read.hello_yes && !read.names_someone, "{line}");
        }
        assert_eq!(ko("어, 아니").yes_or_no, Some(false));
        assert!(ko("어?").asks && !ko("어?").agrees);
        // Before a name, it drops: the name is heard, and no yes.
        let named = ko("어… 민수예요");
        assert!(named.names_someone && !named.agrees && named.yes_or_no.is_none());
    }

    #[test]
    fn each_language_hears_a_name() {
        for language in ALL {
            let lines = said_in(language);
            for line in lines.names {
                assert!(read(language, line).names_someone, "{language:?}: {line}");
            }
            for line in lines.yes.iter().chain(lines.no).chain(lines.greetings) {
                assert!(!read(language, line).names_someone, "{language:?}: {line}");
            }
        }
    }

    /// A Korean commenter's second read on #4473: everyday answers.
    #[test]
    fn korean_everyday_answers_read_as_meant() {
        let ko = |line| read(Language::Korean, line);
        // A casual yes, and one said twice quickly as one word.
        for line in ["그래 맞아", "그래", "맞아맞아"] {
            let read = ko(line);
            assert!(read.agrees && !read.refuses, "{line}");
            assert_eq!(read.yes_or_no, Some(true), "{line}");
            assert!(!read.names_someone, "{line}");
        }
        // "It's 민수": a yes to the name asked back, no new name; a kept name
        // drops its 야 (`language::without_vocative`).
        let named = ko("맞아, 민수야");
        assert!(named.agrees && !named.names_someone && !named.refuses);
        assert_eq!(named.yes_or_no, None);
        assert_eq!(
            crate::language::without_vocative("민수야", Some(Language::Korean)),
            "민수"
        );
        // "You don't have to" is a no: its 해도 돼 or 돼 never agrees.
        for line in [
            "안 해도 돼",
            "하지 않아도 돼",
            "아니야 괜찮아",
            "고마워, 하지만 안 해도 돼",
            "고마워요, 그런데 안 해도 돼요",
        ] {
            let read = ko(line);
            assert!(read.refuses && !read.agrees, "{line}");
            assert_eq!(read.yes_or_no, Some(false), "{line}");
            assert!(!read.puts_off && !read.names_someone, "{line}");
        }
        // A "but" before a yes, or with no no after it, still puts it off,
        // as does another put-off with it or "아니면" ("or else") after it;
        // "not now, later" too (Reviewer-lead's P3s on #4858).
        for line in [
            "아니, 하지만 해도 돼",
            "네, 근데요",
            "안 돼, 근데 생각해 볼게",
            "글쎄, 근데 싫지는 않아요",
            "지금은 안 돼, 이따가",
            "네, 근데 아니면 나중에",
            "좋아, 근데 아니면 말고",
        ] {
            let read = ko(line);
            assert!(!read.agrees && read.yes_or_no.is_none(), "{line}");
            assert!(read.puts_off, "{line}");
        }
        // "No need to ask" is no strict no (Reviewer-lead's P3 on #4858).
        assert_eq!(ko("굳이 묻지 않아도 돼요").yes_or_no, None);
        // "Yes, but the name is wrong", after a misheard name: a no, never
        // a yes that keeps it (Reviewer-lead's P2 on #4858).
        let wrong = ko("네, 근데 이름이 틀려요");
        assert!(wrong.refuses && !wrong.agrees && !wrong.puts_off);
        assert_eq!(wrong.yes_or_no, Some(false));
        // "됐어" is "I'm ready" or "no thanks": no answer to a consent. "다음"
        // and "패스" are no answer either, and none is a name.
        for line in ["됐어", "됐어요", "다음", "패스"] {
            let read = ko(line);
            assert!(!read.agrees && !read.refuses, "{line}");
            assert_eq!(read.yes_or_no, None, "{line}");
            assert!(!read.names_someone, "{line}");
        }
        // 엉, 웅 and 응응 are no yes: the commenter finds them childish or rude.
        for line in ["엉", "웅", "응응"] {
            assert!(!ko(line).agrees && ko(line).yes_or_no.is_none(), "{line}");
        }
    }
}
