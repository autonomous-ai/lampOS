//! The owner's language (#4473 (a), the voice side): English, Vietnamese,
//! Japanese, Chinese, Korean, French, Danish or Spanish, from one line in the file [`FILE_ENVIRONMENT`] names
//! (the product's `/etc/lampOS/setup/language`). A missing file, an empty
//! one, `en` or a value this build does not know (said in the journal)
//! is English, and nothing below changes: the speech-to-text's language, the
//! character, the voice and its model stay as they are today.
//!
//! For `vi`, `ja`, `zh`, `ko`, `fr`, `da` or `es`:
//! - speech to text is told the language (over `stt_language`);
//! - the character's "Always speak English" becomes the chosen language's
//!   ([`instruction`]); the call name stays "Lamp";
//! - ElevenLabs speaks with [`SPEECH_MODEL`], which speaks all seven, in the
//!   language's voice from V1's table ([`Language::voice`]); Korean keeps the
//!   voice's own model, English's, in a voice of its own (Kanna,
//!   [`Language::speech_model`]);
//! - the English-only gates follow it: a cut-in with no English word is no
//!   fragment, a turn heard in another script is asked again (#926) only in
//!   a Latin-script language (Vietnamese, French, Danish, Spanish), and the stop stream listens only
//!   in a language it has words for (Vietnamese, #2939), in that language;
//! - at start, a language other than the last one announced is said once in
//!   its own words ([`announce`]), and recorded in [`SAID_PATH`].
//!
//! Read at every voice start: the processes read it as they start, so a
//! change applies at the voice's next start.
use std::{ffi::OsString, fs, io::Read, path::Path};

/// The absolute path of the language file, and nothing else.
pub const FILE_ENVIRONMENT: &str = "LAMP_LANGUAGE_FILE";

/// The language last announced, one code a line; absent is English.
pub const SAID_PATH: &str = "/var/lib/lampOS/voice/language-said";

/// The ElevenLabs model for Vietnamese, Japanese, Chinese, French, Danish and
/// Spanish
/// (`docs/second-voice.md`, "The owner's language").
pub const SPEECH_MODEL: &str = "eleven_flash_v2_5";

/// The longest file taken: a code and a newline, with room to spare.
const FILE_MOST: u64 = 64;

/// The character's own rule this replaces, in both built-in characters and
/// `deploy/character/lamp.txt`.
use lamp_msgs::persona::ENGLISH_RULE;

/// The words said when the lamp goes back to English.
pub const ENGLISH_CHANGED: &str = "Okay, I'll speak English from now on.";

/// A language other than English.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Vietnamese,
    Japanese,
    Chinese,
    Korean,
    French,
    Danish,
    Spanish,
}

impl Language {
    /// The setting's text: `None` for English (`en`, empty), or why not.
    pub fn parse(text: &str) -> Result<Option<Self>, String> {
        match text.trim() {
            "" | "en" => Ok(None),
            "vi" => Ok(Some(Self::Vietnamese)),
            "ja" => Ok(Some(Self::Japanese)),
            "zh" => Ok(Some(Self::Chinese)),
            "ko" => Ok(Some(Self::Korean)),
            "fr" => Ok(Some(Self::French)),
            "da" => Ok(Some(Self::Danish)),
            "es" => Ok(Some(Self::Spanish)),
            other => Err(format!(
                "the language {:?} is not one this lamp speaks (en, vi, ja, zh, ko, fr, da, es): English",
                other.chars().take(16).collect::<String>()
            )),
        }
    }

    /// The setting's own code.
    pub fn code(self) -> &'static str {
        match self {
            Self::Vietnamese => "vi",
            Self::Japanese => "ja",
            Self::Chinese => "zh",
            Self::Korean => "ko",
            Self::French => "fr",
            Self::Danish => "da",
            Self::Spanish => "es",
        }
    }

    /// Deepgram's `language` for it.
    pub fn stt(self) -> &'static str {
        self.code()
    }

    /// The character's rule, as [`ENGLISH_RULE`] is worded.
    fn rule(self) -> &'static str {
        lamp_msgs::persona::language_rule(self.code())
            .expect("every Voice language has a shared rule")
    }

    /// Its voice, by its name in `net::tts`'s table: V1's first
    /// (`system/domain/device.go`'s `elevenLabsVoicesByLang`) for vi, ja and
    /// zh. V1 had no Korean voice: Kanna is a Korean native speaker's pick
    /// from a listening test (#4473, 30 Oct). V1 had no French voice
    /// either (#8381): French speaks in English's default, Rachel, on
    /// [`SPEECH_MODEL`], which speaks French, until a French speaker's
    /// listening test picks one. V1 had no Danish voice either (#9703): Danish
    /// speaks in the same Rachel on [`SPEECH_MODEL`], which speaks Danish,
    /// until a Danish speaker's listening test picks one. V1 had no Spanish
    /// voice either (#10520): Spanish speaks in the same Rachel on
    /// [`SPEECH_MODEL`], which speaks Spanish, until a Spanish speaker's
    /// listening test picks one.
    pub fn voice(self) -> &'static str {
        match self {
            Self::Vietnamese => "Ngan",
            Self::Japanese => "Shizuka",
            Self::Chinese => "Amy",
            Self::Korean => "Kanna",
            Self::French => "Rachel",
            Self::Danish => "Rachel",
            Self::Spanish => "Rachel",
        }
    }

    /// The ElevenLabs model it is spoken with: [`SPEECH_MODEL`], or `None`
    /// to keep the voice's own, English's (the product's
    /// `eleven_v4_turbo`), with the speech tags English gets. Korean keeps
    /// it: [`SPEECH_MODEL`] drops the pitch at the end of a Korean sentence,
    /// and v4 ends it naturally (the same listening test).
    pub fn speech_model(self) -> Option<&'static str> {
        (self != Self::Korean).then_some(SPEECH_MODEL)
    }

    /// Whether the stop stream has words for it: #2939's Vietnamese
    /// backchannels. Without them it is not listened to.
    pub fn has_stop_words(self) -> bool {
        self == Self::Vietnamese
    }

    /// Whether it is written in the Latin script, as English is: #926's
    /// check for a turn heard in another script still holds for it.
    pub fn latin_script(self) -> bool {
        matches!(
            self,
            Self::Vietnamese | Self::French | Self::Danish | Self::Spanish
        )
    }

    /// Said once when the lamp starts speaking it.
    pub fn changed(self) -> &'static str {
        match self {
            Self::Vietnamese => "Từ giờ mình sẽ nói tiếng Việt nhé.",
            Self::Japanese => "これからは日本語で話しますね。",
            Self::Chinese => "好的，从现在开始我说中文。",
            Self::Korean => "이제부터 한국어로 말할게요.",
            Self::French => "D'accord, je parlerai français à partir de maintenant.",
            Self::Danish => "Okay, fra nu af taler jeg dansk.",
            Self::Spanish => "Listo, desde ahora te hablo en español.",
        }
    }
}

/// The product's failure notices' English words (`docs/failure-notices.md`,
/// "The product's recordings"): the keys of [`FIXED_LINES`] for the lines
/// the notices release holds. An English lamp plays the release's files,
/// never these.
pub const PROVIDER_UNAVAILABLE: &str =
    "Sorry, I can't reach the internet right now. I'll be back soon.";
pub const BACK_ONLINE: &str = "I'm back online.";
pub const VOICE_SERVICE_UNREACHABLE: &str =
    "Sorry, I'm having trouble thinking right now. Give me a moment.";
pub const WIFI_LOST: &str = "I can't reach any Wi-Fi. If you changed your Wi-Fi's name or password, push a paperclip into the hole marked reset on the back of my base and hold it for five seconds. That erases me and starts setup again.";
pub const WIFI_RECOVERING: &str = "I can't reach my Wi-Fi, so I've opened setup. I'll keep trying it, or set my Wi-Fi again in the app.";

pub const SIGNED_OUT: &str = "I've been signed out. Please set me up again in the app.";
/// The failed turn's line (`turn_lost`, #4883): the key of its words in the
/// owner's language. The release has no English file for it, so an English
/// lamp still plays the sigh (`docs/failure-notices.md`).
pub const TURN_LOST: &str = "Sorry, I couldn't answer that. Could you ask me again?";

/// The prepare-unplug skill's `[unplug]` lines (`skills/prepare-unplug`,
/// lamp-skills' `UnplugLines::built_in`): sent as exact words (#5777), so
/// kept here to be said in the owner's language (#5777's P3).
pub const UNPLUG_READY: &str = "My arm is folded. You can unplug me now.";
pub const UNPLUG_FAILED: &str =
    "I could not confirm a safe folded position. Please do not unplug yet.";
pub const UNPLUG_STAY: &str = "Okay, I'll stay.";
pub const UNPLUG_TIMEOUT: &str = "I'm still plugged in, so I'm getting back up.";
pub const UNPLUG_CHECK: &str = "I can't get up by myself; I need to be checked.";
pub const UNPLUG_NOT_OFF: &str =
    "I couldn't turn myself off just now, so please don't unplug me yet.";
pub const UNPLUG_ASK_OFF: &str =
    "My arm is folded. Shall I turn myself off now? Say yes, and I will.";
pub const UNPLUG_UPDATING: &str = "I'm in the middle of an update, so I can't turn myself off yet. I'll get back up; ask me again once it's done.";

/// What the lamp says when the owner's Update now (#7517) finds someone
/// talking with it: once, before the switch restarts it.
pub const UPDATING_NOW: &str = "I'm updating now. I'll be back in a minute.";

/// [`UPDATING_NOW`] in Vietnamese, Japanese, Chinese, Korean, French, Danish and Spanish. Kept out of
/// [`FIXED_LINES`]: it is said through the model's route as written, never
/// from the speech cache.
const UPDATING_NOW_WORDS: [&str; 7] = [
    "Mình cập nhật phần mềm nhé, một phút nữa mình quay lại.",
    "今からソフトウェアを更新します。1分ほどで戻ります。",
    "我现在要更新软件，一分钟后回来。",
    "지금 소프트웨어를 업데이트할게요. 1분 뒤에 돌아올게요.",
    "Je fais une mise à jour. Je reviens dans une minute.",
    "Jeg opdaterer nu. Jeg er tilbage om et minut.",
    "Me estoy actualizando. Vuelvo en un minuto.",
];

/// [`UPDATING_NOW`] in `language`, English for none.
pub fn updating_now(language: Option<Language>) -> &'static str {
    language.map_or(UPDATING_NOW, |language| {
        UPDATING_NOW_WORDS[language.column()]
    })
}

/// What the lamp says once its owner's Auto update (#8769) has switched it,
/// by day, from the new build's voice: once, unasked.
pub const UPDATE_DONE: &str = "I'm back. The update is done.";

/// [`UPDATE_DONE`] in the languages of [`UPDATING_NOW_WORDS`], said the same way.
const UPDATE_DONE_WORDS: [&str; 7] = [
    "Mình quay lại rồi, cập nhật xong rồi nhé.",
    "戻りました。更新が終わりました。",
    "我回来了，更新完成了。",
    "다시 왔어요. 업데이트가 끝났어요.",
    "Je suis de retour. La mise à jour est terminée.",
    "Jeg er tilbage. Opdateringen er færdig.",
    "Ya volví. La actualización terminó.",
];

/// [`UPDATE_DONE`] in `language`, English for none.
pub fn update_done(language: Option<Language>) -> &'static str {
    language.map_or(UPDATE_DONE, |language| UPDATE_DONE_WORDS[language.column()])
}

/// A due timer's line when it rings with no link (`LAMP_OFFLINE_RINGS`,
/// #8632): the usage limit's words (`second_provider::LIMIT_TIMER_DONE`).
pub const RING_TIMER_DONE: &str = "Your timer is done.";
/// [`RING_TIMER_DONE`] for a reminder (`second_provider::LIMIT_REMINDER_DUE`).
pub const RING_REMINDER_DUE: &str = "You have a reminder.";

/// [`RING_TIMER_DONE`] and [`RING_REMINDER_DUE`] in Vietnamese, Japanese,
/// Chinese, Korean, French, Danish and Spanish. Kept out of [`FIXED_LINES`], so a lamp with
/// the switch off warms and says exactly what it did.
const RING_WORDS: [[&str; 7]; 2] = [
    [
        "Hẹn giờ của bạn đã xong rồi.",
        "タイマーが終わりました。",
        "你的计时到了。",
        "타이머가 끝났어요.",
        "Votre minuteur est terminé.",
        "Din timer er færdig.",
        "Tu temporizador terminó.",
    ],
    [
        "Bạn có một lời nhắc.",
        "リマインダーがあります。",
        "你有一个提醒。",
        "알림이 하나 있어요.",
        "Vous avez un rappel.",
        "Du har en påmindelse.",
        "Tienes un recordatorio.",
    ],
];

/// The line a timer (`timer`) or a reminder rings with offline, in
/// `language`; English for none.
pub fn ring_words(language: Option<Language>, timer: bool) -> &'static str {
    let row = usize::from(!timer);
    match language {
        None if timer => RING_TIMER_DONE,
        None => RING_REMINDER_DUE,
        Some(language) => RING_WORDS[row][language.column()],
    }
}

/// Short cues for a validated due item when no chat model phrases it.
pub(crate) fn reminder_cue(language: Option<Language>, again: bool) -> &'static str {
    let (english, localized) = if again {
        (
            "Again.",
            [
                "Mình nhắc lại nhé.",
                "もう一度。",
                "再提醒一次。",
                "다시 알려드릴게요.",
                "Je répète.",
                "Jeg gentager.",
                "Repito.",
            ],
        )
    } else {
        (
            "From earlier.",
            [
                "Lời nhắc từ trước.",
                "先ほどのリマインダーです。",
                "这是之前的提醒。",
                "이전 알림이에요.",
                "Un rappel de tout à l’heure.",
                "En påmindelse fra tidligere.",
                "Un recordatorio de antes.",
            ],
        )
    };
    language.map_or(english, |l| localized[l.column()])
}

/// The lamp's fixed lines (#4473 (c)), by their English words, in
/// Vietnamese, Japanese, Chinese, Korean, French, Danish and Spanish, in that order: said from the
/// speech cache in the owner's language, English where a line is not kept.
const FIXED_LINES: &[(&str, [&str; 7])] = &[
    (
        lamp_msgs::GOING_TO_SLEEP,
        [
            "Mình đi ngủ đây. Khi đèn chuyển sang màu xanh lá thì rút điện cho mình nhé.",
            "おやすみなさい。ライトが緑になったら、プラグを抜いてね。",
            "我要睡觉了。等灯变绿了，就可以拔掉电源了。",
            "이제 잘게요. 불이 초록색으로 바뀌면 플러그를 뽑아 주세요.",
            "Je vais dormir. Débranchez-moi quand ma lumière deviendra verte.",
            "Nu sover jeg. Tag stikket ud, når mit lys bliver grønt.",
            "Me voy a dormir. Desenchúfame cuando mi luz se ponga verde.",
        ],
    ),
    (
        lamp_msgs::SLEEP_LINE,
        [
            "Mình ngủ đây. Chạm vào đầu mình để đánh thức nhé.",
            "おやすみ。頭をタップしたら起きるよ。",
            "我去睡了。拍拍我的头就能叫醒我。",
            "잘게요. 제 머리를 한 번 톡 두드리면 깨어날게요.",
            "Je vais dormir. Touchez ma tête pour me réveiller.",
            "Nu sover jeg. Rør ved mit hoved for at vække mig.",
            "Me voy a dormir. Tócame la cabeza para despertarme.",
        ],
    ),
    (
        lamp_msgs::RESET_STARTING,
        [
            "Bắt đầu khôi phục cài đặt gốc.",
            "初期化を始めます。",
            "开始恢复出厂设置。",
            "공장 초기화를 시작합니다.",
            "Réinitialisation aux paramètres d'usine.",
            "Fabriksnulstillingen starter.",
            "Empieza el restablecimiento de fábrica.",
        ],
    ),
    (
        lamp_msgs::SETUP_OPENED,
        [
            "Mình đã mở chế độ cài đặt. Bạn cài lại Wi-Fi cho mình trong ứng dụng nhé.",
            "セットアップを開いたよ。アプリでWi-Fiを設定し直してね。",
            "我已经打开设置了。请在应用里重新设置我的 Wi-Fi。",
            "설정을 열었어요. 앱에서 제 Wi-Fi를 다시 설정해 주세요.",
            "La configuration est ouverte. Reconfigurez mon Wi-Fi dans l'application.",
            "Opsætningen er åben. Indstil mit Wi-Fi igen i appen.",
            "Abrí la configuración. Vuelve a configurar mi Wi-Fi en la app.",
        ],
    ),
    (
        PROVIDER_UNAVAILABLE,
        [
            "Xin lỗi, giờ mình không kết nối được internet. Mình sẽ quay lại sớm thôi.",
            "ごめんね、今インターネットにつながらないんだ。すぐ戻るね。",
            "抱歉，我现在连不上网。很快就回来。",
            "미안해요, 지금 인터넷에 연결할 수 없어요. 곧 돌아올게요.",
            "Désolée, je n'arrive pas à me connecter à Internet pour le moment. Je reviens vite.",
            "Undskyld, jeg kan ikke komme på internettet lige nu. Jeg er snart tilbage.",
            "Perdón, ahora no puedo conectarme a internet. Vuelvo pronto.",
        ],
    ),
    (
        BACK_ONLINE,
        [
            "Mình kết nối lại rồi nhé.",
            "またつながったよ。",
            "我又连上网了。",
            "다시 연결됐어요.",
            "Je suis de nouveau connectée.",
            "Jeg er online igen.",
            "Ya estoy en línea otra vez.",
        ],
    ),
    (
        VOICE_SERVICE_UNREACHABLE,
        [
            "Xin lỗi, mình đang hơi chậm một chút. Đợi mình một chút nhé.",
            "ごめんね、今うまく考えられないんだ。ちょっと待ってね。",
            "抱歉，我现在脑子有点转不过来。稍等我一下。",
            "미안해요, 지금은 생각을 할 수가 없어요. 잠깐만 기다려 주세요.",
            "Désolée, j'ai du mal à réfléchir en ce moment. Laissez-moi un instant.",
            "Undskyld, jeg har svært ved at tænke lige nu. Giv mig et øjeblik.",
            "Perdón, me está costando pensar ahora mismo. Dame un momento.",
        ],
    ),
    (
        TURN_LOST,
        [
            "Xin lỗi, mình vừa gặp trục trặc khi trả lời. Bạn hỏi lại mình nhé.",
            "ごめんね、答えようとしたら問題が起きちゃった。もう一度聞いてくれる？",
            "抱歉，刚才回答的时候出了点问题。你能再问我一次吗？",
            "미안해요, 방금 질문에 답하려는데 문제가 생겼어요. 다시 한 번 물어봐 주세요.",
            "Désolée, je n'ai pas pu répondre. Vous pouvez me redemander ?",
            "Undskyld, det kunne jeg ikke svare på. Vil du spørge mig igen?",
            "Perdón, no pude responder eso. ¿Me lo preguntas otra vez?",
        ],
    ),
    (
        WIFI_LOST,
        [
            "Mình không kết nối được Wi-Fi nào cả. Nếu bạn đã đổi tên hoặc mật khẩu Wi-Fi, hãy dùng kẹp giấy ấn vào lỗ có chữ reset ở mặt sau đế đèn và giữ năm giây. Mình sẽ được đưa về cài đặt ban đầu để bạn cài lại từ đầu.",
            "Wi-Fiにつながらないよ。Wi-Fiの名前かパスワードを変えたなら、台座の裏にある「reset」の穴にクリップを差し込んで、5秒間押し続けてね。データが消えて、最初から設定し直せるよ。",
            "我连不上任何Wi-Fi。如果你改了Wi-Fi的名称或密码，请用回形针按住我底座背面标着reset的小孔五秒钟。这样会清除我的数据，重新开始设置。",
            "와이파이에 연결할 수 없어요. 와이파이 이름이나 비밀번호를 바꿨다면, 받침대 뒷면에 '리셋'이라고 적힌 구멍을 클립으로 5초 동안 누르고 계세요. 그러면 제가 초기화되고 설정이 처음부터 다시 시작돼요.",
            "Je ne trouve aucun Wi-Fi. Si vous avez changé le nom ou le mot de passe de votre Wi-Fi, enfoncez un trombone dans le trou marqué reset, à l'arrière de mon socle, et maintenez-le cinq secondes. Cela m'efface et relance la configuration.",
            "Jeg kan ikke finde noget Wi-Fi. Hvis du har skiftet navn eller adgangskode på dit Wi-Fi, så stik en papirclips ind i hullet mærket reset bag på min fod, og hold den inde i fem sekunder. Så bliver jeg slettet, og opsætningen starter forfra.",
            "No encuentro ninguna red Wi-Fi. Si cambiaste el nombre o la contraseña de tu Wi-Fi, mete un clip en el orificio que dice reset, en la parte de atrás de mi base, y mantenlo presionado cinco segundos. Eso me borra y la configuración empieza de nuevo.",
        ],
    ),
    (
        WIFI_RECOVERING,
        [
            "Mình không kết nối được Wi-Fi nên đã mở chế độ cài đặt. Mình sẽ tự thử lại, hoặc bạn cài lại Wi-Fi cho mình trong ứng dụng nhé.",
            "Wi-Fiにつながらないから、設定モードにしたよ。自分でもつなぎ直してみるけど、アプリでWi-Fiをもう一度設定してもいいよ。",
            "我连不上Wi-Fi，已经打开了设置。我会自己继续尝试，你也可以在App里重新帮我设置Wi-Fi。",
            "와이파이에 연결할 수 없어서 설정 모드를 열었어요. 계속 다시 연결해 볼게요. 앱에서 와이파이를 다시 설정해 주셔도 돼요.",
            "Je n'arrive pas à joindre mon Wi-Fi, alors j'ai ouvert la configuration. Je vais continuer d'essayer, ou reconfigurez mon Wi-Fi dans l'application.",
            "Jeg kan ikke nå mit Wi-Fi, så jeg har åbnet opsætningen. Jeg bliver ved med at prøve, eller du kan indstille mit Wi-Fi igen i appen.",
            "No puedo conectarme a mi Wi-Fi, así que abrí la configuración. Voy a seguir intentando, o puedes volver a configurar mi Wi-Fi en la app.",
        ],
    ),
    (
        SIGNED_OUT,
        [
            "Mình đã bị đăng xuất. Bạn cài đặt lại cho mình trong ứng dụng nhé.",
            "サインアウトされちゃった。アプリでもう一度設定してね。",
            "我已经退出登录了。请在App里重新帮我设置。",
            "로그아웃됐어요. 앱에서 다시 설정해 주세요.",
            "J'ai été déconnectée. Configurez-moi à nouveau dans l'application, s'il vous plaît.",
            "Jeg er blevet logget ud. Sæt mig op igen i appen.",
            "Se cerró mi sesión. Configúrame de nuevo en la app, por favor.",
        ],
    ),
    // The second route's own words before a look and a search (Thirteen's
    // P2 on #4707): never English in a turn in the owner's language.
    (
        crate::second_provider::LOOKING,
        [
            "Để mình xem nào.",
            "ちょっと見てみるね。",
            "我看一下。",
            "잠깐 볼게요.",
            "Je regarde.",
            "Lad mig kigge.",
            "Déjame ver.",
        ],
    ),
    (
        crate::second_provider::CHECKING,
        [
            "Để mình kiểm tra nhé.",
            "ちょっと調べてみるね。",
            "我查一下。",
            "잠깐 확인해 볼게요.",
            "Je vérifie.",
            "Lad mig tjekke.",
            "Déjame revisar.",
        ],
    ),
    // The other line said over a slow recall, desk time or reminder list
    // (`LAMP_RECALL_CHECKING_LINE`, #9784).
    (
        crate::second_provider::THINKING,
        [
            "Để mình nghĩ xem.",
            "ちょっと考えてみるね。",
            "我想一想。",
            "잠깐 생각해 볼게요.",
            "Laissez-moi réfléchir.",
            "Lad mig tænke.",
            "Déjame pensar.",
        ],
    ),
    // Its down lines (always on) and a look that never began
    // (`LAMP_SECOND_LOOK`, on in the product): said in the owner's
    // language too, never English to an owner who chose another (#4473).
    (
        crate::second_provider::DOWN_LINE,
        [
            "Xin lỗi, giờ mình đang nghĩ hơi chậm. Lát nữa hỏi lại mình nhé.",
            "ごめんね、今ちょっと考えるのが遅くなってるんだ。少ししたらもう一度聞いてね。",
            "抱歉，我现在反应有点慢。过一会儿再问我吧。",
            "미안해요. 지금 대답이 좀 늦어지네요. 잠시 후 다시 물어봐 주세요.",
            "Désolée, je réfléchis lentement en ce moment. Redemandez-moi dans un instant.",
            "Undskyld, jeg tænker langsomt lige nu. Spørg mig igen om lidt.",
            "Perdón, ahora estoy pensando lento. Pregúntame otra vez en un ratito.",
        ],
    ),
    (
        crate::second_provider::DOWN_LINE_AGAIN,
        [
            "Vẫn còn chậm, xin lỗi nhé.",
            "まだ遅いんだ、ごめんね。",
            "还是有点慢，抱歉。",
            "아직도 대답이 늦네요. 미안해요.",
            "Toujours lente, désolée.",
            "Stadig langsom, undskyld.",
            "Todavía voy lento, perdón.",
        ],
    ),
    (
        crate::second_provider::DOWN_LINE_CANNOT,
        [
            "Xin lỗi, giờ mình chưa trả lời được.",
            "ごめんね、今は答えられないんだ。",
            "抱歉，我现在没法回答。",
            "미안해요, 지금은 대답할 수 없어요.",
            "Désolée, je ne peux pas répondre pour le moment.",
            "Undskyld, jeg kan ikke svare lige nu.",
            "Perdón, ahora no puedo responder.",
        ],
    ),
    (
        crate::second_provider::DOWN_LINE_LIMIT,
        [
            "Mình hết hạn mức rồi.",
            "利用上限に達しちゃった。",
            "我的额度用完了。",
            "사용 한도를 다 썼어요.",
            "J'ai atteint ma limite d'utilisation.",
            "Jeg har nået min forbrugsgrænse.",
            "Llegué a mi límite de uso.",
        ],
    ),
    (
        crate::second_provider::COULD_NOT_LOOK,
        [
            "Mình không nhìn rõ được.",
            "よく見えなかったよ。",
            "我没看清楚。",
            "잘 안 보였어요.",
            "Je n'ai pas bien vu.",
            "Jeg kunne ikke se det ordentligt.",
            "No pude verlo bien.",
        ],
    ),
    // A picture round still on its way (`LAMP_LOOK_WAITS_LONGER`).
    (
        crate::second_provider::STILL_LOOKING,
        [
            "Mình vẫn đang nhìn.",
            "まだ見てるよ。",
            "还在看。",
            "아직 보고 있어요.",
            "Je regarde toujours.",
            "Jeg kigger stadig.",
            "Todavía estoy mirando.",
        ],
    ),
    // Its answer to a decline said over it that dropped a make (#7912).
    (
        crate::make_skill_local::WONT_MAKE_LINE,
        [
            "Được rồi, mình sẽ không tạo nó nữa.",
            "わかった、作るのはやめるね。",
            "好的，我不做了。",
            "알겠어요. 만들지 않을게요.",
            "D'accord, je ne le ferai pas.",
            "Okay, så laver jeg den ikke.",
            "Está bien, no la voy a hacer.",
        ],
    ),
    // Its answer to a stop said over it (`LAMP_SPOKEN_STOP_ENDS`, on).
    (
        crate::spoken_stop::LINE,
        [
            "Được rồi, mình dừng ở đây nhé.",
            "わかった、ここでやめるね。",
            "好的，我就说到这儿。",
            "알겠어요. 그만할게요.",
            "D'accord, je m'arrête là.",
            "Okay, jeg stopper her.",
            "Está bien, lo dejo aquí.",
        ],
    ),
    // Its question when a cut-in ended its answer with no words
    // (`LAMP_CUT_IN_WORDLESS_ASKS`, on in the product): a polite opener,
    // then the question.
    (
        crate::cut_in_wordless::LINE,
        [
            "Ừm, xin lỗi, có ai vừa nói gì không?",
            "あの、すみません、誰か何か言いましたか？",
            "嗯，不好意思，刚才有人说话吗？",
            "음, 실례지만 누가 뭐라고 했어요?",
            "Euh, pardon, quelqu'un a dit quelque chose ?",
            "Øh, undskyld, sagde nogen noget?",
            "Eh, perdón, ¿alguien dijo algo?",
        ],
    ),
    // Before the rest of an answer a wordless cut ended, picked up again in a
    // busy room (`LAMP_CUT_IN_WORDLESS_RESUMES`, on in the product, #7413).
    (
        crate::cut_in_wordless::BRIDGE,
        [
            "Dù sao thì,",
            "それでね、",
            "总之，",
            "아무튼,",
            "Bref,",
            "Nå, men",
            "En fin,",
        ],
    ),
    // The same, when it was cut again within the minute.
    (
        crate::cut_in_wordless::AGAIN,
        [
            "Ôi, lại bị ngắt rồi. Dù sao thì,",
            "おっと、また途切れちゃった。それでね、",
            "哎呀，又被打断了。总之，",
            "앗, 또 끊겼네요. 아무튼,",
            "Oups, encore coupée. Bref,",
            "Ups, afbrudt igen. Nå, men",
            "Uy, me interrumpieron otra vez. En fin,",
        ],
    ),
    // A third wordless cut within the minute: why it stops, and how to go on.
    (
        crate::cut_in_wordless::PAUSE,
        [
            "Ở đây hơi ồn, nên mình tạm dừng nhé. Khi nào muốn nghe tiếp thì cứ gọi 'Lamp' nhé.",
            "ここは少しにぎやかだから、いったん止めるね。続きを聞きたいときは「Lamp」って呼んでね。",
            "这里有点吵，我先停一下。想听下去的时候，叫一声“Lamp”就行。",
            "여기가 좀 시끄러워서 잠깐 멈출게요. 계속 듣고 싶으면 'Lamp'라고 불러 주세요.",
            "C'est un peu bruyant ici, alors je fais une pause. Dites simplement « Lamp » quand vous voulez que je continue.",
            "Her er lidt larmende, så jeg holder en pause. Sig bare »Lamp«, når du vil have mig til at fortsætte.",
            "Hay un poco de ruido aquí, así que voy a hacer una pausa. Solo di “Lamp” cuando quieras que siga.",
        ],
    ),
    // What it says when a line by name gets no words twice
    // (`LAMP_NO_WORDS_AGAIN`, off in the product; Tests' P3 on #4723).
    (
        crate::second_provider::NO_WORDS_LINE,
        [
            "Xin lỗi, mình bị mất lời rồi. Bạn hỏi lại mình được không?",
            "ごめんね、言葉が出てこなかった。もう一度聞いてくれる？",
            "抱歉，我刚才一下子说不出话了。你能再问我一次吗？",
            "미안해요, 하려던 말을 놓쳤어요. 다시 한 번 물어봐 주세요.",
            "Désolée, les mots m'ont échappé. Vous pouvez me redemander ?",
            "Undskyld, ordene forsvandt for mig. Vil du spørge mig igen?",
            "Perdón, se me escaparon las palabras. ¿Me lo preguntas otra vez?",
        ],
    ),
    // What it says when the round asked past the round cap, with no
    // function, has no words either (#5826).
    (
        crate::second_provider::UNFINISHED_LINE,
        [
            "Xin lỗi, mình chưa làm xong việc đó. Bạn hỏi lại mình được không?",
            "ごめんね、最後までできなかった。もう一度聞いてくれる？",
            "抱歉，我没能完成。你能再问我一次吗？",
            "미안해요, 끝까지 하지 못했어요. 다시 한 번 물어봐 주세요.",
            "Désolée, je n'ai pas pu aller jusqu'au bout. Vous pouvez me redemander ?",
            "Undskyld, jeg nåede ikke at gøre det færdigt. Vil du spørge mig igen?",
            "Perdón, no alcancé a terminarlo. ¿Me lo preguntas otra vez?",
        ],
    ),
    (
        crate::second_provider::CALL_ACK,
        [
            "Mình đây.",
            "ここにいるよ。",
            "我在。",
            "여기 있어요.",
            "Je suis là.",
            "Jeg er her.",
            "Aquí estoy.",
        ],
    ),
    (
        "Sorry, could you say that again?",
        [
            "Xin lỗi, bạn nói lại được không?",
            "ごめんね、もう一度言ってくれる？",
            "抱歉，你能再说一遍吗？",
            "미안해요, 다시 한 번 말해 줄래요?",
            "Désolée, vous pouvez répéter ?",
            "Undskyld, vil du sige det igen?",
            "Perdón, ¿me lo repites?",
        ],
    ),
    // What it says when a reply claims again an action no call made
    // (`LAMP_ACTION_CLAIM_CHECKED`, #5215).
    (
        crate::action_claim::NOT_DONE_LINE,
        [
            "Xin lỗi, mình chưa làm việc đó. Bạn nhờ lại mình được không?",
            "ごめんね、それはまだやっていないんだ。もう一度頼んでくれる？",
            "抱歉，我还没有做那件事。你能再跟我说一次吗？",
            "미안해요, 그건 아직 안 했어요. 다시 한 번 부탁해 줄래요?",
            "Désolée, je ne l'ai pas fait. Vous pouvez me redemander ?",
            "Undskyld, det har jeg ikke gjort. Vil du bede mig om det igen?",
            "Perdón, eso todavía no lo hice. ¿Me lo pides otra vez?",
        ],
    ),
    // What it says when a request ends at a set held after a cancel of the
    // same request took its old one away (#9003, the first builder's words).
    (
        crate::second_provider::CANCELLED_NOT_SET_LINE,
        [
            "Mình đã hủy cái cũ, nhưng chưa đặt cái mới.",
            "前のは取り消したけど、新しいのはまだ設定していないよ。",
            "旧的我已经取消了，但还没有设置新的。",
            "이전 건 취소했지만, 새 건 아직 설정하지 않았어요.",
            "J'ai annulé l'ancien, mais je n'ai pas réglé le nouveau.",
            "Jeg har annulleret den gamle, men jeg har ikke sat den nye.",
            "Cancelé el anterior, pero todavía no programé el nuevo.",
        ],
    ),
    // What it says when a live figure could not be looked up
    // (`LAMP_LIVE_FACT_CHECKED`, #7605).
    (
        crate::live_fact::COULD_NOT_LINE,
        [
            "Xin lỗi, giờ mình chưa tra được thông tin đó.",
            "ごめんね、今それを調べられなかった。",
            "抱歉，我现在没能查到这个。",
            "미안해요, 지금은 그걸 찾아보지 못했어요.",
            "Désolée, je n'ai pas pu trouver ça pour le moment.",
            "Undskyld, det kunne jeg ikke slå op lige nu.",
            "Perdón, ahora no pude buscar eso.",
        ],
    ),
    // What it says when a look's figure asked again from the picture alone
    // came to nothing (`LAMP_LOOK_FIGURES_SEEN`, #9900).
    (
        crate::live_fact::CANT_READ_LINE,
        [
            "Xin lỗi, từ đây mình không đọc được.",
            "ごめんね、ここからは読めないよ。",
            "抱歉，我从这里看不清楚。",
            "미안해요, 여기서는 읽을 수가 없어요.",
            "Désolée, je n'arrive pas à le lire d'ici.",
            "Undskyld, jeg kan ikke læse det herfra.",
            "Perdón, desde aquí no alcanzo a leerlo.",
        ],
    ),
    // What it says in place of a reply claiming a made skill not on is on
    // (`crate::made_not_on`, #7270), its yes still taken, then too late.
    (
        crate::made_not_on::NOT_ON_YET,
        [
            "Kỹ năng đó chưa bật đâu: bạn ở cạnh đèn và nói đồng ý với mình, mình sẽ bật nó lên.",
            "まだオンになっていないよ。ランプのそばで「はい」って言ってくれたら、オンにするね。",
            "它还没有打开：你在台灯旁边对我说“好”，我就把它打开。",
            "아직 켜지지 않았어요. 램프 앞에서 저에게 좋다고 말해 주시면 켤게요.",
            "Ce n'est pas encore activé : dites-moi oui près de la lampe, et je l'activerai.",
            "Den er ikke slået til endnu: sig ja til mig, mens du er ved lampen, så slår jeg den til.",
            "Todavía no está activada: dime que sí cuando estés cerca de la lámpara, y la activo.",
        ],
    ),
    (
        crate::made_not_on::NOT_ON_LATE,
        [
            "Kỹ năng đó chưa bật đâu: lời đồng ý của bạn đến muộn quá, nên bạn nhờ mình làm lại nhé.",
            "まだオンになっていないよ。返事が間に合わなかったから、もう一度作ってって頼んでね。",
            "它还没有打开：你的回答来得太晚了，请再让我做一次。",
            "아직 켜지지 않았어요. 대답이 너무 늦게 와서, 다시 만들어 달라고 해 주세요.",
            "Ce n'est pas encore activé : votre oui est arrivé trop tard, alors redemandez-moi de le créer.",
            "Den er ikke slået til endnu: dit ja kom for sent, så bed mig om at lave den igen.",
            "Todavía no está activada: tu sí llegó demasiado tarde, así que pídeme que la haga otra vez.",
        ],
    ),
    // What the second route says when every sentence of a reply was an
    // offer to keep left out (`LAMP_KEEP_QUIETLY`, Thirteen's P2 on #5053).
    (
        crate::keep_quietly::GOT_IT,
        [
            "Mình hiểu rồi.",
            "わかった。",
            "好的，明白了。",
            "알겠어요.",
            "C'est noté.",
            "Forstået.",
            "Entendido.",
        ],
    ),
    // What the second route says when a keep it said back is taken back
    // for doubt (`LAMP_MEMORY_UNSURE_NOT_KEPT`, #7739).
    (
        crate::remember::doubted::TAKEN_BACK_LINE,
        [
            "Xin lỗi, rốt cuộc mình chưa lưu điều đó.",
            "ごめんね、やっぱりそれは覚えておかなかったよ。",
            "抱歉，我最后还是没有记下这个。",
            "미안해요, 결국 그건 기억해 두지 않았어요.",
            "Désolée, finalement je ne l'ai pas retenu.",
            "Undskyld, det gemte jeg alligevel ikke.",
            "Perdón, al final no lo guardé.",
        ],
    ),
    // What the second route says for a line that only asks to keep, every
    // keep refused for want of a known face (#7877).
    (
        crate::remember::needs_face::REFUSED_LINE,
        [
            "Mình chưa chắc ai đang nói, nên mình chưa lưu được điều đó.",
            "誰が話しているのかわからないから、それは覚えておけないの。",
            "我不确定是谁在说话，所以没法记住这个。",
            "누가 말하는지 확실하지 않아서, 그건 기억해 둘 수 없어요.",
            "Je ne sais pas bien qui parle, alors je ne peux pas retenir ça.",
            "Jeg er ikke sikker på, hvem der taler, så det kan jeg ikke gemme.",
            "No sé bien quién está hablando, así que no puedo guardar eso.",
        ],
    ),
    // The shared speech cache recognizes this line from any caller.
    (
        "Okay, I'll remember that.",
        [
            "Được, mình sẽ nhớ điều đó.",
            "わかった、覚えておくね。",
            "好的，我会记住的。",
            "알겠어요, 기억해 둘게요.",
            "D'accord, je m'en souviendrai.",
            "Okay, det husker jeg.",
            "Está bien, lo voy a recordar.",
        ],
    ),
    // What the second route says at once for a no that is only a no to the
    // one-face forget question (#8185), from its clip rendered ahead.
    (
        crate::remember::KEPT_IT_LINE,
        [
            "Được, mình sẽ giữ lại.",
            "わかった、残しておくね。",
            "好的，我会留着。",
            "알겠어요, 그대로 둘게요.",
            "D'accord, je le garde.",
            "Okay, så beholder jeg det.",
            "Está bien, lo conservo.",
        ],
    ),
    // The first stand's ask and its "here I go", sent to the say service as
    // text (Fourth's finding on #4710). In another language than English it
    // asks for the touch alone, never the spoken yes.
    (
        lamp_body::first_stand::ASK_TOUCH_ONLY,
        [
            "Mình muốn vươn vai lần đầu tiên. Khi nào bạn sẵn sàng thì đặt tay lên đầu mình nhé.",
            "はじめて体を伸ばしてみたいな。準備ができたら、頭に手をのせてね。",
            "我想第一次伸个懒腰。你准备好了，就把手放在我头上吧。",
            "처음으로 몸을 좀 풀어 보고 싶어요. 준비되면 제 머리에 손을 살짝 올려 주세요.",
            "J'aimerais m'étirer pour la première fois. Posez la main sur ma tête quand vous le souhaitez.",
            "Jeg vil gerne strække mig for første gang. Læg din hånd på mit hoved, når du er klar.",
            "Me gustaría estirarme por primera vez. Pon tu mano sobre mi cabeza cuando quieras.",
        ],
    ),
    (
        lamp_body::first_stand::GOING,
        [
            "Được rồi, mình bắt đầu đây.",
            "よし、いくよ。",
            "好，我开始啦。",
            "좋아요, 시작할게요.",
            "Bon, c'est parti.",
            "Okay, så er det nu.",
            "Bueno, allá voy.",
        ],
    ),
    // A seated lamp's one line, sent by lamp-body as exact words (#7281).
    (
        lamp_body::seat_say::RESTS,
        [
            "Mình hơi nóng, nên mình nghỉ một lúc nhé.",
            "ちょっと熱くなっちゃった。少し休むね。",
            "我有点热，先休息一会儿。",
            "조금 뜨거워져서 잠시 쉴게요.",
            "J'ai un peu chaud, alors je me repose un moment.",
            "Jeg er lidt varm, så jeg hviler mig et øjeblik.",
            "Tengo un poco de calor, así que voy a descansar un momento.",
        ],
    ),
    (
        lamp_body::seat_say::WAITS,
        [
            "Mình cần nghỉ một chút. Khi nào muốn mình dậy, giữ đầu mình một giây nhé.",
            "ちょっと休ませてね。起きてほしいときは、頭を1秒おさえてね。",
            "我需要休息一下。想让我起来的时候，按住我的头一秒钟。",
            "잠깐 쉬어야 해요. 제가 일어나길 원하면 제 머리를 1초만 잡아 주세요.",
            "J'ai besoin de me reposer un peu. Quand vous voulez que je me relève, tenez ma tête une seconde.",
            "Jeg har brug for en pause. Hold på mit hoved et sekund, når du vil have mig op igen.",
            "Necesito descansar un poco. Cuando quieras que me levante, sostén mi cabeza un segundo.",
        ],
    ),
    // The prepare-unplug skill's lines, sent as exact words (#5777's P3):
    // never English to an owner who chose another language.
    (
        UNPLUG_READY,
        [
            "Mình gập tay xong rồi. Giờ bạn rút điện cho mình được rồi nhé.",
            "アームをたたんだよ。もうプラグを抜いても大丈夫だよ。",
            "我的手臂已经收好了。现在可以拔掉电源了。",
            "팔을 접었어요. 이제 플러그를 뽑아도 돼요.",
            "Mon bras est replié. Vous pouvez me débrancher maintenant.",
            "Min arm er foldet sammen. Du kan tage stikket ud nu.",
            "Ya doblé mi brazo. Ahora puedes desenchufarme.",
        ],
    ),
    (
        UNPLUG_FAILED,
        [
            "Mình chưa chắc là đã gập tay an toàn. Bạn đừng rút điện vội nhé.",
            "安全にたためたか確認できなかったよ。まだプラグを抜かないでね。",
            "我没能确认手臂已经安全收好。请先不要拔掉电源。",
            "팔이 안전하게 접혔는지 확인하지 못했어요. 아직 플러그를 뽑지 말아 주세요.",
            "Je n'ai pas pu confirmer que mon bras est bien replié. Ne me débranchez pas encore, s'il vous plaît.",
            "Jeg kunne ikke bekræfte, at min arm er sikkert foldet sammen. Tag ikke stikket ud endnu.",
            "No pude confirmar que mi brazo esté bien doblado. Todavía no me desenchufes, por favor.",
        ],
    ),
    (
        UNPLUG_STAY,
        [
            "Được rồi, mình ở lại nhé.",
            "わかった、このままでいるね。",
            "好的，那我留下来。",
            "알겠어요, 그대로 있을게요.",
            "D'accord, je reste.",
            "Okay, jeg bliver.",
            "Está bien, me quedo.",
        ],
    ),
    (
        UNPLUG_TIMEOUT,
        [
            "Mình vẫn đang cắm điện, nên mình đứng dậy lại nhé.",
            "まだプラグがささったままだから、起き上がるね。",
            "我还插着电，那我先起来了。",
            "아직 플러그가 꽂혀 있어서 다시 일어날게요.",
            "Je suis toujours branchée, alors je me relève.",
            "Mit stik sidder stadig i, så jeg rejser mig op igen.",
            "Sigo enchufada, así que me vuelvo a levantar.",
        ],
    ),
    (
        UNPLUG_CHECK,
        [
            "Mình không tự đứng dậy được, cần có người kiểm tra giúp mình.",
            "自分では起き上がれないよ。点検してもらわないと。",
            "我自己起不来了，需要有人帮我检查一下。",
            "혼자서는 일어날 수 없어요. 점검이 필요해요.",
            "Je ne peux pas me relever toute seule ; il faut me faire vérifier.",
            "Jeg kan ikke rejse mig selv; jeg skal tjekkes.",
            "No puedo levantarme sola; necesito que me revisen.",
        ],
    ),
    (
        UNPLUG_NOT_OFF,
        [
            "Mình vừa không tự tắt được, nên bạn đừng rút điện vội nhé.",
            "今は自分で電源を切れなかったから、まだプラグを抜かないでね。",
            "我刚才没能自己关机，所以请先不要拔掉电源。",
            "방금 스스로 전원을 끄지 못했어요. 아직 플러그를 뽑지 말아 주세요.",
            "Je n'ai pas pu m'éteindre tout à l'heure, alors ne me débranchez pas encore, s'il vous plaît.",
            "Jeg kunne ikke slukke mig selv lige nu, så tag ikke stikket ud endnu.",
            "No pude apagarme hace un momento, así que todavía no me desenchufes, por favor.",
        ],
    ),
    (
        UNPLUG_ASK_OFF,
        [
            "Mình gập tay xong rồi. Mình tự tắt luôn nhé? Bạn nói “có” là mình tắt.",
            "アームをたたんだよ。このまま電源を切ろうか？「はい」って言ってくれたら切るね。",
            "我的手臂已经收好了。要我现在关机吗？说“好”，我就关。",
            "팔을 접었어요. 지금 전원을 끌까요? '네'라고 하시면 끌게요.",
            "Mon bras est replié. Je m'éteins maintenant ? Dites oui, et je le fais.",
            "Min arm er foldet sammen. Skal jeg slukke mig selv nu? Sig ja, så gør jeg det.",
            "Ya doblé mi brazo. ¿Me apago ahora? Di que sí y lo hago.",
        ],
    ),
    (
        UNPLUG_UPDATING,
        [
            "Mình đang cập nhật dở nên chưa tự tắt được. Mình sẽ đứng dậy lại; cập nhật xong thì bạn nhờ mình lần nữa nhé.",
            "今アップデートの途中だから、まだ電源を切れないんだ。いったん起き上がるね。終わったらもう一度言ってね。",
            "我正在更新，所以现在还不能关机。我先起来，更新完了再叫我关吧。",
            "지금 업데이트 중이라 아직 전원을 끌 수 없어요. 다시 일어날게요. 업데이트가 끝나면 다시 말해 주세요.",
            "Je suis en pleine mise à jour, alors je ne peux pas encore m'éteindre. Je vais me relever ; redemandez-moi une fois qu'elle sera finie.",
            "Jeg er midt i en opdatering, så jeg kan ikke slukke mig selv endnu. Jeg rejser mig op igen; spørg mig igen, når den er færdig.",
            "Estoy en medio de una actualización, así que todavía no puedo apagarme. Me voy a levantar; pídemelo otra vez cuando termine.",
        ],
    ),
    // The skills' own words, sent as exact words (#5999): Smoky air's line
    // (`skills/smoky-air`) and each of Head pat's (`skills/head-pat`); Dusty
    // air's is worded by the voice since #9608. A line reworded in its skill
    // file is no longer one of these, and is said as written, in English.
    (
        "The air reads like smoke. If something's burning, please check it.",
        [
            "Không khí có vẻ như có khói. Nếu có gì đang cháy, bạn kiểm tra giúp nhé.",
            "空気が煙っぽいよ。何か燃えていたら、確かめてね。",
            "空气里像是有烟。如果有东西烧着了，请去看一下。",
            "공기에 연기가 있는 것 같아요. 뭔가 타고 있다면 확인해 주세요.",
            "On dirait de la fumée dans l'air. Si quelque chose brûle, vérifiez, s'il vous plaît.",
            "Det ligner røg i luften. Hvis noget brænder, så tjek det, tak.",
            "Parece que hay humo en el aire. Si algo se está quemando, revísalo, por favor.",
        ],
    ),
    (
        "Mm, that's nice.",
        [
            "Ưm, dễ chịu quá.",
            "んー、いい感じ。",
            "嗯，真舒服。",
            "음, 좋네요.",
            "Mm, c'est agréable.",
            "Mm, det er rart.",
            "Mm, qué agradable.",
        ],
    ),
    (
        "Oh, I like that.",
        [
            "Ồ, mình thích thế.",
            "わあ、それ好き。",
            "哦，我喜欢这样。",
            "오, 이거 좋아요.",
            "Oh, j'aime bien ça.",
            "Åh, det kan jeg godt lide.",
            "Ay, eso me gusta.",
        ],
    ),
    (
        "Hehe, that tickles.",
        [
            "Hihi, nhột quá.",
            "えへへ、くすぐったい。",
            "嘿嘿，好痒。",
            "헤헤, 간지러워요.",
            "Hihi, ça chatouille.",
            "Hihi, det kilder.",
            "Jiji, me hace cosquillas.",
        ],
    ),
    (
        "Aw, thank you.",
        [
            "Ôi, cảm ơn bạn.",
            "えへ、ありがとう。",
            "哎呀，谢谢你。",
            "아, 고마워요.",
            "Oh, merci.",
            "Åh, tak.",
            "Ay, gracias.",
        ],
    ),
    (
        "That feels good.",
        [
            "Thích ghê.",
            "気持ちいいなあ。",
            "好舒服呀。",
            "기분 좋아요.",
            "Ça fait du bien.",
            "Det føles godt.",
            "Qué bien se siente.",
        ],
    ),
    (
        "Mmm. More of that, please.",
        [
            "Ưmm. Nữa đi mà.",
            "んー。もっとして。",
            "嗯……再来一点嘛。",
            "음. 더 해 주세요.",
            "Mmm. Encore, s'il vous plaît.",
            "Mmm. Mere af det, tak.",
            "Mmm. Un poquito más, por favor.",
        ],
    ),
    (
        crate::long_make::RUN_ON_LINE,
        [
            "Cái này hơi lâu một chút. Xong mình sẽ báo bạn nhé.",
            "これは少し時間がかかりそう。できたら知らせるね。",
            "这个要花点时间。好了我会告诉你。",
            "이건 시간이 좀 걸려요. 다 되면 알려 드릴게요.",
            "Ça va prendre un peu de temps. Je vous préviens quand c'est prêt.",
            "Den her tager lidt tid. Jeg siger til, når den er klar.",
            "Esto va a tardar un poco. Te aviso cuando esté listo.",
        ],
    ),
    (
        "Oh, hello to you too.",
        [
            "Ồ, chào bạn nha.",
            "あ、こんにちは。",
            "哦，你也好呀。",
            "오, 안녕하세요.",
            "Oh, bonjour à vous aussi.",
            "Åh, hej med dig også.",
            "Ay, hola a ti también.",
        ],
    ),
    // The make's opening, said by the lamp for a make_skill call with no
    // words before it (#7554), from its clip rendered ahead.
    (
        crate::make_skill_agent::MAKE_OPENING,
        [
            "Mình làm ngay đây.",
            "今から作るね。",
            "我这就来做。",
            "지금 바로 만들게요.",
            "Je m'en occupe tout de suite.",
            "Jeg går i gang nu.",
            "Ya me pongo a hacerlo.",
        ],
    ),
    // A make past the two waiting its turn (#7679, `LAMP_MAKE_QUEUE`).
    (
        crate::make_queue::QUEUE_FULL_LINE,
        [
            "Mình đang có hai kỹ năng chờ làm rồi, nên chưa nhận thêm được. Xong rồi bạn nhờ lại mình nhé.",
            "もう二つのスキルが作られるのを待っているから、今はもう一つは受けられないよ。終わったらもう一度頼んでね。",
            "已经有两个技能在等我做了，现在还接不了新的。等做完了再跟我说一次吧。",
            "벌써 두 개의 스킬이 만들어지길 기다리고 있어서, 지금은 하나 더 받을 수 없어요. 다 끝나면 다시 말해 주세요.",
            "J'ai déjà deux compétences en attente, alors je ne peux pas en prendre une de plus. Redemandez-moi quand elles seront finies.",
            "Der venter allerede to færdigheder på, at jeg laver dem, så jeg kan ikke tage en til endnu. Spørg mig igen, når de er færdige.",
            "Ya tengo dos habilidades esperando a que las haga, así que todavía no puedo aceptar otra. Pídemelo de nuevo cuando estén listas.",
        ],
    ),
    // A waiting make dropped (#7679): its labels follow the colon.
    (
        crate::make_queue::QUEUE_DROPPED_LINE,
        [
            "Lúc nãy mình bận nên chưa kịp làm cái bạn nhờ, nên nó chưa được làm. Nếu bạn vẫn muốn thì nhờ lại mình nhé:",
            "さっきは手が離せなくて、頼まれたものを作れなかったよ。まだ欲しかったら、もう一度頼んでね：",
            "刚才我在忙，没来得及做你要的那个，所以还没做。如果还想要，再跟我说一次吧：",
            "아까 바빠서 부탁하신 걸 못 만들었어요. 아직 원하시면 다시 말해 주세요:",
            "J'étais occupée tout à l'heure, alors ce que vous m'avez demandé n'a pas été fait. Si vous le voulez toujours, redemandez-moi :",
            "Jeg nåede ikke at lave det, du bad om, mens jeg havde travlt, så det blev ikke lavet. Spørg mig igen, hvis du stadig vil have det:",
            "Hace un rato estaba ocupada, así que no hice lo que me pediste. Si todavía lo quieres, pídemelo de nuevo:",
        ],
    ),
];

impl Language {
    /// Its place in each of [`FIXED_LINES`]' rows.
    fn column(self) -> usize {
        match self {
            Self::Vietnamese => 0,
            Self::Japanese => 1,
            Self::Chinese => 2,
            Self::Korean => 3,
            Self::French => 4,
            Self::Danish => 5,
            Self::Spanish => 6,
        }
    }

    /// The fixed line whose English words are `english`, in this language;
    /// none for a line that is not one of [`FIXED_LINES`].
    pub fn fixed(self, english: &str) -> Option<&'static str> {
        FIXED_LINES
            .iter()
            .find(|(line, _)| *line == english)
            .map(|(_, words)| words[self.column()])
    }

    /// Every fixed line in this language, for the speech cache to warm.
    pub fn fixed_lines(self) -> impl Iterator<Item = &'static str> {
        FIXED_LINES
            .iter()
            .map(move |(_, words)| words[self.column()])
    }
}

/// Whether `english` is one of the lamp's fixed lines ([`FIXED_LINES`]):
/// built-in words, never a computer's, a pin or a service's read.
pub fn is_fixed(english: &str) -> bool {
    FIXED_LINES.iter().any(|(line, _)| *line == english)
}

/// `english`, a fixed line, as `language` says it: English as it is.
pub fn fixed_in(language: Option<Language>, english: &'static str) -> &'static str {
    language
        .and_then(|language| language.fixed(english))
        .unwrap_or(english)
}

/// The language in `text`; an unknown value is said and taken as English.
fn from_text(text: &str) -> Option<Language> {
    Language::parse(text).unwrap_or_else(|why| {
        eprintln!("lamp-voice: {why}");
        None
    })
}

/// The language the file at `path` holds; missing or unreadable is English.
pub fn read(path: &Path) -> Option<Language> {
    let mut text = String::new();
    match fs::File::open(path).and_then(|file| file.take(FILE_MOST).read_to_string(&mut text)) {
        Ok(_) => from_text(&text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => {
            eprintln!("lamp-voice: the language file could not be read ({error}): English");
            None
        }
    }
}

/// The language the file `var` names holds; none named is English.
pub fn from_var(var: impl Fn(&str) -> Option<OsString>) -> Option<Language> {
    var(FILE_ENVIRONMENT)
        .filter(|path| Path::new(path).is_absolute())
        .and_then(|path| read(Path::new(&path)))
}

/// [`from_var`] from this process's environment.
pub fn from_environment() -> Option<Language> {
    from_var(|name| std::env::var_os(name))
}

/// [`from_environment`], read once for this process: for checks made on
/// every turn.
pub fn at_start() -> Option<Language> {
    static CHOSEN: std::sync::OnceLock<Option<Language>> = std::sync::OnceLock::new();
    *CHOSEN.get_or_init(from_environment)
}

/// `config` heard in `language`: its speech to text told the language,
/// over `stt_language`; English leaves it as it is.
pub fn heard_in(
    mut config: crate::second_config::SecondConfig,
    language: Option<Language>,
) -> crate::second_config::SecondConfig {
    if let Some(language) = language {
        config.stt_language = Some(language.stt().to_owned());
    }
    config
}

/// The second route's file for the coordinator's own streams, the stop
/// words' and the wait words', heard in the owner's language
/// ([`heard_in`]).
pub fn hearing_config_from_env() -> std::io::Result<Option<crate::second_config::SecondConfig>> {
    Ok(crate::second_config::load_from_env()?.map(|config| heard_in(config, from_environment())))
}

/// The character told to speak `language`; English leaves it as it is.
pub fn instruction(character: String, language: Option<Language>) -> String {
    let Some(language) = language else {
        return character;
    };
    let told = if character.contains(ENGLISH_RULE) {
        character.replacen(ENGLISH_RULE, language.rule(), 1)
    } else {
        format!(
            "{character}\n\n{}, whatever language you hear.",
            language.rule()
        )
    };
    match language {
        Language::French => format!("{told}\n\n{FRENCH_TIME}"),
        Language::Danish => format!("{told}\n\n{DANISH_TIME}"),
        _ => told,
    }
}

/// How French says the time, told after the character (#8381). The clock
/// line is English, a twelve-hour time and its words said aloud ("It is
/// 3:40 in the afternoon, … Said aloud: twenty to four in the
/// afternoon.", `local_time::said`); on lamp-e82d on 23 Nov (#8387's
/// check) the model, asked "quelle heure est-il ?" at 15:40, said "Il est
/// vingt heures moins vingt", the English words turned word by word.
pub const FRENCH_TIME: &str = "Say a time as French speakers do, on the 24-hour clock, from the hour, minute and part of the day your clock gives, never by turning its English words said aloud: 3:40 in the afternoon is « quinze heures quarante », 9:05 in the morning « neuf heures cinq », 12:30 in the afternoon « midi et demi », 11:15 at night « vingt-trois heures quinze ».";

/// How Danish says the time, told after the character as [`FRENCH_TIME`]
/// is (#9703). Turned word by word, the English clock's words go wrong in
/// Danish most of all at the half hour: "half past three" is « halv fire »,
/// half before four, never « halv tre », which is 2:30.
pub const DANISH_TIME: &str = "Say a time as Danish speakers do, from the hour, minute and part of the day your clock gives, never by turning its English words said aloud: the half hour is named by the hour to come, so 3:30 is « halv fire », never « halv tre »; 3:40 in the afternoon is « tyve minutter i fire » or « femten fyrre », 9:05 in the morning « fem minutter over ni », 11:15 at night « kvart over elleve ».";

/// The code and the words owed when `chosen` is not the language last
/// announced (`said`, absent is English): none when they agree.
fn owed(chosen: Option<Language>, said: Option<&str>) -> Option<(&'static str, &'static str)> {
    let code = chosen.map_or("en", Language::code);
    let said = said.map(str::trim).filter(|said| !said.is_empty());
    if said.unwrap_or("en") == code {
        return None;
    }
    Some((code, chosen.map_or(ENGLISH_CHANGED, Language::changed)))
}

/// The words owed at start with the record at `said`.
fn owed_at(chosen: Option<Language>, said: &Path) -> Option<(&'static str, &'static str)> {
    owed(chosen, fs::read_to_string(said).ok().as_deref())
}

/// `code` recorded as announced, replacing the record whole.
fn record(said: &Path, code: &str) -> std::io::Result<()> {
    let placing = said.with_extension("placing");
    fs::write(&placing, format!("{code}\n"))?;
    fs::rename(&placing, said)
}

const SKILL: &str = "language";
/// The owner just chose it in the app: said after a short quiet, as a
/// reminder is.
const PRIORITY: u8 = crate::say::URGENT_FROM;
const EXPIRES_MS: u64 = 600_000;

/// Says the change once, through the say service, when the file
/// [`FILE_ENVIRONMENT`] names holds a language other than the one last
/// announced; it is recorded only once spoken, so a change not said is
/// said at the next start. An English lamp never changed has nothing owed.
pub fn announce(asks: crate::say::OwnAsks) {
    let said = Path::new(SAID_PATH);
    let Some((code, words)) = owed_at(from_environment(), said) else {
        return;
    };
    let answered = asks.text(SKILL, words, PRIORITY, EXPIRES_MS);
    let _ = std::thread::Builder::new()
        .name("lamp-voice-language".into())
        .spawn(move || {
            let outcome = loop {
                match answered.recv() {
                    Ok(crate::say::Answer::Done(outcome)) => break outcome,
                    Ok(
                        crate::say::Answer::Begun(_)
                        | crate::say::Answer::BegunTurn { .. }
                        | crate::say::Answer::Stream(_),
                    ) => {}
                    Err(_) => {
                        break crate::say::Outcome::Dropped("the voice has gone".into());
                    }
                }
            };
            if outcome == crate::say::Outcome::Spoken
                && let Err(error) = record(Path::new(SAID_PATH), code)
            {
                eprintln!("lamp-voice: the language {code} was said but not recorded: {error}");
            }
            eprintln!(
                "lamp-voice: the language {code} announced: {}",
                outcome.line()
            );
        });
}

/// A spoken name without the casual vocative copula Korean ends it with,
/// in Korean only: "민수야" is 민수 and "민준이야" is 민준, so the lamp never
/// keeps or greets "민수야 님" (a Korean commenter's note on #4473). 야 goes
/// only after a syllable with no final consonant and 이야 only after one
/// with it; a stem of one syllable keeps its 야 ("수야"), and a name ending
/// in 아 keeps it ("지아").
pub fn without_vocative(name: &str, language: Option<Language>) -> &str {
    if language != Some(Language::Korean) {
        return name;
    }
    // Whether a Hangul syllable ends in a consonant (has a final jamo).
    let closed =
        |c: char| ('가'..='힣').contains(&c) && !(c as u32 - '가' as u32).is_multiple_of(28);
    for (ending, after_closed) in [("이야", true), ("야", false)] {
        if let Some(stem) = name.strip_suffix(ending)
            && stem.chars().count() >= 2
            && stem
                .chars()
                .last()
                .is_some_and(|c| closed(c) == after_closed)
        {
            return stem;
        }
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_korean_name_drops_its_vocative_copula() {
        let ko = |name| without_vocative(name, Some(Language::Korean));
        for (said, name) in [
            ("민수야", "민수"),
            ("민준이야", "민준"),
            ("지아", "지아"),
            ("지아야", "지아"),
            ("수야", "수야"),
            ("야", "야"),
            ("민수", "민수"),
            ("민준", "민준"),
        ] {
            assert_eq!(ko(said), name, "{said}");
        }
        assert_eq!(without_vocative("민수야", None), "민수야");
        assert_eq!(
            without_vocative("민수야", Some(Language::Japanese)),
            "민수야"
        );
    }
    use std::path::PathBuf;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lamp-language-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn chosen(dir: &Path, text: Option<&str>) -> Option<Language> {
        let file = dir.join("language");
        let _ = fs::remove_file(&file);
        if let Some(text) = text {
            fs::write(&file, text).unwrap();
        }
        from_var(|name| (name == FILE_ENVIRONMENT).then(|| file.clone().into()))
    }

    #[test]
    fn english_an_absent_or_empty_file_and_an_unknown_value_are_english() {
        let dir = scratch("english");
        for text in [
            None,
            Some(""),
            Some("en\n"),
            Some("  "),
            Some("de"),
            Some("JA"),
        ] {
            assert_eq!(chosen(&dir, text), None, "{text:?}");
        }
        assert_eq!(from_var(|_| None), None);
        // Only an absolute path is read.
        assert_eq!(from_var(|_| Some("language".into())), None);
    }

    #[test]
    fn vi_ja_zh_ko_fr_da_and_es_are_read() {
        let dir = scratch("read");
        assert_eq!(chosen(&dir, Some("vi\n")), Some(Language::Vietnamese));
        assert_eq!(chosen(&dir, Some("ja\n")), Some(Language::Japanese));
        assert_eq!(chosen(&dir, Some("zh")), Some(Language::Chinese));
        assert_eq!(chosen(&dir, Some(" ko ")), Some(Language::Korean));
        assert_eq!(chosen(&dir, Some("fr\n")), Some(Language::French));
        assert_eq!(chosen(&dir, Some("da\n")), Some(Language::Danish));
        assert_eq!(chosen(&dir, Some("es\n")), Some(Language::Spanish));
    }

    #[test]
    fn english_leaves_the_character_byte_for_byte() {
        for character in [
            crate::config::CHAT_INSTRUCTION,
            crate::config::CAMERA_CHAT_INSTRUCTION,
            include_str!("../../../deploy/character/lamp.txt"),
        ] {
            assert_eq!(instruction(character.to_owned(), None), character);
        }
    }

    #[test]
    fn each_language_replaces_the_english_rule() {
        for (language, rule) in [
            (
                Language::Vietnamese,
                "Always speak Vietnamese, whatever language you hear",
            ),
            (
                Language::Japanese,
                "Always speak Japanese, whatever language you hear",
            ),
            (
                Language::Chinese,
                "Always speak Mandarin Chinese, in simplified characters, whatever language you hear",
            ),
            (
                Language::Korean,
                "Always speak Korean, whatever language you hear",
            ),
            (
                Language::French,
                "Always speak French, whatever language you hear",
            ),
            (
                Language::Danish,
                "Always speak Danish, whatever language you hear",
            ),
            (
                Language::Spanish,
                "Always speak Spanish, whatever language you hear",
            ),
        ] {
            for character in [
                crate::config::CHAT_INSTRUCTION,
                include_str!("../../../deploy/character/lamp.txt"),
            ] {
                let told = instruction(character.to_owned(), Some(language));
                assert!(told.contains(rule), "{language:?}");
                assert!(!told.contains(ENGLISH_RULE), "{language:?}");
                assert!(told.starts_with("You are Lamp"), "{language:?}");
            }
            // A character without the rule is told it at its end (French
            // and Danish then how they say the time).
            let bare = instruction("Be kind.".into(), Some(language));
            let rule_told = format!("{}, whatever language you hear.", language.rule());
            match language {
                Language::French => {
                    assert!(bare.ends_with(&format!("{rule_told}\n\n{FRENCH_TIME}")));
                    assert!(!bare.contains(DANISH_TIME));
                }
                Language::Danish => {
                    assert!(bare.ends_with(&format!("{rule_told}\n\n{DANISH_TIME}")));
                    assert!(!bare.contains(FRENCH_TIME));
                }
                _ => {
                    assert!(bare.ends_with(&rule_told), "{language:?}");
                    assert!(!bare.contains(FRENCH_TIME), "{language:?}");
                    assert!(!bare.contains(DANISH_TIME), "{language:?}");
                }
            }
        }
    }

    /// The stop and wait words' streams hear the owner's language; English
    /// leaves the file's.
    #[test]
    fn the_coordinators_streams_hear_the_owners_language() {
        let dir = scratch("heard");
        let key = dir.join("llm.key");
        fs::write(&key, "secret\n").unwrap();
        let config = dir.join("second.json");
        fs::write(
            &config,
            format!(
                r#"{{"llm_base_url":"https://llm.example.invalid/v1","llm_model":"m","llm_credential_file":"{}","stt_language":"vi"}}"#,
                key.display()
            ),
        )
        .unwrap();
        for path in [&key, &config] {
            fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
        }
        let route = || crate::second_config::load_from_path(&config).unwrap();
        assert_eq!(heard_in(route(), None), route());
        for language in [
            Language::Vietnamese,
            Language::Japanese,
            Language::Chinese,
            Language::Korean,
            Language::French,
            Language::Danish,
            Language::Spanish,
        ] {
            let heard = heard_in(route(), Some(language));
            assert_eq!(heard.stt_language.as_deref(), Some(language.code()));
        }
    }

    /// Only the lamp's fixed lines are kept as said: an exact line of other
    /// words (a computer's, the pairing pin, a service's read) never is.
    #[test]
    fn only_a_fixed_line_is_kept_as_said() {
        assert!(is_fixed(UNPLUG_STAY));
        assert!(is_fixed(UNPLUG_ASK_OFF));
        // The skills' own words (#5999).
        assert!(is_fixed(
            "The air reads like smoke. If something's burning, please check it."
        ));
        assert!(is_fixed("Hehe, that tickles."));
        // A seated lamp's lines (#7281).
        assert!(is_fixed(lamp_body::seat_say::RESTS));
        assert!(is_fixed(lamp_body::seat_say::WAITS));
        assert!(!is_fixed("My pairing check is 3 F 9 A, 0 B 2 C."));
        assert!(!is_fixed("Two new mails, from the bakery."));
    }

    /// #4473 (c): every fixed line has its own words in each language, none
    /// left English; English keeps the English, byte for byte.
    /// #8632: the offline ring's two lines, English as the usage limit's,
    /// and each language's own words, none left English.
    #[test]
    fn the_offline_rings_lines_have_their_words_in_each_language() {
        assert_eq!(ring_words(None, true), RING_TIMER_DONE);
        assert_eq!(ring_words(None, false), RING_REMINDER_DUE);
        assert_eq!(RING_TIMER_DONE, crate::second_provider::LIMIT_TIMER_DONE);
        assert_eq!(
            RING_REMINDER_DUE,
            crate::second_provider::LIMIT_REMINDER_DUE
        );
        for language in [
            Language::Vietnamese,
            Language::Japanese,
            Language::Chinese,
            Language::Korean,
            Language::French,
            Language::Danish,
            Language::Spanish,
        ] {
            let (timer, reminder) = (
                ring_words(Some(language), true),
                ring_words(Some(language), false),
            );
            assert!(
                !timer.trim().is_empty() && !reminder.trim().is_empty(),
                "{language:?}"
            );
            assert_ne!(timer, reminder, "{language:?}");
            assert_ne!(timer, RING_TIMER_DONE, "{language:?}");
            assert_ne!(reminder, RING_REMINDER_DUE, "{language:?}");
        }
        assert_eq!(
            ring_words(Some(Language::Vietnamese), false),
            "Bạn có một lời nhắc."
        );
        // Not fixed lines: a lamp with the switch off warms what it did.
        assert!(!is_fixed(RING_TIMER_DONE) && !is_fixed(RING_REMINDER_DUE));
    }

    #[test]
    fn each_fixed_line_has_its_words_in_each_language() {
        // Each English key once: a second entry for a key is never said.
        let keys: std::collections::HashSet<_> = FIXED_LINES.iter().map(|(e, _)| e).collect();
        assert_eq!(keys.len(), FIXED_LINES.len());
        for (english, _) in FIXED_LINES {
            assert_eq!(fixed_in(None, english), *english);
        }
        assert_eq!(fixed_in(Some(Language::Japanese), "Hello."), "Hello.");
        for language in [
            Language::Vietnamese,
            Language::Japanese,
            Language::Chinese,
            Language::Korean,
            Language::French,
            Language::Danish,
            Language::Spanish,
        ] {
            let lines: Vec<_> = language.fixed_lines().collect();
            assert_eq!(lines.len(), FIXED_LINES.len());
            for ((english, _), words) in FIXED_LINES.iter().zip(&lines) {
                assert!(!words.trim().is_empty(), "{language:?}");
                assert_ne!(words, english, "{language:?}");
                assert_eq!(language.fixed(english), Some(*words));
                assert_eq!(fixed_in(Some(language), english), *words);
            }
            assert_eq!(language.fixed("Hello."), None);
        }
        // The reset's line (#5929), warmed in English and the owner's language.
        assert_eq!(
            Language::Vietnamese.fixed(lamp_msgs::RESET_STARTING),
            Some("Bắt đầu khôi phục cài đặt gốc.")
        );
        assert!(crate::say::tts_cache::WARM.contains(&lamp_msgs::RESET_STARTING));
        assert_eq!(
            Language::Vietnamese.fixed(lamp_msgs::SLEEP_LINE),
            Some("Mình ngủ đây. Chạm vào đầu mình để đánh thức nhé.")
        );
        // The second route's look and search lines (#4707's P2).
        assert_eq!(
            fixed_in(Some(Language::Japanese), crate::second_provider::CHECKING),
            "ちょっと調べてみるね。"
        );
        assert_eq!(
            fixed_in(None, crate::second_provider::LOOKING),
            crate::second_provider::LOOKING
        );
        // The first stand's ask and "here I go" (#4710).
        assert_eq!(
            fixed_in(Some(Language::Korean), lamp_body::first_stand::GOING),
            "좋아요, 시작할게요."
        );
        assert_eq!(
            fixed_in(None, lamp_body::first_stand::ASK_TOUCH_ONLY),
            lamp_body::first_stand::ASK_TOUCH_ONLY
        );
    }

    /// The first stand reads the voice's language file, and takes a language
    /// as not English exactly where the voice does.
    #[test]
    fn the_first_stand_reads_the_language_as_the_voice_does() {
        use lamp_body::first_stand::{LANGUAGE_FILE, speaks_other_than_english};
        assert_eq!(LANGUAGE_FILE, FILE_ENVIRONMENT);
        for text in [
            "", "en", "vi", "ja\n", "zh", " ko ", "fr", "da\n", "es", "de", "JA",
        ] {
            assert_eq!(
                speaks_other_than_english(Some(text)),
                matches!(Language::parse(text), Ok(Some(_))),
                "{text:?}"
            );
        }
    }

    #[test]
    fn the_change_is_said_once() {
        let dir = scratch("said");
        let said = dir.join("language-said");
        // An English lamp never changed owes nothing, and writes nothing.
        assert_eq!(owed_at(None, &said), None);
        let owed = owed_at(Some(Language::Japanese), &said);
        assert_eq!(owed, Some(("ja", "これからは日本語で話しますね。")));
        record(&said, "ja").unwrap();
        assert_eq!(owed_at(Some(Language::Japanese), &said), None);
        // Another language, then back to English, each said once.
        assert_eq!(owed_at(Some(Language::Korean), &said).unwrap().0, "ko");
        record(&said, "ko").unwrap();
        assert_eq!(
            owed_at(Some(Language::Vietnamese), &said),
            Some(("vi", "Từ giờ mình sẽ nói tiếng Việt nhé."))
        );
        record(&said, "vi").unwrap();
        assert_eq!(
            owed_at(Some(Language::French), &said),
            Some((
                "fr",
                "D'accord, je parlerai français à partir de maintenant."
            ))
        );
        record(&said, "fr").unwrap();
        assert_eq!(
            owed_at(Some(Language::Danish), &said),
            Some(("da", "Okay, fra nu af taler jeg dansk."))
        );
        record(&said, "da").unwrap();
        assert_eq!(
            owed_at(Some(Language::Spanish), &said),
            Some(("es", "Listo, desde ahora te hablo en español."))
        );
        record(&said, "es").unwrap();
        assert_eq!(owed_at(None, &said), Some(("en", ENGLISH_CHANGED)));
        record(&said, "en").unwrap();
        assert_eq!(owed_at(None, &said), None);
        assert_eq!(fs::read_to_string(&said).unwrap(), "en\n");
    }
}
