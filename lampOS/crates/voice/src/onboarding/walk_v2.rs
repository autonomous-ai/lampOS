//! The walk Lamp leads by voice (#8871), off unless
//! `LAMP_ONBOARDING_WALK_V2=on`: after "how you sound", the person tries one
//! skill by voice ("turn blue") and makes one ("remind me to drink water
//! every 30 minutes"). The public six-step order stays fixed; update is a
//! prelude and required face collection is part of "who you are". The
//! approved 29 November lines have no spoken step numbers. The walk ends
//! with the Store.
//!
//! Both new steps are the walk's own, in code: the skill file's `order`
//! stays as it is, since an older build refuses a step it doesn't know
//! there (`skill::Definition`, `deny_unknown_fields`). With the switch on
//! they are put after "how you sound" in the order Voice snapshots
//! ([`extend`]), and the provider worker reads the same order
//! ([`super::installed_order`]).
//!
//! Each new step ends done only by evidence the worker sees, never a
//! report: a light call that ran from the person's own line for "try a
//! skill", and a skill `make_skill` made and put on from their own line for
//! "make a skill" (the runtime adapter and [`post_evidence`], with a bounded
//! mailbox row accepted only for the same walk and cancellation generation).
//!
//! A person who asks where the walk is ("which step are we on?", "how many
//! more?", "is setup done?") hears the runner's own fixed line, from its
//! real state ([`StateLines`]), with the step's ask in it: the second
//! route's worker says it as is, no chat asked ([`state_words`]). The model
//! is never told the steps.
mod bench_guards;
pub(crate) use bench_guards::{
    after_its_step, blue_try_words, face_announced, make_refused_note, note_make_refused,
    try_force, try_words, walk_quote_holds,
};

use super::{Step, skill::StepWords};
use crate::language::Language;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;

/// The two steps' ids, as the progress file and the app name them.
pub const TRY_SKILL: &str = "try_skill";
pub const MAKE_SKILL: &str = "make_skill";
/// The new steps, in their order.
pub(crate) const STEPS: [Step; 2] = [Step::TrySkill, Step::MakeSkill];
/// The walk's six steps after Wi-Fi, as the app counts them.
pub(crate) const WALK: [Step; 6] = [
    Step::WhereYouSit,
    Step::WhoYouAre,
    Step::Touch,
    Step::HowYouSound,
    Step::TrySkill,
    Step::MakeSkill,
];
/// The quiet after an ask before its one reminder (#8871: 10 s).
pub(crate) const REMIND_QUIET_US: u64 = 10_000_000;

/// A step that, tried and not done, is offered again later like one
/// nobody tried (#8871): every walk step but where you sit, which is never
/// later; required face is never deferred by this helper.
pub(crate) fn again_later(step: Step) -> bool {
    WALK.contains(&step) && !matches!(step, Step::WhereYouSit | Step::WhoYouAre)
}

/// Disabled in the product. Tests can opt in directly.
pub fn on() -> bool {
    #[cfg(test)]
    if ON_FOR_TEST.with(std::cell::Cell::get) || ISOLATED_WALK.get().is_some() {
        return true;
    }
    false
}

/// Isolated owner refresh tests also exercise the walk on background threads.
#[cfg(test)]
pub(crate) static ISOLATED_WALK: std::sync::OnceLock<()> = std::sync::OnceLock::new();

#[cfg(test)]
thread_local! {
    static ON_FOR_TEST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The switch on for this test's thread only.
#[cfg(test)]
pub(crate) fn set_on_for_test(on: bool) {
    ON_FOR_TEST.with(|cell| cell.set(on));
}

/// The exact approved six public IDs, independent of legacy installed
/// ordering. Update and the local name/face phases do not add public IDs.
pub(crate) fn with_steps(_order: &[Step]) -> Vec<Step> {
    // V2 is one exact walk. An older installed definition must not insert
    // privacy, room sounds, giving or expressions into this approved order.
    WALK.to_vec()
}

/// The definition Voice snapshots, with the new steps and their words.
pub(crate) fn extend(definition: &mut super::skill::Definition) {
    definition.order = with_steps(&definition.order);
    for step in STEPS {
        definition.steps.insert(step, words(step));
    }
    // Approved #8971 lines replace the legacy definition in memory only.
    for (step, first) in [
        (Step::WhereYouSit, SIT_FIRST),
        (Step::WhoYouAre, NAME_FIRST),
        (Step::Touch, TOUCH_FIRST),
    ] {
        if let Some(words) = definition.steps.get_mut(&step) {
            words.first = first.to_owned();
            words.reoffer = first.to_owned();
        }
    }
    if let Some(words) = definition.steps.get_mut(&Step::HowYouSound) {
        words.first = NEAR_FIRST.to_owned();
        words.reoffer = NEAR_FIRST.to_owned();
    }
    definition.words.near_done = NEAR_DONE.to_owned();
    definition.words.sit_done = SIT_DONE.to_owned();
    definition.words.touch_done = Some(TOUCH_DONE.to_owned());
    definition.words.later = Some(LATER.to_owned());
}

// Exact owner-approved lines, #8971, 29 November 07:39 and 08:26.
pub(crate) const SIT_FIRST: &str = "(Say only this, nothing before or after it: \"Hi! I'm your lamp. Let's get to know each other. Step one, Wi-Fi, is already done. It takes about five minutes. Sit where you usually sit, and look at me.\")";
pub(crate) const SIT_DONE: &str =
    "(Say only this, nothing before or after it: \"There you are. I can see you.\")";
pub(crate) const NAME_FIRST: &str =
    "(Say only this, nothing before or after it: \"What should I call you?\")";
pub(crate) const TOUCH_FIRST: &str = "(Say only this, nothing before or after it: \"Pet my head. A tap wakes me up or gets my attention, and a touch while I talk hushes me.\")";
pub(crate) const TOUCH_DONE: &str =
    "(Say only this, nothing before or after it: \"Mmm, that feels nice.\")";
/// Required-face notice; the name is retained for source compatibility.
/// This is not a yes/no invitation and must never arm the legacy face-save tool.
pub(crate) const FACE_ASK: &str = "(Say only this, nothing before or after it: \"I'll learn your face so I know you and keep your memories yours.\")";
pub(crate) const LATER: &str =
    "(Say only this, nothing before or after it: \"We'll do this later.\")";

// The two skill prompts are fixed playback, not generated paraphrases.
pub(crate) const TRY_FIRST: &str = "(Say only this, nothing before or after it: \"Want to see something fun? Say 'Hey Lamp, turn blue.'\")";
pub(crate) const TRY_REMIND: &str = "(Say only this, nothing before or after it: \"Want to see something fun? Say 'Hey Lamp, turn blue.'\")";
pub(crate) const TRY_DONE: &str = "(Say only this, nothing before or after it: \"Ta-da! That's a skill. I can learn lots of them.\")";
const TRY_SKIPPED: &str =
    "(Say only this, nothing before or after it: \"Okay, we'll skip trying a skill for now.\")";
const TRY_LATER: &str = "(Say only this, nothing before or after it: \"Earlier we skipped trying a skill. Let's try it now.\")";

// "Make a skill".
pub(crate) const MAKE_FIRST: &str = "(Say only this, nothing before or after it: \"Now let's make one together. Tell me something you'd like, like 'Hey Lamp, remind me to drink water every 30 minutes.'\")";
pub(crate) const MAKE_IDEAS: &str = MAKE_FIRST;
/// Run 19: after a refusal, only the alternate example is offered.
pub(crate) const MAKE_FALLBACK: &str = "(Say only this, nothing before or after it: \"Let's try another one, like: tell me to stand up every hour.\")";
/// The read-back, the walk's own once the skill is on: `{skill}` is its
/// name and what it does ([`read_back`]).
pub(crate) const MAKE_DONE: &str = "(Say only this, nothing before or after it: \"I made {skill}. You can change it any time in the app.\")";
const MAKE_SKIPPED: &str =
    "(Say only this, nothing before or after it: \"Okay, we'll skip making a skill for now.\")";
const MAKE_LATER: &str = "(Say only this, nothing before or after it: \"Earlier we skipped making a skill. Let's try it now.\")";

/// What the model is told in place of a make's own `next` while the walk
/// leads "make a skill": the walk reads it back itself.
pub(crate) const MAKE_READ_BACK_NEXT: &str =
    "The lamp reads this skill back itself now. Say nothing more.";
/// Every fixed line and note of the new steps, for the language tests.
#[cfg(test)]
pub(crate) const NOTES: [&str; 16] = [
    SIT_FIRST,
    SIT_DONE,
    TOUCH_FIRST,
    TOUCH_DONE,
    FACE_ASK,
    LATER,
    TRY_FIRST,
    TRY_REMIND,
    TRY_DONE,
    TRY_SKIPPED,
    TRY_LATER,
    MAKE_FIRST,
    MAKE_IDEAS,
    MAKE_SKIPPED,
    MAKE_LATER,
    DONE_STORE,
];

fn words(step: Step) -> StepWords {
    let (first, skipped, later) = match step {
        Step::TrySkill => (TRY_FIRST, TRY_SKIPPED, TRY_LATER),
        _ => (MAKE_FIRST, MAKE_SKIPPED, MAKE_LATER),
    };
    StepWords {
        first: first.to_owned(),
        reoffer: first.to_owned(),
        skipped: Some(skipped.to_owned()),
        later_reoffer: Some(later.to_owned()),
        nudge: None,
    }
}

/// The coached asks for a walk step asked again (#8871, the owner: a
/// different short line each time, never the same twice in a row), the
/// walk's own lines. None for a step asked with its own note again (who
/// you are: the model reads the name back; how you sound: its own prompts).
/// A repeated ask uses the approved line. Attempt limits belong to the
/// runner; this helper does not invent new coaching or retry indefinitely.
pub(crate) fn coach(step: Step, _times: u8) -> Option<&'static str> {
    match step {
        Step::WhereYouSit => Some(SIT_FIRST),
        Step::Touch => Some(TOUCH_FIRST),
        Step::TrySkill | Step::MakeSkill => remind(step),
        _ => None,
    }
}

/// The quiet before a step is asked again the `times`th time: 15 s, then
/// 25, 40 and at most 60 s (the owner: never stuck more than ~30 s at
/// first, spaced so Lamp never talks on alone).
pub(crate) fn reask_gap_us(times: u8) -> u64 {
    match times {
        0 | 1 => 15_000_000,
        2 => 25_000_000,
        3 => 40_000_000,
        _ => 60_000_000,
    }
}

/// Why a call try was missed (#8871 phase 2), for its coaching.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Miss {
    /// Said over the lamp's own words.
    Over,
    /// The name not heard.
    Quiet,
    /// The name heard, too weakly: from too far.
    Far,
    /// Anything else.
    Other,
}

impl Miss {
    pub(crate) fn of(why: &lamp_near_call::Rejected) -> Self {
        use lamp_near_call::Rejected;
        match why {
            Rejected::LampSpoke => Self::Over,
            Rejected::NoHearing => Self::Quiet,
            Rejected::Unsure { .. } => Self::Far,
            Rejected::TwoHearings | Rejected::NoLevel => Self::Other,
        }
    }
}

/// Exact approved call lines. One accepted call completes this step;
/// misses have a separate maximum of three, enforced by the runner.
pub(crate) const NEAR_FIRST: &str = "(Say only this, nothing before or after it: \"Whenever you want me, start with 'Hey Lamp'. Give it a try when I stop talking.\")";
pub(crate) const NEAR_DONE: &str = "(Say only this, nothing before or after it: \"That's me! Say 'Hey Lamp' whenever you need me.\")";
pub(crate) const NEAR_RETRY: &str = "(Say only this, nothing before or after it: \"Almost! Say 'Hey Lamp' one more time, a little louder.\")";
pub(crate) const NEAR_FALLBACK: &str = "(Say only this, nothing before or after it: \"No worries. Just say 'Hey Lamp' whenever you need me.\")";

/// Only the bare bounded exercise call counts as practice. Commands after
/// "Hey Lamp", including pause/stop, remain available to their real handler.
pub(crate) fn hey_lamp_first(text: &str) -> bool {
    on() && text.len() <= MAX_COMMAND_BYTES
        && match crate::call_name::robot() {
            Some(robot) => robot.after_call(text).is_some_and(str::is_empty),
            None => plain(text).trim() == "hey lamp",
        }
}

/// The model's note for a turn while the walk waits for its step (#8871
/// phase 2): the setup isn't finished, so its answer to something else
/// ends by bringing the person back. Nothing of which step; none paused,
/// between asks or with the switch off.
pub(crate) const STEER_NOTE: &str = "(Setup isn't finished yet. If they asked about something else, answer it in one short sentence, then gently bring them back to setup in a few words.)";

pub(crate) fn steer_note() -> Option<String> {
    (on() && super::under_way_now() && state().is_some_and(|lines| lines.waits && !lines.paused))
        .then(|| STEER_NOTE.to_owned())
}

/// The runner owns each step's bounded exit policy. A model report can
/// never manufacture required-face completion or replace a fault explanation.
pub(crate) const SKIP_REFUSED: &str = "Keep the setup step incomplete and preserve its explanation. The setup runner decides its exit policy. Never claim a verified face from a skip or model report.";

/// The line a walk step this lamp's body can't do completes with (#8871,
/// the first builder's change 2): setup never waits on missing hardware.
pub(crate) fn not_available_line(step: Step) -> Option<&'static str> {
    match step {
        Step::Touch => Some(TOUCH_NOT_AVAILABLE),
        Step::WhereYouSit => Some(SIT_NOT_AVAILABLE),
        _ => None,
    }
}
pub(crate) const TOUCH_NOT_AVAILABLE: &str = "(Say only this, nothing before or after it: \"My head pads aren't working right now, so we'll skip touch.\")";
pub(crate) const SIT_NOT_AVAILABLE: &str = "(Say only this, nothing before or after it: \"My camera's off, so I'll learn where you sit later.\")";

/// Every coached, not-available and Call Lamp line, for the language
/// tests.
#[cfg(test)]
pub(crate) fn coached_notes() -> Vec<&'static str> {
    vec![
        SIT_FIRST,
        TOUCH_FIRST,
        TRY_REMIND,
        MAKE_FIRST,
        MAKE_FALLBACK,
        TOUCH_NOT_AVAILABLE,
        SIT_NOT_AVAILABLE,
        NEAR_FIRST,
        NEAR_DONE,
        NEAR_RETRY,
        NEAR_FALLBACK,
    ]
}

/// The reminder said once after a quiet ask (#8871: silence for 10 s, the
/// ask again more simply; for "make a skill", other simple ideas).
pub(crate) fn remind(step: Step) -> Option<&'static str> {
    match step {
        Step::TrySkill => Some(TRY_REMIND),
        Step::MakeSkill => Some(MAKE_IDEAS),
        _ => None,
    }
}

/// The light functions whose call from the person's line tries a skill:
/// lamp-actions' (`light_colour`, `light_on`, ...) and the light scenes.
pub(crate) fn is_light_call(name: &str) -> bool {
    name.starts_with("light_")
}

/// The most bytes of a made skill's name and description read back.
const MOST_NAME: usize = 64;
const MOST_DOES: usize = 240;

/// `text` cut to `most` bytes at a character, with no `"` (a fixed line
/// can't hold one) and no line breaks.
fn clean(text: &str, most: usize) -> String {
    let mut result = String::with_capacity(most);
    for c in text.chars() {
        let c = if c == '"' || c.is_control() { ' ' } else { c };
        if result.len() + c.len_utf8() > most {
            break;
        }
        result.push(c);
    }
    result.trim().to_owned()
}

/// The read-back's `{skill}`, one sentence: the name and what it does
/// ("drink water: it reminds you to drink water every 30 minutes" in
/// English; elsewhere "drink water: ...", which no English word joins).
pub(crate) fn read_back(name: &str, does: &str, language: Option<Language>) -> Option<String> {
    let name = clean(&crate::made_skill::spoken_name(name), MOST_NAME);
    let does = clean(does, MOST_DOES);
    let does = does.trim_end_matches(['.', '!', '?']).trim();
    if name.is_empty() {
        return None;
    }
    let skill = match (does.is_empty(), language) {
        (true, _) => name,
        (false, None) => format!("{name}: it {}", crate::made_skill::lowered_first(does)),
        (false, Some(_)) => format!("{name}: {does}"),
    };
    Some(MAKE_DONE.replace("{skill}", &skill))
}

const DONE_OPENING: &str = "(Say only this, nothing before or after it: \"All done! ";
const STORE: &str = "Thanks for your patience. There are lots of skills in the Store, in the app. Now it's your turn: say 'Hey Lamp' and ask me anything. Talk to me often, the more we chat, the better I get to know you. Have fun!";
#[cfg(test)]
const DONE_STORE: &str = "(Say only this, nothing before or after it: \"All done! Thanks for your patience. There are lots of skills in the Store, in the app. Now it's your turn: say 'Hey Lamp' and ask me anything. Talk to me often, the more we chat, the better I get to know you. Have fun!\")";

/// The most characters of a name the done line says (#8871: the name only
/// if it is short to say), one word.
const MOST_NAME_SAID: usize = 10;

/// Whether `name` is short enough for the done line.
pub(super) fn short_name(name: &str) -> bool {
    let name = name.trim();
    !name.is_empty()
        && name.chars().count() <= MOST_NAME_SAID
        && !name.contains(char::is_whitespace)
}

/// The Store sentence in `language`.
fn store_sentence(language: Option<Language>) -> &'static str {
    match language {
        None => STORE,
        Some(Language::Vietnamese) => {
            "Cảm ơn bạn đã kiên nhẫn. Có nhiều kỹ năng trong Store ở trong app. Giờ đến lượt bạn: nói 'Hey Lamp' rồi hỏi mình bất cứ điều gì. Nói chuyện với mình thường xuyên nhé, càng trò chuyện mình càng hiểu bạn hơn. Chúc bạn vui!"
        }
        Some(Language::Japanese) => {
            "お付き合いありがとうございました。アプリのStoreにはたくさんのスキルがあります。今度はあなたの番です。「Hey Lamp」と呼んで何でも聞いてください。たくさん話しかけてくださいね。話すほど、あなたのことがわかってきます。楽しんでください！"
        }
        Some(Language::Chinese) => {
            "谢谢你的耐心。App 的 Store 里有很多技能。现在轮到你了：说“Hey Lamp”，问我任何问题。常和我聊天吧，聊得越多，我就越了解你。玩得开心！"
        }
        Some(Language::Korean) => {
            "기다려 줘서 고마워요. 앱의 Store에는 많은 스킬이 있어요. 이제 당신 차례예요. 'Hey Lamp'라고 말하고 무엇이든 물어보세요. 자주 이야기해 주세요. 대화할수록 당신을 더 잘 알게 돼요. 즐겁게 지내요!"
        }
        Some(Language::French) => {
            "Merci de votre patience. Il y a plein de compétences dans le Store, dans l'app. À vous maintenant : dites « Hey Lamp » et demandez-moi ce que vous voulez. Parlez-moi souvent : plus on discute, mieux je vous connais. Amusez-vous bien !"
        }
        Some(Language::Danish) => {
            "Tak for din tålmodighed. Der er masser af færdigheder i Store, i appen. Nu er det din tur: sig »Hey Lamp«, og spørg mig om hvad som helst. Snak tit med mig, jo mere vi snakker, jo bedre lærer jeg dig at kende. God fornøjelse!"
        }
        Some(Language::Spanish) => {
            "Gracias por tu paciencia. Hay muchas habilidades en la Store, en la app. Ahora te toca a ti: di 'Hey Lamp' y pregúntame lo que quieras. Háblame seguido: mientras más conversemos, mejor te voy a conocer. ¡Que te diviertas!"
        }
    }
}

/// The approved closing, with the confirmed name inserted by
/// `in_language::with_name` before playback.
pub(crate) fn done_line() -> String {
    format!("{DONE_OPENING}{STORE}\")")
}

/// The English done line's rest (`rest`, after "All set! "), said in
/// `language`: none for words no done line says.
pub(super) fn done_rest_in(rest: &str, language: Language) -> Option<String> {
    (rest == STORE).then(|| store_sentence(Some(language)).to_owned())
}

/// "All set!" in `language`, with the name when the walk knows it.
pub(super) fn all_set(language: Language, name: Option<&str>) -> String {
    match (language, name) {
        (Language::Vietnamese, None) => "Xong rồi! ".into(),
        (Language::Vietnamese, Some(name)) => format!("Xong rồi, {name}! "),
        (Language::Japanese, None) => "準備完了です！".into(),
        (Language::Japanese, Some(name)) => format!("{name}さん、準備完了です！"),
        (Language::Chinese, None) => "都好了！".into(),
        (Language::Chinese, Some(name)) => format!("{name}，都好了！"),
        (Language::Korean, None) => "다 됐어요! ".into(),
        (Language::Korean, Some(name)) => format!("{name}님, 다 됐어요! "),
        (Language::French, None) => "C'est prêt ! ".into(),
        (Language::French, Some(name)) => format!("C'est prêt, {name} ! "),
        (Language::Danish, None) => "Så er alt klar! ".into(),
        (Language::Danish, Some(name)) => format!("Så er alt klar, {name}! "),
        (Language::Spanish, None) => "¡Todo listo! ".into(),
        (Language::Spanish, Some(name)) => format!("¡Todo listo, {name}! "),
    }
}

/// A step's name as the person hears it (the owner's, #8871: "Call Lamp"
/// for how you sound; the others as their step).
fn step_name(step: Step, language: Option<Language>) -> &'static str {
    let names: [&str; 6] = match language {
        None => [
            "Where you sit",
            "Who you are",
            "Touch",
            "Call Lamp",
            "Try a skill",
            "Make a skill",
        ],
        Some(Language::Vietnamese) => [
            "Chỗ bạn ngồi",
            "Bạn là ai",
            "Chạm",
            "Gọi Lamp",
            "Thử một kỹ năng",
            "Tạo một kỹ năng",
        ],
        Some(Language::Japanese) => [
            "座る場所",
            "あなたのこと",
            "タッチ",
            "Lampを呼ぶ",
            "スキルを試す",
            "スキルを作る",
        ],
        Some(Language::Chinese) => [
            "你坐的位置",
            "你是谁",
            "触摸",
            "呼叫 Lamp",
            "试一个技能",
            "做一个技能",
        ],
        Some(Language::Korean) => [
            "앉는 자리",
            "당신은 누구",
            "터치",
            "Lamp 부르기",
            "스킬 써 보기",
            "스킬 만들기",
        ],
        Some(Language::French) => [
            "Votre place",
            "Qui vous êtes",
            "Toucher",
            "Appeler Lamp",
            "Essayer une compétence",
            "Créer une compétence",
        ],
        Some(Language::Danish) => [
            "Hvor du sidder",
            "Hvem du er",
            "Berøring",
            "Kald på Lamp",
            "Prøv en færdighed",
            "Lav en færdighed",
        ],
        Some(Language::Spanish) => [
            "Dónde te sientas",
            "Quién eres",
            "Tocar",
            "Llamar a Lamp",
            "Probar una habilidad",
            "Crear una habilidad",
        ],
    };
    match step {
        Step::WhereYouSit => names[0],
        Step::WhoYouAre => names[1],
        Step::Touch => names[2],
        Step::HowYouSound => names[3],
        Step::TrySkill => names[4],
        Step::MakeSkill => names[5],
        // Never in the walk with this switch: the plain id.
        other => other.name(),
    }
}

/// What to do now in a step, one sentence, for the state lines.
fn step_ask(step: Step, language: Option<Language>) -> &'static str {
    let asks: [&str; 6] = match language {
        None => [
            "sit where you usually do and look at me.",
            "tell me what to call you.",
            "pet my head.",
            "say 'Hey Lamp' when I stop talking.",
            "say 'Hey Lamp, turn blue.'",
            "say 'remind me to drink water every 30 minutes'.",
        ],
        Some(Language::Vietnamese) => [
            "ngồi chỗ quen thuộc và nhìn mình.",
            "cho mình biết nên gọi bạn là gì.",
            "vuốt đầu mình.",
            "nói 'Hey Lamp' khi mình nói xong.",
            "nói 'đổi sang màu xanh dương'.",
            "nói 'nhắc tôi uống nước mỗi 30 phút'.",
        ],
        Some(Language::Japanese) => [
            "いつも座る場所に座って、私の方を見てください。",
            "なんとお呼びすればいいか教えてください。",
            "私の頭をなでてください。",
            "私が話し終えたら「Hey Lamp」と言ってください。",
            "「青にして」と言ってください。",
            "「30分ごとに水を飲むよう知らせて」と言ってください。",
        ],
        Some(Language::Chinese) => [
            "坐在你平时坐的地方，看着我。",
            "告诉我该怎么称呼你。",
            "摸摸我的头。",
            "等我说完，说'Hey Lamp'。",
            "说'变成蓝色'。",
            "说'每 30 分钟提醒我喝水'。",
        ],
        Some(Language::Korean) => [
            "평소 앉는 자리에 앉아 저를 바라봐 주세요.",
            "어떻게 불러 드리면 될지 알려 주세요.",
            "제 머리를 쓰다듬어 주세요.",
            "제 말이 끝나면 'Hey Lamp'라고 말해 주세요.",
            "'파란색으로 바꿔 줘'라고 말해 주세요.",
            "'30분마다 물 마시라고 알려 줘'라고 말해 주세요.",
        ],
        Some(Language::French) => [
            "asseyez-vous là où vous vous asseyez d'habitude, et regardez-moi.",
            "dites-moi comment vous appeler.",
            "caressez-moi la tête.",
            "dites « Hey Lamp » quand j'ai fini de parler.",
            "dites « passe au bleu ».",
            "dites « rappelle-moi de boire de l'eau toutes les 30 minutes ».",
        ],
        Some(Language::Danish) => [
            "sæt dig, hvor du plejer at sidde, og kig på mig.",
            "fortæl mig, hvad jeg skal kalde dig.",
            "ae mit hoved.",
            "sig »Hey Lamp«, når jeg er færdig med at tale.",
            "sig »bliv blå«.",
            "sig »mind mig om at drikke vand hver 30. minut«.",
        ],
        Some(Language::Spanish) => [
            "siéntate donde sueles sentarte y mírame.",
            "dime cómo quieres que te llame.",
            "acaríciame la cabeza.",
            "di 'Hey Lamp' cuando termine de hablar.",
            "di 'ponte azul'.",
            "di 'recuérdame tomar agua cada 30 minutos'.",
        ],
    };
    match step {
        Step::WhereYouSit => asks[0],
        Step::WhoYouAre => asks[1],
        Step::Touch => asks[2],
        Step::HowYouSound => asks[3],
        Step::TrySkill => asks[4],
        Step::MakeSkill => asks[5],
        _ => "",
    }
}

/// What a person may ask of where the walk stands (#8871).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    /// "Which step are we on?", "What were we doing?", "Where are we?"
    Which,
    /// "How many more?", "How long?"
    HowMany,
    /// "Is setup done?", "Are we finished?"
    Done,
}

/// The three state lines, the walk's own fixed lines from its real state,
/// said as they are. Sent to the second route's worker with the walk's
/// state (`ProviderInput::WalkUnderWay`'s `state`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateLines {
    #[serde(default)]
    pub step: String,
    #[serde(default)]
    pub step_closed: bool,
    #[serde(default)]
    pub setup_done: bool,
    #[serde(default)]
    pub closed_steps: Vec<String>,
    #[serde(default)]
    pub make_refused: bool,
    pub which: String,
    pub how_many: String,
    pub done: String,
    /// The step is waiting. This status alone never grants speech admission.
    #[serde(default)]
    pub waits: bool,
    /// A configured lamp is idle until a fresh direct setup request is
    /// confirmed. This control state grants neither admission nor a step.
    #[serde(default, skip_serializing_if = "is_false")]
    pub explicit_start_required: bool,
    /// Only the actual name question/correction phase, never face collection.
    #[serde(default, skip_serializing_if = "is_false")]
    pub name_pending: bool,
    /// Existing committed walk identity, not a newly allocated identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub walk_id: Option<u64>,
    /// Delayed skill evidence is valid only within this walk generation.
    #[serde(default)]
    pub evidence_generation: u64,
    /// Time of an attributable whole invitation or interaction. The runner
    /// carries it unchanged on republication; waiting never refreshes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer_opened_unix_ms: Option<u64>,
    /// The person paused the walk by voice (#8871 phase 2): only "carry
    /// on" is the walk's then.
    #[serde(default)]
    pub paused: bool,
    /// The walk's own answers to what the person says to it.
    #[serde(default)]
    pub talk: TalkLines,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// An optional setup-answer grant is at most the existing 20-second product
/// window. It is installed only from a fresh attributable interaction, never
/// from a restored waiting flag. Each accepted token has one local monotonic
/// deadline; pause, expiry or repetition cannot renew the same token.
const ANSWER_WINDOW_MS: u64 = 20_000;

#[derive(Default)]
struct AnswerGrant {
    highest_opened_ms: u64,
    token: Option<(u64, u64)>,
    deadline: Option<std::time::Instant>,
}

impl AnswerGrant {
    fn observe(&mut self, lines: Option<&StateLines>, wall_ms: u64, now: std::time::Instant) {
        let token = lines.filter(|l| l.waits && !l.paused).and_then(|l| {
            Some((
                l.walk_id.filter(|id| *id != 0)?,
                l.answer_opened_unix_ms.filter(|at| *at != 0)?,
            ))
        });
        let Some((walk, opened)) = token else {
            self.token = None;
            self.deadline = None;
            return;
        };
        if self.token == token {
            return;
        }
        self.token = None;
        self.deadline = None;
        // Retain the high-water mark even after clearing/expiry. A backwards
        // wall clock or republication of an old token cannot reopen a grant.
        if opened <= self.highest_opened_ms || opened > wall_ms {
            return;
        }
        self.highest_opened_ms = opened;
        let elapsed = wall_ms - opened;
        if elapsed < ANSWER_WINDOW_MS {
            self.token = Some((walk, opened));
            self.deadline =
                now.checked_add(std::time::Duration::from_millis(ANSWER_WINDOW_MS - elapsed));
        }
    }

    fn permits(&self, lines: &StateLines, now: std::time::Instant) -> bool {
        lines.waits
            && !lines.paused
            && self.token == lines.walk_id.zip(lines.answer_opened_unix_ms)
            && self.deadline.is_some_and(|deadline| now < deadline)
    }
}

fn with_answer_grant<T>(apply: impl FnOnce(&mut AnswerGrant) -> T) -> T {
    #[cfg(test)]
    {
        thread_local! { static GRANT: std::cell::RefCell<AnswerGrant> = std::cell::RefCell::new(AnswerGrant::default()); }
        GRANT.with(|grant| apply(&mut grant.borrow_mut()))
    }
    #[cfg(not(test))]
    {
        static GRANT: std::sync::Mutex<Option<AnswerGrant>> = std::sync::Mutex::new(None);
        let mut grant = GRANT
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        apply(grant.get_or_insert_with(AnswerGrant::default))
    }
}

pub(crate) fn holds_answer(other_voice: bool) -> bool {
    !other_voice
        && on()
        && super::under_way_now()
        && state().is_some_and(|lines| {
            with_answer_grant(|grant| grant.permits(&lines, std::time::Instant::now()))
        })
}

/// The words a model's turn must hold to have asked `step` (the owner, 30
/// Nov: a wrong ask is unacceptable), any one of them, in every language
/// the walk speaks, read lowercased.
fn ask_keys(step: Step) -> &'static [&'static str] {
    match step {
        Step::WhereYouSit => &[
            "sit",
            "seat",
            "look at me",
            "ngồi",
            "nhìn",
            "座",
            "見て",
            "坐",
            "看",
            "앉",
            "봐",
            "assey",
            "regard",
        ],
        Step::WhoYouAre => &[
            "name", "face", "call you", "tên", "mặt", "gọi", "名前", "顔", "呼", "名字", "脸",
            "叫", "이름", "얼굴", "부르", "nom", "visage", "appelle",
        ],
        Step::Touch => &[
            "pet",
            "touch",
            "tap",
            "head",
            "vuốt",
            "chạm",
            "đầu",
            "なで",
            "触",
            "頭",
            "摸",
            "头",
            "碰",
            "쓰다듬",
            "만져",
            "머리",
            "caress",
            "touchez",
            "tête",
        ],
        Step::HowYouSound => &["hey lamp"],
        Step::TrySkill => &[
            "turn blue",
            "blue",
            "colour",
            "color",
            "light",
            "xanh",
            "màu",
            "đèn",
            "青",
            "色",
            "光",
            "蓝",
            "颜色",
            "灯",
            "파란",
            "색",
            "불빛",
            "bleu",
            "couleur",
            "lumière",
        ],
        Step::MakeSkill => &[
            "teach",
            "remind",
            "skill",
            "make",
            "tạo",
            "dạy",
            "nhắc",
            "kỹ năng",
            "教",
            "作",
            "做",
            "リマインド",
            "知らせ",
            "スキル",
            "提醒",
            "技能",
            "알려",
            "가르",
            "만들",
            "스킬",
            "apprenez",
            "créons",
            "rappel",
            "compétence",
        ],
        _ => &[],
    }
}

/// Words that claim setup done, finished or skipped, which only the lamp
/// may say ([`model_turn_misses`]).
const DONE_CLAIMS: [&str; 22] = [
    "all set",
    "setup is done",
    "setup is finished",
    "setup is complete",
    "setup's done",
    "onboarding is done",
    "onboarding is finished",
    "onboarding is complete",
    "we're done with setup",
    "we're all done",
    "skip this step",
    "skipped",
    "let's skip",
    "cài đặt xong",
    "xong rồi",
    "bỏ qua",
    "完了",
    "スキップ",
    "完成",
    "跳过",
    "완료",
    "terminé",
];

/// What a model's turn while `step` waits got wrong (the owner's safety
/// net, 30 Nov), if anything: its words hold none of the step's ask, or
/// claim setup done or skipped, or (`first`, the step's first ask) do not
/// open with its place, "Step n of N". None when the turn is fine.
pub(crate) fn model_turn_misses(
    step: Step,
    words: &str,
    first: Option<(usize, usize)>,
) -> Option<&'static str> {
    let text = words.to_lowercase();
    if DONE_CLAIMS.iter().any(|claim| text.contains(claim)) {
        return Some("claimed setup done or skipped");
    }
    let keys = ask_keys(step);
    let missed = if step == Step::HowYouSound && crate::call_name::robot().is_some() {
        !text.contains(&format!("hey {}", crate::call_name::name().to_lowercase()))
    } else {
        !keys.is_empty() && !keys.iter().any(|key| text.contains(key))
    };
    if missed {
        return Some("missed the ask");
    }
    if let Some((at, of)) = first {
        // The step's own number, parsed: run 11 on lamp-9adf took "Step 6
        // of 7: try a skill" for make a skill's first ask ("skill" one of
        // its keys, and "7" in "of 7").
        match step_number_at(&text) {
            Some((_, _, said)) if said == format!("step {at} of {of}") => {}
            Some(_) => return Some("another step's number"),
            None if text.contains(&at.to_string()) && text.contains(&of.to_string()) => {}
            None => return Some("no step n of N"),
        }
    }
    None
}

fn step_number_at(lower: &str) -> Option<(usize, usize, String)> {
    let mut from = 0;
    while let Some(found) = lower[from..].find("step ") {
        let start = from + found;
        let rest = &lower[start + 5..];
        let at: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if !at.is_empty()
            && let Some(after) = rest[at.len()..].strip_prefix(" of ")
        {
            let of: String = after.chars().take_while(char::is_ascii_digit).collect();
            if !of.is_empty() {
                let end = start + 5 + at.len() + 4 + of.len();
                return Some((start, end, format!("step {at} of {of}")));
            }
        }
        from = start + 5;
    }
    None
}

/// The state lines for `step`, at place `at` of `of` (Wi-Fi counted as the
/// first), in `language`.
pub(crate) fn state_lines(
    step: Step,
    at: usize,
    of: usize,
    language: Option<Language>,
) -> StateLines {
    let name = step_name(step, language);
    let ask = step_ask(step, language);
    let left = of.saturating_sub(at) + 1;
    let which = match language {
        None => format!("Right now, {name}: {ask}"),
        Some(Language::Vietnamese) => format!("Bây giờ là {name}: {ask}"),
        Some(Language::Japanese) => format!("いまは{name}です。{ask}"),
        Some(Language::Chinese) => format!("现在是{name}：{ask}"),
        Some(Language::Korean) => format!("지금은 {name}: {ask}"),
        Some(Language::French) => format!("Pour l'instant, {name} : {ask}"),
        Some(Language::Danish) => format!("Lige nu, {name}: {ask}"),
        Some(Language::Spanish) => format!("Ahora mismo, {name}: {ask}"),
    };
    let how_many = which.clone();
    let done = which.clone();
    let own = |words: String| super::said_as_is(&words).unwrap_or_default();
    StateLines {
        step: step.name().to_owned(),
        step_closed: false,
        setup_done: false,
        closed_steps: Vec::new(),
        make_refused: false,
        which: own(which),
        how_many: own(how_many),
        done: own(done),
        waits: false,
        explicit_start_required: false,
        name_pending: false,
        walk_id: None,
        evidence_generation: 0,
        answer_opened_unix_ms: None,
        paused: false,
        talk: talk_lines(step, left, language),
    }
}

impl StateLines {
    /// Call only for an attributable completed invitation/interaction, not
    /// for a state publication or restored checkpoint. A missing walk ID
    /// deliberately prevents a grant until the runner supplies it.
    pub(crate) fn open_answer_at(&mut self, at_unix_ms: u64) {
        self.answer_opened_unix_ms = Some(at_unix_ms);
    }

    /// The line for `asked`, as a fixed own line.
    pub(crate) fn line(&self, asked: Asked) -> &str {
        match asked {
            Asked::Which => &self.which,
            Asked::HowMany => &self.how_many,
            Asked::Done => &self.done,
        }
    }
}

/// Lowercased words with no punctuation, joined by one space, padded so a
/// phrase matches only whole words.
fn plain(text: &str) -> String {
    let words: Vec<String> = text
        .to_lowercase()
        .replace(['\u{2019}', '`'], "'")
        .split(|c: char| c.is_whitespace() || (c.is_ascii_punctuation() && c != '\''))
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect();
    format!(" {} ", words.join(" "))
}

const MAX_COMMAND_BYTES: usize = 256;

/// Bounded complete utterance with only a few explicit address/politeness
/// wrappers. Content questions that merely contain a control phrase stay chat.
pub(super) fn command_words(text: &str) -> Option<String> {
    if text.len() > MAX_COMMAND_BYTES || text.chars().any(|c| c.is_control() && !c.is_whitespace())
    {
        return None;
    }
    let normalized = plain(crate::call_name::without_call(text));
    let mut text = normalized.trim();
    if crate::call_name::robot().is_none()
        && let Some(rest) = text.strip_prefix("hey lamp ")
    {
        text = rest;
    }
    if let Some(rest) = text.strip_prefix("please ") {
        text = rest;
    }
    if let Some(rest) = text.strip_prefix("wait ") {
        text = rest;
    }
    if let Some(rest) = text.strip_suffix(" please") {
        text = rest;
    }
    (!text.is_empty()).then(|| text.to_owned())
}

/// Exact setup questions only. Ambiguous "is it finished" belongs to the
/// active skill/conversation, not to setup status.
pub(crate) fn state_asked(text: &str) -> Option<Asked> {
    let text = command_words(text)?;
    match text.as_str() {
        "which step"
        | "which step are we on"
        | "what step"
        | "what step are we on"
        | "where are we at"
        | "where are we now"
        | "where were we"
        | "what were we doing"
        | "what are we doing now"
        | "where are we"
        | "what are we doing"
        | "bước mấy"
        | "bước nào" => Some(Asked::Which),
        "how many more"
        | "how many steps"
        | "how many steps are left"
        | "how many left"
        | "còn mấy bước"
        | "còn bao lâu" => Some(Asked::HowMany),
        "is setup done"
        | "is the setup done"
        | "is onboarding done"
        | "is the onboarding done"
        | "is setup finished"
        | "are we done"
        | "are we finished"
        | "xong chưa"
        | "đã xong chưa" => Some(Asked::Done),
        _ => None,
    }
}

/// The state lines as the walk set them last, in this process: the
/// coordinator's, told to the second route's worker with each line.
#[cfg(not(test))]
static STATE: std::sync::Mutex<Option<StateLines>> = std::sync::Mutex::new(None);
#[cfg(test)]
thread_local! {
    static STATE: std::cell::RefCell<Option<StateLines>> = const { std::cell::RefCell::new(None) };
}

pub(crate) fn set_state(lines: Option<StateLines>) {
    crate::tools::walk_runtime::state_changed(lines.as_ref());
    with_answer_grant(|grant| {
        grant.observe(lines.as_ref(), super::unix_ms(), std::time::Instant::now())
    });
    let old = state();
    if old.as_ref().map(|l| {
        (
            l.walk_id,
            l.evidence_generation,
            &l.which,
            l.paused,
            l.name_pending,
        )
    }) != lines.as_ref().map(|l| {
        (
            l.walk_id,
            l.evidence_generation,
            &l.which,
            l.paused,
            l.name_pending,
        )
    }) {
        with_said(|said| *said = Said::default());
    }
    #[cfg(not(test))]
    if let Ok(mut state) = STATE.lock() {
        *state = lines;
    }
    #[cfg(test)]
    STATE.with(|state| *state.borrow_mut() = lines);
}

pub(crate) fn state() -> Option<StateLines> {
    #[cfg(not(test))]
    return STATE.lock().ok()?.clone();
    #[cfg(test)]
    STATE.with(|state| state.borrow().clone())
}

/// The words a person's line `said` is answered with while the walk is
/// under way, when it asks where the walk stands: the walk's own line, said
/// as it is, no chat asked.
pub(crate) fn state_words(said: &str) -> Option<String> {
    if !on() || !super::under_way_now() {
        return None;
    }
    let asked = state_asked(said)?;
    let lines = state()?;
    super::own_words(lines.line(asked)).map(str::to_owned)
}

// What the person may say to the walk itself, answered by the walk's own
// lines in the second route's worker, no chat asked (#8871 phase 2): their
// impatience, "what do I do?", a skip, a pause, carrying on and starting
// over. Each carries the step's ask again, so the walk never loses them.

/// The step's ask as its own sentence, first letter up: "Pet my head."
fn ask_sentence(step: Step, language: Option<Language>) -> String {
    let ask = step_ask(step, language);
    let mut chars = ask.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// The walk's own lines for what the person says to it, from its real
/// state, each with the step's ask: sent with [`StateLines`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TalkLines {
    /// The current approved ask, without old countdown or pleading promises.
    pub pleas: Vec<String>,
    /// "What do I do?": the ask, plainly.
    pub what: String,
    /// A skip asked: "This one's needed. Let's try once more." and the ask.
    pub needed: String,
    /// The one confirm before pausing: "Pause setup for now? Just say yes."
    pub pause_ask: String,
    /// Paused: "Okay, paused. Say 'Hey Lamp, carry on' when you're ready."
    pub paused: String,
    /// Not paused after all: "Great, let's keep going." and the ask.
    pub keep_going: String,
    /// The one confirm before starting over.
    pub over_ask: String,
    /// Starting over: "Okay, let's start from the beginning."
    pub over: String,
    /// Carrying on from a pause: "Great, let's carry on."
    pub carry_on: String,
}

/// [`TalkLines`] for `step`, with `left` steps left (it counted), in
/// `language`.
pub(crate) fn talk_lines(step: Step, left: usize, language: Option<Language>) -> TalkLines {
    let ask = ask_sentence(step, language);
    let _ = left;
    let pleas = vec![ask.clone()];
    let (what, needed, pause_ask, paused, keep_going, over_ask, over, carry_on) = match language {
        None => (
            format!("Right now, just this: {ask}"),
            format!("This one's needed. Let's try once more. {ask}"),
            "Pause setup for now? Just say yes.".to_owned(),
            "Okay, paused. Say 'Hey Lamp, carry on' when you're ready.".to_owned(),
            format!("Great, let's keep going. {ask}"),
            "Start setup over from the beginning? Just say yes.".to_owned(),
            "Okay, let's start from the beginning.".to_owned(),
            "Great, let's carry on.".to_owned(),
        ),
        Some(Language::Vietnamese) => (
            format!("Bây giờ chỉ cần: {ask}"),
            format!("Bước này cần làm. Mình thử lại nhé. {ask}"),
            "Tạm dừng cài đặt nhé? Chỉ cần nói có.".to_owned(),
            "Được, tạm dừng. Khi nào sẵn sàng, nói 'Hey Lamp, tiếp tục' nhé.".to_owned(),
            format!("Tốt quá, mình tiếp nhé. {ask}"),
            "Làm lại cài đặt từ đầu nhé? Chỉ cần nói có.".to_owned(),
            "Được, mình bắt đầu lại từ đầu.".to_owned(),
            "Tốt quá, mình tiếp tục nhé.".to_owned(),
        ),
        Some(Language::Japanese) => (
            format!("いまはこれだけです：{ask}"),
            format!("これは必要なステップです。もう一度やってみましょう。{ask}"),
            "セットアップをいったん止めますか？「はい」と言ってください。".to_owned(),
            "わかりました、止めますね。準備ができたら「Hey Lamp、続けて」と言ってください。"
                .to_owned(),
            format!("よかった、続けましょう。{ask}"),
            "セットアップを最初からやり直しますか？「はい」と言ってください。".to_owned(),
            "わかりました、最初から始めましょう。".to_owned(),
            "よかった、続けましょう。".to_owned(),
        ),
        Some(Language::Chinese) => (
            format!("现在只要：{ask}"),
            format!("这一步是必须的。我们再试一次。{ask}"),
            "先暂停设置吗？说“是”就行。".to_owned(),
            "好的，已暂停。准备好了就说“Hey Lamp，继续”。".to_owned(),
            format!("太好了，我们继续。{ask}"),
            "要从头重新设置吗？说“是”就行。".to_owned(),
            "好的，我们从头开始。".to_owned(),
            "太好了，我们继续吧。".to_owned(),
        ),
        Some(Language::Korean) => (
            format!("지금은 이것만 하면 돼요: {ask}"),
            format!("이 단계는 꼭 필요해요. 한 번 더 해 봐요. {ask}"),
            "설정을 잠시 멈출까요? '네'라고만 하세요.".to_owned(),
            "알겠어요, 멈췄어요. 준비되면 'Hey Lamp, 계속해'라고 하세요.".to_owned(),
            format!("좋아요, 계속해요. {ask}"),
            "설정을 처음부터 다시 할까요? '네'라고만 하세요.".to_owned(),
            "알겠어요, 처음부터 시작해요.".to_owned(),
            "좋아요, 계속해요.".to_owned(),
        ),
        Some(Language::French) => (
            format!("Pour l'instant, juste ceci : {ask}"),
            format!("Celle-ci est nécessaire. Essayons encore une fois. {ask}"),
            "Mettre la configuration en pause ? Dites simplement oui.".to_owned(),
            "D'accord, en pause. Dites « Hey Lamp, on continue » quand vous êtes prêt.".to_owned(),
            format!("Super, on continue. {ask}"),
            "Recommencer la configuration depuis le début ? Dites simplement oui.".to_owned(),
            "D'accord, on recommence depuis le début.".to_owned(),
            "Super, on continue.".to_owned(),
        ),
        Some(Language::Danish) => (
            format!("Lige nu kun det her: {ask}"),
            format!("Det her trin er nødvendigt. Lad os prøve en gang til. {ask}"),
            "Skal vi sætte opsætningen på pause? Sig bare ja.".to_owned(),
            "Okay, sat på pause. Sig »Hey Lamp, fortsæt«, når du er klar.".to_owned(),
            format!("Godt, så fortsætter vi. {ask}"),
            "Skal vi starte opsætningen forfra? Sig bare ja.".to_owned(),
            "Okay, så starter vi forfra.".to_owned(),
            "Godt, så fortsætter vi.".to_owned(),
        ),
        Some(Language::Spanish) => (
            format!("Por ahora, solo esto: {ask}"),
            format!("Este paso es necesario. Intentémoslo una vez más. {ask}"),
            "¿Pausamos la configuración por ahora? Solo di que sí.".to_owned(),
            "Listo, en pausa. Di 'Hey Lamp, sigamos' cuando quieras.".to_owned(),
            format!("Genial, sigamos. {ask}"),
            "¿Empezamos la configuración desde el principio? Solo di que sí.".to_owned(),
            "Listo, empecemos desde el principio.".to_owned(),
            "Genial, sigamos.".to_owned(),
        ),
    };
    let own = |words: String| super::said_as_is(&words).unwrap_or_default();
    TalkLines {
        pleas: pleas.into_iter().map(own).collect(),
        what: own(what),
        needed: own(needed),
        pause_ask: own(pause_ask),
        paused: own(paused),
        keep_going: own(keep_going),
        over_ask: own(over_ask),
        over: own(over),
        carry_on: own(carry_on),
    }
}

/// What a person's line says to the walk itself (#8871 phase 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Talk {
    Impatient,
    What,
    Skip,
    Pause,
    CarryOn,
    StartOver,
}

/// Impatience, the whole line: "How long?" (not "how long the pasta cooks").
const IMPATIENT_ALONE: [&str; 6] = [
    "how long",
    "how much longer",
    "how long is this",
    "how long will this take",
    "how long does this take",
    "is it much longer",
];
const IMPATIENT: [&str; 15] = [
    "taking forever",
    "taking so long",
    "takes forever",
    "takes so long",
    "is this necessary",
    "is this really necessary",
    "do we have to",
    "do i have to",
    "i'm bored",
    "im bored",
    "this is boring",
    "can we skip this",
    "too long",
    "lâu quá",
    "chán quá",
];
const WHAT: [&str; 7] = [
    "what do i do",
    "what should i do",
    "what do you want me to do",
    "what do i need to do",
    "what now",
    "tôi phải làm gì",
    "làm gì bây giờ",
];
/// A skip, the whole line: "skip", "skip it", "next".
const SKIP_ALONE: [&str; 7] = [
    "skip",
    "skip it",
    "skip that",
    "next",
    "next step",
    "bỏ qua",
    "qua bước",
];
const PAUSE: [&str; 13] = [
    "let's pause",
    "lets pause",
    "pause setup",
    "pause the setup",
    "not now",
    "i'm busy",
    "im busy",
    "i'm done",
    "im done",
    "stop setup",
    "stop the setup",
    "let's stop",
    "để sau",
];
const CARRY_ON: [&str; 9] = [
    "carry on",
    "let's continue",
    "lets continue",
    "continue",
    "let's go on",
    "go on",
    "resume",
    "i'm back",
    "tiếp tục",
];
const START_OVER: [&str; 7] = [
    "start over",
    "start again",
    "start from the beginning",
    "from the beginning",
    "restart setup",
    "restart the setup",
    "làm lại từ đầu",
];

/// What `text` says to the walk itself, if anything: a few plain phrases,
/// in English and Vietnamese. Anything else is the model's. "Carry on"
/// counts only while `paused`; a pause only while not.
pub(crate) fn talk_asked(text: &str, paused: bool) -> Option<Talk> {
    let text = command_words(text)?;
    let exact = |phrases: &[&str]| phrases.contains(&text.as_str());
    if exact(&START_OVER)
        || matches!(
            text.as_str(),
            "can we start over" | "redo setup" | "redo the setup" | "redo the whole setup"
        )
    {
        Some(Talk::StartOver)
    } else if paused {
        (exact(&CARRY_ON) || text == "let's carry on").then_some(Talk::CarryOn)
    } else if exact(&PAUSE) || matches!(text.as_str(), "pause" | "stop" | "i'm busy right now") {
        Some(Talk::Pause)
    } else if exact(&SKIP_ALONE) || text == "can we skip this" {
        Some(Talk::Skip)
    } else if exact(&IMPATIENT)
        || exact(&IMPATIENT_ALONE)
        || matches!(
            text.as_str(),
            "this is taking forever"
                | "this is taking so long"
                | "this takes forever"
                | "this takes so long"
        )
    {
        Some(Talk::Impatient)
    } else if exact(&WHAT) {
        Some(Talk::What)
    } else {
        None
    }
}

/// A confirm the walk asked and waits for (pause, start over), in this
/// process, with when it was asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Confirm {
    Pause,
    StartOver,
}

/// How long a confirm waits for its yes.
const CONFIRM_FOR: std::time::Duration = std::time::Duration::from_secs(20);

/// The worker's memory of the walk's talk: the last plea said (never twice
/// in a row) and a confirm waiting.
#[derive(Default)]
struct Said {
    last_plea: Option<usize>,
    confirm: Option<PendingConfirm>,
}

#[derive(Clone, Debug)]
struct PendingConfirm {
    kind: Confirm,
    at: std::time::Instant,
    walk: u64,
    generation: u64,
    which: String,
    explicit_start_required: bool,
}

fn with_said<T>(apply: impl FnOnce(&mut Said) -> T) -> T {
    #[cfg(test)]
    {
        thread_local! {
            static SAID: std::cell::RefCell<Said> = std::cell::RefCell::new(Said::default());
        }
        SAID.with(|said| apply(&mut said.borrow_mut()))
    }
    #[cfg(not(test))]
    {
        static SAID: std::sync::Mutex<Option<Said>> = std::sync::Mutex::new(None);
        let mut said = SAID
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        apply(said.get_or_insert_with(Said::default))
    }
}

/// A privacy authority change revokes the old request's pending confirmation.
/// An ordinary next turn keeps it available for the person's fresh yes.
pub(crate) fn clear_confirmation() {
    with_said(|said| *said = Said::default());
}

/// Explicit complete name declines only. A bare "no" is a correction to
/// the name read-back and must remain with the name handler.
fn name_declined(text: &str) -> bool {
    command_words(text).is_some_and(|text| {
        matches!(
            text.as_str(),
            "skip"
                | "skip it"
                | "skip my name"
                | "skip the name"
                | "later"
                | "no name"
                | "i would rather not say"
                | "i'd rather not say"
                | "i prefer not to say"
                | "i'd prefer not to say"
                | "i don't want to say"
                | "i don't want to give my name"
                | "i don't want to tell you my name"
        )
    })
}

/// The words a person's line `said` is answered with when it talks to the
/// walk itself, with the switch on and the walk under way (#8871 phase
/// 2), and what the runner is told through `post` (a pause, carrying on,
/// starting over). The walk's own lines, said as they are; none for any
/// other line.
pub(crate) fn talk_words(said: &str, post: impl FnOnce(&Value)) -> Option<String> {
    if !on() || said.len() > MAX_COMMAND_BYTES {
        return None;
    }
    let lines = state()?;
    if !super::under_way_now() && !lines.explicit_start_required {
        return None;
    }
    let binding = || {
        let walk_id = lines.walk_id.filter(|id| *id != 0)?;
        (lines.evidence_generation != 0).then_some((walk_id, lines.evidence_generation))
    };
    if lines.explicit_start_required && binding().is_none() {
        return None;
    }
    if !lines.explicit_start_required && lines.name_pending && !lines.paused && name_declined(said)
    {
        let (walk_id, generation) = binding()?;
        with_said(|memory| *memory = Said::default());
        post(&json!({"walk": "name_declined", "walk_id": walk_id,
            "evidence_generation": generation}));
        return Some(String::new());
    }
    let talk = &lines.talk;
    let own = |line: &str| super::own_words(line).map(str::to_owned);
    // A confirm waiting: its yes does it, its no goes on.
    let waiting = with_said(|memory| {
        memory
            .confirm
            .take()
            .filter(|pending| {
                pending.at.elapsed() < CONFIRM_FOR
                    && binding() == Some((pending.walk, pending.generation))
                    && lines.which == pending.which
                    && lines.explicit_start_required == pending.explicit_start_required
                    && (!lines.explicit_start_required || pending.kind == Confirm::StartOver)
            })
            .map(|pending| pending.kind)
    });
    if let Some(confirm) = waiting {
        if crate::services::plain_yes(said) {
            return match confirm {
                Confirm::Pause => {
                    post(&json!({"walk": "pause", "walk_id": lines.walk_id,
                        "evidence_generation": lines.evidence_generation}));
                    own(&talk.paused)
                }
                Confirm::StartOver => {
                    post(
                        &json!({"redo": true, "walk_confirmed": true, "walk_id": lines.walk_id,
                        "evidence_generation": lines.evidence_generation}),
                    );
                    own(&talk.over)
                }
            };
        }
        if crate::services::plain_no(said) {
            if lines.explicit_start_required {
                return Some("Okay.".into());
            }
            return own(&talk.keep_going);
        }
    }
    // A bare yes while paused is not evidence of a new invitation. Explicit
    // carry-on is handled below; the runner owns any attributable offer reply.
    let asked = if lines.explicit_start_required
        && command_words(said).is_some_and(|words| {
            matches!(
                words.as_str(),
                "start setup" | "start the setup" | "begin setup"
            )
        }) {
        Talk::StartOver
    } else {
        talk_asked(said, lines.paused)?
    };
    if lines.explicit_start_required && asked != Talk::StartOver {
        return None;
    }
    match asked {
        Talk::Impatient => {
            let at = with_said(|memory| {
                let count = talk.pleas.len().max(1);
                let next = memory.last_plea.map_or(0, |last| (last + 1) % count);
                memory.last_plea = Some(next);
                next
            });
            talk.pleas.get(at).and_then(|line| own(line))
        }
        Talk::What => own(&talk.what),
        Talk::Skip => own(&talk.needed),
        Talk::Pause => {
            with_said(|memory| {
                memory.confirm = binding().map(|(walk, generation)| PendingConfirm {
                    kind: Confirm::Pause,
                    at: std::time::Instant::now(),
                    walk,
                    generation,
                    which: lines.which.clone(),
                    explicit_start_required: lines.explicit_start_required,
                });
            });
            own(&talk.pause_ask)
        }
        Talk::StartOver => {
            with_said(|memory| {
                memory.confirm = binding().map(|(walk, generation)| PendingConfirm {
                    kind: Confirm::StartOver,
                    at: std::time::Instant::now(),
                    walk,
                    generation,
                    which: lines.which.clone(),
                    explicit_start_required: lines.explicit_start_required,
                });
            });
            own(&talk.over_ask)
        }
        Talk::CarryOn => {
            let (walk_id, generation) = binding()?;
            post(&json!({"walk": "resume", "walk_id": walk_id,
                "evidence_generation": generation}));
            own(&talk.carry_on)
        }
    }
}

/// The one offer to carry on when the person is back in view after a
/// pause (#8871): "Shall we carry on? We were at Touch.", in `language`.
pub(crate) fn carry_on_offer(step: Step, language: Option<Language>) -> String {
    let name = step_name(step, language);
    let line = match language {
        None => format!("Shall we carry on? We were at {name}."),
        Some(Language::Vietnamese) => format!("Mình tiếp tục nhé? Lúc nãy mình đang ở {name}."),
        Some(Language::Japanese) => format!("続けましょうか？{name}のところでした。"),
        Some(Language::Chinese) => format!("我们继续吗？刚才到了{name}。"),
        Some(Language::Korean) => format!("계속할까요? {name}까지 했어요."),
        Some(Language::French) => format!("On continue ? On en était à {name}."),
        Some(Language::Danish) => format!("Skal vi fortsætte? Vi var nået til {name}."),
        Some(Language::Spanish) => format!("¿Seguimos? Íbamos en {name}."),
    };
    format!("(Say only this, nothing before or after it: \"{line}\")")
}

/// [`talk_words`] in the worker's process, posting to the runner's
/// mailbox (`LAMP_ONBOARDING_FILE`).
pub(crate) fn talk_words_posted(said: &str) -> Option<String> {
    talk_words(said, |line| {
        if let Some(file) = super::file_from_environment() {
            let _ = super::post(&file, line);
        }
    })
}

fn progress_snapshot(file: &Path) -> Option<Value> {
    use std::io::Read as _;
    let mut bytes = Vec::with_capacity(16 * 1024 + 1);
    std::fs::File::open(file)
        .ok()?
        .take(16 * 1024 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > 16 * 1024 {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

fn first_pending(progress: &Value) -> Option<Step> {
    let steps = progress["steps"].as_object()?;
    // Ordinary use after the walk, including historical later offers, is not
    // an active exercise and must not write this mailbox.
    WALK.iter()
        .copied()
        .find(|step| !steps.contains_key(step.name()))
}

/// One bounded durable snapshot binds the exercise, walk generation and face.
/// Keeping them together avoids combining two different progress revisions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Exercise {
    pub walk_id: u64,
    pub generation: u64,
    pub face_target: [u8; 32],
    pub step: Step,
}
impl Exercise {
    pub(crate) fn matches_state(&self, state: &StateLines) -> bool {
        !state.paused
            && state.walk_id == Some(self.walk_id)
            && state.evidence_generation == self.generation
    }

    fn accepts(&self, line: &Value) -> bool {
        line["walk_id"].as_u64() == Some(self.walk_id)
            && line["evidence_generation"].as_u64() == Some(self.generation)
            && line["step"] == self.step.name()
            && same_face_target(line, Some(self.face_target))
    }
}

pub(super) fn same_face_target(line: &Value, target: Option<[u8; 32]>) -> bool {
    target.is_some_and(|target| {
        target != [0; 32]
            && serde_json::from_value::<[u8; 32]>(line["face_target"].clone()).ok() == Some(target)
    })
}

pub(crate) fn exercise_now(file: &Path, order: Option<&[Step]>) -> Option<Exercise> {
    if !on() || !super::under_way_now() {
        return None;
    }
    let _ = order?;
    let progress = progress_snapshot(file)?;
    if progress
        .get("walk_v2_paused")
        .is_some_and(|paused| paused != &Value::Bool(false))
    {
        return None;
    }
    let walk_id = progress["walk_id"].as_u64().filter(|id| *id != 0)?;
    let generation = progress["walk_v2_evidence_generation"]
        .as_u64()
        .filter(|generation| *generation != 0)?;
    let face_target =
        serde_json::from_value::<[u8; 32]>(progress["walk_v2_face_target"].clone()).ok()?;
    if face_target == [0; 32] {
        return None;
    }
    let step = first_pending(&progress)?;
    STEPS.contains(&step).then_some(Exercise {
        walk_id,
        generation,
        face_target,
        step,
    })
}

/// Runtime evidence is accepted only for this exact persisted walk generation.
/// The runner repeats these checks when consuming the bounded mailbox.
pub(crate) fn post_evidence(line: &Value) -> std::io::Result<()> {
    let refused = || std::io::Error::other("onboarding evidence is not current");
    if !on() || !super::under_way_now() {
        return Err(refused());
    }
    let state = state()
        .filter(|s| !s.paused && s.evidence_generation != 0)
        .ok_or_else(refused)?;
    let file = super::file_from_environment().ok_or_else(refused)?;
    let exercise = exercise_now(&file, super::installed_order()).ok_or_else(refused)?;
    if !exercise.matches_state(&state) || !exercise.accepts(line) {
        return Err(refused());
    }
    super::post(&file, line)
}
#[cfg(test)]
fn blocked_make(told: &Value) -> bool {
    told.get("error").is_some()
        || told.get("approve_id").is_some()
        || [
            "writes_wait_for_yes",
            "code_waits_for_yes",
            "task_waits_for_yes",
        ]
        .iter()
        .any(|key| told.get(key).is_some_and(|v| v != &Value::Bool(false)))
        || told
            .get("needs_link")
            .is_some_and(|v| !v.as_array().is_some_and(Vec::is_empty))
        || told.get("task").is_some_and(|v| v != &Value::Bool(true))
        || told
            .get("approved")
            .is_some_and(|v| v != &Value::Bool(true))
}

fn made_line(name: &str, does: &str) -> Option<Value> {
    let made = clean(name, MOST_NAME);
    if made.is_empty() {
        return None;
    }
    Some(
        json!({"step": MAKE_SKILL, "outcome": "done", "by": crate::made_skill::MAKE,
        "made": made, "does": clean(does, MOST_DOES)}),
    )
}

/// Immediate success evidence, guarded by the active walk and exact step.
/// Refusal, approval, missing-link and task explanations stay untouched.
/// Delayed results use the caller-held MakeEvidence contract below.
#[cfg(test)]
pub(crate) fn tool_ran(
    file: &Path,
    order: Option<&[Step]>,
    name: &str,
    heard: bool,
    told: &mut Value,
) {
    // The runtime adapter must additionally check the current turn scope at
    // its final boundary. It must call this light path only after confirmed
    // blue success; tool-name presence alone cannot establish the colour.
    if !heard || !on() || !super::under_way_now() {
        return;
    }
    let Some(exercise) = exercise_now(file, order) else {
        return;
    };
    let walk_id = exercise.walk_id;
    let evidence_generation = exercise.generation;
    let leading = Some(exercise.step);
    if is_light_call(name) && leading == Some(Step::TrySkill) {
        if told.get("error").is_some() || told["ok"] != true {
            return;
        }
        let line = json!({"step": TRY_SKILL, "outcome": "done", "by": name, "walk_id":walk_id,"evidence_generation":evidence_generation,"face_target":exercise.face_target});
        if let Err(error) = super::post(file, &line) {
            eprintln!("lamp-voice: onboarding: light evidence not noted: {error}");
        }
        return;
    }
    if name != crate::made_skill::MAKE
        || leading != Some(Step::MakeSkill)
        // Later approval replies need the retained original-make binding.
        || told.get("approved").is_some()
        || blocked_make(told)
        || told["on"] != true
    {
        return;
    }
    let Some(made) = told["made"].as_str() else {
        return;
    };
    let Some(mut line) = made_line(made, told["description"].as_str().unwrap_or_default()) else {
        return;
    };
    line["walk_id"] = json!(walk_id);
    line["evidence_generation"] = json!(evidence_generation);
    line["face_target"] = json!(exercise.face_target);
    match super::post(file, &line) {
        Ok(()) => told["next"] = json!(MAKE_READ_BACK_NEXT),
        Err(error) => eprintln!("lamp-voice: onboarding: make evidence not noted: {error}"),
    }
}

/// Trusted current execution context, supplied by the runtime adapter. These
/// fields are not authentication. `current` includes cancellation, turn scope,
/// person attribution and walk generation checks at the output boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EvidenceContext {
    pub walk_id: u64,
    pub request: u64,
    pub step: Step,
    pub active: bool,
    pub current: bool,
    pub heard: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MakeReply<'a> {
    Original { request: u64 },
    Long { request: u64 },
    Approval { approve_id: &'a str },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MakeUpdate {
    Stale,
    Waiting,
    Ready,
    Duplicate,
}

/// One caller-held make transaction for delayed/code/write approval evidence.
/// No timers, inference, I/O or new runtime caller. The owner must retain this
/// alongside its existing make, fence it on cancel/redo, and acknowledge only
/// after posting its bounded completion evidence successfully. A lost post can
/// retry the same `ready()` value; after acknowledgement no duplicate is emitted.
#[derive(Clone, Debug)]
pub struct MakeEvidence {
    walk_id: u64,
    request: u64,
    made: Option<(String, String)>,
    approval: Option<String>,
    needs_link: bool,
    runnable: bool,
    task_ready: bool,
    waiting_flags: bool,
    failed: bool,
    reported: bool,
    invalidated: bool,
}

impl MakeEvidence {
    pub fn begin(context: EvidenceContext) -> Option<Self> {
        (context.walk_id != 0
            && context.request != 0
            && context.active
            && context.current
            && context.heard
            && context.step == Step::MakeSkill)
            .then_some(Self {
                walk_id: context.walk_id,
                request: context.request,
                made: None,
                approval: None,
                needs_link: false,
                runnable: false,
                task_ready: true,
                waiting_flags: false,
                failed: false,
                reported: false,
                invalidated: false,
            })
    }

    fn current(&self, context: EvidenceContext) -> bool {
        !self.invalidated
            && context.active
            && context.current
            && context.request != 0
            && context.walk_id == self.walk_id
            && context.step == Step::MakeSkill
    }

    pub fn invalidate(&mut self) {
        self.invalidated = true;
    }

    pub fn observe(
        &mut self,
        context: EvidenceContext,
        reply: MakeReply<'_>,
        told: &Value,
    ) -> MakeUpdate {
        // A stale/malformed different-scope reply must not partially mutate
        // the retained candidate or clear an earlier failure fence.
        let mut staged = self.clone();
        let update = staged.observe_inner(context, reply, told);
        if update != MakeUpdate::Stale {
            *self = staged;
        }
        update
    }

    fn observe_inner(
        &mut self,
        context: EvidenceContext,
        reply: MakeReply<'_>,
        told: &Value,
    ) -> MakeUpdate {
        if !self.current(context) {
            return MakeUpdate::Stale;
        }
        if self.reported {
            return MakeUpdate::Duplicate;
        }
        let attributed = match reply {
            MakeReply::Original { request } => {
                request == self.request
                    && context.request == request
                    && context.heard
                    && self.approval.is_none()
            }
            MakeReply::Long { request } => request == self.request && self.approval.is_none(),
            MakeReply::Approval { approve_id } => {
                context.heard
                    && context.request > self.request
                    && self.approval.as_deref() == Some(approve_id)
            }
        };
        if !attributed {
            return MakeUpdate::Stale;
        }
        if told.get("error").is_some()
            || told
                .get("approved")
                .is_some_and(|v| v != &Value::Bool(true))
        {
            self.failed = true;
            return MakeUpdate::Waiting;
        }
        self.failed = false;
        if let Some(name) = told["made"].as_str() {
            if name.is_empty()
                || name.len() > MOST_NAME
                || name.chars().any(char::is_control)
                || self.made.as_ref().is_some_and(|(old, _)| old != name)
            {
                return MakeUpdate::Stale;
            }
            let description = clean(told["description"].as_str().unwrap_or_default(), MOST_DOES);
            if self.made.is_none() {
                self.made = Some((name.to_owned(), description));
            }
        }
        if self.made.is_none() {
            return MakeUpdate::Waiting;
        }
        if told.get("approve_id").is_some() && told["approve_id"].as_str().is_none() {
            self.failed = true;
            return MakeUpdate::Waiting;
        }
        if let Some(id) = told["approve_id"].as_str() {
            if id.is_empty() || id.len() > 256 || id.chars().any(char::is_control) {
                self.runnable = false;
                return MakeUpdate::Waiting;
            }
            self.approval = Some(id.to_owned());
        } else if matches!(reply, MakeReply::Approval { .. }) {
            self.approval = None;
        }
        self.needs_link |= told
            .get("needs_link")
            .is_some_and(|v| !v.as_array().is_some_and(Vec::is_empty));
        let named_on = matches!(reply, MakeReply::Approval { .. })
            && told["on"]
                .as_str()
                .is_some_and(|name| self.made.as_ref().is_some_and(|(made, _)| made == name));
        if told.get("on").is_some() {
            self.runnable = told["on"] == true || named_on;
        }
        if let Some(task) = told.get("task") {
            self.task_ready = *task == Value::Bool(true);
        }
        self.waiting_flags = [
            "writes_wait_for_yes",
            "code_waits_for_yes",
            "task_waits_for_yes",
        ]
        .iter()
        .any(|key| told.get(key).is_some_and(|v| v != &Value::Bool(false)));
        // A matched write/task approval can return only {approved: true}.
        // It confirms the already-enabled package, never invents an enabled
        // state for a code package whose original `on` was false.
        if matches!(reply, MakeReply::Approval { .. })
            && told.get("on").is_none()
            && told["approved"] != true
        {
            self.runnable = false;
        }
        if self.ready(context).is_some() {
            MakeUpdate::Ready
        } else {
            MakeUpdate::Waiting
        }
    }

    /// A link becoming available is separate affirmative evidence from the
    /// existing dependency adapter for this exact make, never inferred from an
    /// approval response omitting `needs_link`. The caller rechecks the package.
    pub fn dependencies_satisfied(&mut self, context: EvidenceContext, request: u64) -> bool {
        if !self.current(context) || request != self.request || self.reported {
            return false;
        }
        self.needs_link = false;
        true
    }

    pub fn ready(&self, context: EvidenceContext) -> Option<Value> {
        if !self.current(context)
            || self.reported
            || !self.runnable
            || self.approval.is_some()
            || self.needs_link
            || !self.task_ready
            || self.waiting_flags
            || self.failed
        {
            return None;
        }
        let (made, does) = self.made.as_ref()?;
        made_line(made, does)
    }

    pub fn acknowledge(&mut self, context: EvidenceContext) -> bool {
        if self.ready(context).is_none() {
            return false;
        }
        self.reported = true;
        true
    }
}

#[cfg(test)]
mod tests;
