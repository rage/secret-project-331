//! The notice in six languages, because the backend cannot read the frontend's translations.

use crate::tool::targets::in_course::primary_language;

/// `{tool}` and `{operator}` stand for names.
#[derive(Debug, PartialEq, Eq)]
pub struct NoticeTexts {
    pub language: &'static str,
    pub is_right_to_left: bool,
    pub title: &'static str,
    pub operator: &'static str,
    pub operator_unknown: &'static str,
    /// Only for learners: it is a teacher who opens a content picker.
    pub ask_teacher: &'static str,
    pub receives: &'static str,
    pub random_id: &'static str,
    pub role: &'static str,
    pub course: &'static str,
    pub link: &'static str,
    pub name: &'static str,
    pub email: &'static str,
    pub no_personal_data: &'static str,
    pub privacy_policy: &'static str,
    pub privacy_policy_unknown: &'static str,
    pub opens_on_continue: &'static str,
    /// Not for a content picker, which opens in a dialog.
    pub leave_page: &'static str,
    pub continue_button: &'static str,
}

impl NoticeTexts {
    /// The texts for a language code such as `fi` or `en-US`.
    pub fn for_language(code: &str) -> &'static Self {
        let language = base_language(code);
        ALL.iter()
            .find(|texts| texts.language == language)
            .unwrap_or(&ENGLISH)
    }
}

/// The language of a code such as `en-US`, as the texts name it.
fn base_language(code: &str) -> String {
    let language = primary_language(code);
    match language.as_str() {
        "nb" | "nn" => "no".to_string(),
        _ => language,
    }
}

const ENGLISH: NoticeTexts = NoticeTexts {
    language: "en",
    is_right_to_left: false,
    title: "Before you open {tool}",
    operator: "{tool} is an external tool run by {operator}.",
    operator_unknown: "{tool} is an external tool. We have no information about who runs it.",
    ask_teacher: "Ask your teacher if you want to know.",
    receives: "When you open the tool, it receives:",
    random_id: "a random id made for this tool, the same each time you open it",
    role: "your role in the course, such as student or teacher",
    course: "the course's name and other details of the course",
    link: "the title of the link you open and the address of its page",
    name: "your name",
    email: "your email address",
    no_personal_data: "It does not receive your name or email address.",
    privacy_policy: "Privacy policy of the tool",
    privacy_policy_unknown: "We have no link to the tool's privacy policy.",
    opens_on_continue: "The tool does not open until you press Continue.",
    leave_page: "If you do not want to open it, leave this page.",
    continue_button: "Continue",
};

static ALL: [NoticeTexts; 6] = [
    NoticeTexts {
        language: "ar",
        is_right_to_left: true,
        title: "قبل أن تفتح {tool}",
        operator: "{tool} أداة خارجية تديرها جهة {operator}.",
        operator_unknown: "{tool} أداة خارجية. ليست لدينا معلومات عن الجهة التي تديرها.",
        ask_teacher: "اسأل معلمك إذا أردت أن تعرف.",
        receives: "عندما تفتح الأداة، فإنها تتلقى:",
        random_id: "معرّفًا عشوائيًا أُنشئ لهذه الأداة، وهو نفسه في كل مرة تفتحها",
        role: "دورك في الدورة، مثل طالب أو معلم",
        course: "اسم الدورة وتفاصيل أخرى عنها",
        link: "عنوان الرابط الذي تفتحه وعنوان صفحته على الويب",
        name: "اسمك",
        email: "عنوان بريدك الإلكتروني",
        no_personal_data: "لا تتلقى الأداة اسمك ولا عنوان بريدك الإلكتروني.",
        privacy_policy: "سياسة الخصوصية الخاصة بالأداة",
        privacy_policy_unknown: "ليس لدينا رابط إلى سياسة الخصوصية الخاصة بالأداة.",
        opens_on_continue: "لا تُفتح الأداة إلا بعد أن تضغط على «متابعة».",
        leave_page: "إذا كنت لا تريد فتحها، فغادر هذه الصفحة.",
        continue_button: "متابعة",
    },
    ENGLISH,
    NoticeTexts {
        language: "fi",
        is_right_to_left: false,
        title: "Ennen kuin avaat työkalun {tool}",
        operator: "{tool} on ulkoinen työkalu, jota ylläpitää {operator}.",
        operator_unknown: "{tool} on ulkoinen työkalu. Meillä ei ole tietoa siitä, kuka sitä ylläpitää.",
        ask_teacher: "Kysy opettajaltasi, jos haluat tietää.",
        receives: "Kun avaat työkalun, se saa:",
        random_id: "tälle työkalulle luodun satunnaisen tunnisteen, joka on joka avauskerralla sama",
        role: "roolisi kurssilla, esimerkiksi opiskelija tai opettaja",
        course: "kurssin nimen ja muita kurssin tietoja",
        link: "avaamasi linkin otsikon ja sen sivun osoitteen",
        name: "nimesi",
        email: "sähköpostiosoitteesi",
        no_personal_data: "Se ei saa nimeäsi eikä sähköpostiosoitettasi.",
        privacy_policy: "Työkalun tietosuojaseloste",
        privacy_policy_unknown: "Meillä ei ole linkkiä työkalun tietosuojaselosteeseen.",
        opens_on_continue: "Työkalu avautuu vasta, kun painat Jatka.",
        leave_page: "Jos et halua avata sitä, poistu tältä sivulta.",
        continue_button: "Jatka",
    },
    NoticeTexts {
        language: "no",
        is_right_to_left: false,
        title: "Før du åpner {tool}",
        operator: "{tool} er et eksternt verktøy som drives av {operator}.",
        operator_unknown: "{tool} er et eksternt verktøy. Vi har ingen informasjon om hvem som driver det.",
        ask_teacher: "Spør læreren din hvis du vil vite det.",
        receives: "Når du åpner verktøyet, mottar det:",
        random_id: "en tilfeldig ID laget for dette verktøyet, den samme hver gang du åpner det",
        role: "rollen din i kurset, for eksempel student eller lærer",
        course: "navnet på kurset og andre opplysninger om kurset",
        link: "tittelen på lenken du åpner, og adressen til siden den er på",
        name: "navnet ditt",
        email: "e-postadressen din",
        no_personal_data: "Det mottar ikke navnet ditt eller e-postadressen din.",
        privacy_policy: "Verktøyets personvernerklæring",
        privacy_policy_unknown: "Vi har ingen lenke til verktøyets personvernerklæring.",
        opens_on_continue: "Verktøyet åpnes først når du trykker på Fortsett.",
        leave_page: "Hvis du ikke vil åpne det, kan du forlate denne siden.",
        continue_button: "Fortsett",
    },
    NoticeTexts {
        language: "sv",
        is_right_to_left: false,
        title: "Innan du öppnar {tool}",
        operator: "{tool} är ett externt verktyg som drivs av {operator}.",
        operator_unknown: "{tool} är ett externt verktyg. Vi har ingen information om vem som driver det.",
        ask_teacher: "Fråga din lärare om du vill veta.",
        receives: "När du öppnar verktyget får det:",
        random_id: "ett slumpmässigt id som skapats för detta verktyg och som är detsamma varje gång du öppnar det",
        role: "din roll i kursen, till exempel studerande eller lärare",
        course: "kursens namn och andra uppgifter om kursen",
        link: "titeln på länken du öppnar och adressen till dess sida",
        name: "ditt namn",
        email: "din e-postadress",
        no_personal_data: "Det får inte ditt namn eller din e-postadress.",
        privacy_policy: "Verktygets integritetspolicy",
        privacy_policy_unknown: "Vi har ingen länk till verktygets integritetspolicy.",
        opens_on_continue: "Verktyget öppnas först när du trycker på Fortsätt.",
        leave_page: "Om du inte vill öppna det kan du lämna den här sidan.",
        continue_button: "Fortsätt",
    },
    NoticeTexts {
        language: "uk",
        is_right_to_left: false,
        title: "Перш ніж відкрити {tool}",
        operator: "{tool} — це зовнішній інструмент, яким керує {operator}.",
        operator_unknown: "{tool} — це зовнішній інструмент. Ми не маємо інформації про те, хто ним керує.",
        ask_teacher: "Якщо хочете дізнатися, запитайте викладача.",
        receives: "Коли ви відкриваєте інструмент, він отримує:",
        random_id: "випадковий ідентифікатор, створений для цього інструмента, однаковий щоразу, коли ви його відкриваєте",
        role: "вашу роль у курсі, наприклад студент або викладач",
        course: "назву курсу та інші відомості про курс",
        link: "назву посилання, яке ви відкриваєте, та адресу його сторінки",
        name: "ваше ім’я",
        email: "вашу адресу електронної пошти",
        no_personal_data: "Він не отримує вашого імені чи адреси електронної пошти.",
        privacy_policy: "Політика конфіденційності інструмента",
        privacy_policy_unknown: "Ми не маємо посилання на політику конфіденційності інструмента.",
        opens_on_continue: "Інструмент не відкриється, доки ви не натиснете «Продовжити».",
        leave_page: "Якщо ви не хочете його відкривати, залиште цю сторінку.",
        continue_button: "Продовжити",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_is_found_and_others_get_english() {
        for texts in &ALL {
            assert_eq!(NoticeTexts::for_language(texts.language), texts);
            assert!(texts.title.contains("{tool}"));
            assert!(texts.operator.contains("{tool}") && texts.operator.contains("{operator}"));
            assert!(texts.operator_unknown.contains("{tool}"));
        }
        for (code, language) in [
            ("fi-FI", "fi"),
            ("sv_SE", "sv"),
            ("nb", "no"),
            ("EN-us", "en"),
            ("et", "en"),
            ("", "en"),
        ] {
            assert_eq!(NoticeTexts::for_language(code).language, language, "{code}");
        }
    }
}
