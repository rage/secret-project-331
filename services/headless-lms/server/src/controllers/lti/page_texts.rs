//! The texts of the protocol endpoints' own pages in six languages, because the backend cannot read the
//! frontend's translations.

use actix_web::http::header::ACCEPT_LANGUAGE;

use crate::prelude::*;

/// Must match `LANGUAGE_COOKIE_KEY` of the frontend.
const LANGUAGE_COOKIE: &str = "selected-language";

/// Plain texts, so nothing in them is HTML.
#[derive(Debug, PartialEq, Eq)]
pub struct PageTexts {
    pub language: &'static str,
    pub is_right_to_left: bool,
    pub title: &'static str,
    pub error_code: &'static str,
    pub reference: &'static str,
    pub back: &'static str,
    pub sign_in: &'static str,
    pub expired: &'static str,
    pub platform_refused: &'static str,
    pub not_connected: &'static str,
    pub content: &'static str,
    pub account: &'static str,
    pub invalid_request: &'static str,
    pub too_many_requests: &'static str,
    pub internal: &'static str,
    pub cookie_lost: &'static str,
    pub too_many_items: &'static str,
    pub not_signed_in: &'static str,
    pub tool_not_available: &'static str,
    pub opens_in_new_window: &'static str,
    pub open_in_new_window: &'static str,
    pub reload_course: &'static str,
    pub choose_content: &'static str,
    pub choose_explanation: &'static str,
    pub choosing: &'static str,
    pub pop_up_blocked: &'static str,
    pub reopen_page: &'static str,
    pub selection_received: &'static str,
    pub nothing_selected: &'static str,
    pub close_page: &'static str,
    pub outside_editor: &'static str,
}

impl PageTexts {
    /// The texts in the language that the user chose on our site or, as in another site's frame, where that
    /// is not known, prefers in the browser.
    pub fn of(request: &HttpRequest) -> &'static Self {
        let chosen = request.cookie(LANGUAGE_COOKIE);
        let preferred = request
            .headers()
            .get(ACCEPT_LANGUAGE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default();
        chosen
            .as_ref()
            .and_then(|cookie| Self::in_language(cookie.value()))
            // Browsers list the languages from the most to the least preferred.
            .or_else(|| preferred.split([',', ';']).find_map(Self::in_language))
            .unwrap_or(&ENGLISH)
    }

    fn in_language(code: &str) -> Option<&'static Self> {
        let language = code.trim().split(['-', '_']).next()?.to_lowercase();
        let language = match language.as_str() {
            "nb" | "nn" => "no",
            language => language,
        };
        ALL.into_iter().find(|texts| texts.language == language)
    }
}

static ALL: [&PageTexts; 6] = [
    &ARABIC, &ENGLISH, &FINNISH, &NORWEGIAN, &SWEDISH, &UKRAINIAN,
];

/// For a page that no request is known for.
pub static ENGLISH: PageTexts = PageTexts {
    language: "en",
    is_right_to_left: false,
    title: "This could not be opened",
    error_code: "Error code",
    reference: "Reference",
    back: "Back to the platform",
    sign_in: "Sign in",
    expired: "This link was already used or has expired. Go back to where you came from and open it again.",
    platform_refused: "The platform did not let this through. Log in to it again and open the link once more.",
    not_connected: "The two systems are not connected to each other. Contact the person responsible for the course or the platform's administrator.",
    content: "The content does not exist or is not available from here. Contact the person responsible for the course.",
    account: "You are signed in with a different account than the one this link belongs to.",
    invalid_request: "The request from the other system was not valid. Try again, and contact the person responsible for the course or the platform's administrator if it keeps happening.",
    too_many_requests: "There were too many requests. Wait a few minutes and try again.",
    internal: "Something went wrong on our side. Try again in a few minutes.",
    cookie_lost: "This browser did not keep the cookie that opening the link needs. Go back to where you came from and open the link again in a new window.",
    too_many_items: "Too many items were selected. Select only one for an exercise or for content that already exists, and at most 50 for a page. Close this and select the content again.",
    not_signed_in: "You are not signed in. Sign in, then come back here and open the tool again.",
    tool_not_available: "This tool is not available in this course. An administrator has to add it.",
    opens_in_new_window: "This content opens in a new window.",
    open_in_new_window: "Open in a new window",
    reload_course: "If the button no longer works, reload the course page and try again.",
    choose_content: "Choose content",
    choose_explanation: "You choose the content in a new window. Keep this page open: it adds what you choose.",
    choosing: "Waiting for you to choose in the other window.",
    pop_up_blocked: "The browser blocked the new window. Allow pop-ups for this site and press the button again.",
    reopen_page: "If the button no longer works, close this page and open it again.",
    selection_received: "The selection was received.",
    nothing_selected: "Nothing was selected.",
    close_page: "You can close this.",
    outside_editor: "The editor did not get the selection, because this window is not inside it. Close this window, reload the editor and check the content, or select it again.",
};

static ARABIC: PageTexts = PageTexts {
    language: "ar",
    is_right_to_left: true,
    title: "تعذّر الفتح",
    error_code: "رمز الخطأ",
    reference: "الرقم المرجعي",
    back: "العودة إلى المنصة",
    sign_in: "تسجيل الدخول",
    expired: "استُخدم هذا الرابط من قبل أو انتهت صلاحيته. ارجع إلى المكان الذي أتيت منه وافتحه مرة أخرى.",
    platform_refused: "لم تسمح المنصة بالمرور. سجّل الدخول إليها مجددًا وافتح الرابط مرة أخرى.",
    not_connected: "النظامان غير متصلين أحدهما بالآخر. تواصل مع المسؤول عن المقرر أو مع مسؤول المنصة.",
    content: "المحتوى غير موجود أو لا يمكن فتحه من هنا. تواصل مع المسؤول عن المقرر.",
    account: "لقد سجّلت الدخول بحساب غير الحساب الذي يخصه هذا الرابط.",
    invalid_request: "أرسل النظام الآخر طلبًا غير صالح. حاول مرة أخرى، وتواصل مع المسؤول عن المقرر أو مع مسؤول المنصة إذا تكرر ذلك.",
    too_many_requests: "وردت طلبات كثيرة جدًا. انتظر بضع دقائق ثم حاول مرة أخرى.",
    internal: "حدث خطأ من جانبنا. حاول مرة أخرى بعد بضع دقائق.",
    cookie_lost: "لم يحتفظ المتصفح بملف تعريف الارتباط اللازم لفتح الرابط. ارجع إلى المكان الذي أتيت منه وافتح الرابط مرة أخرى في نافذة جديدة.",
    too_many_items: "تم اختيار عناصر كثيرة جدًا. اختر عنصرًا واحدًا فقط لتمرين أو لمحتوى موجود من قبل، و50 عنصرًا على الأكثر لصفحة. أغلق هذه النافذة واختر المحتوى مرة أخرى.",
    not_signed_in: "لم تسجّل الدخول. سجّل الدخول، ثم ارجع إلى هنا وافتح الأداة مرة أخرى.",
    tool_not_available: "هذه الأداة غير متاحة في هذا المقرر. يجب أن يضيفها أحد المسؤولين.",
    opens_in_new_window: "يُفتح هذا المحتوى في نافذة جديدة.",
    open_in_new_window: "فتح في نافذة جديدة",
    reload_course: "إذا لم يعد الزر يعمل، فأعد تحميل صفحة المقرر وحاول مرة أخرى.",
    choose_content: "اختيار المحتوى",
    choose_explanation: "تختار المحتوى في نافذة جديدة. أبقِ هذه الصفحة مفتوحة، فهي تضيف ما تختاره.",
    choosing: "في انتظار اختيارك في النافذة الأخرى.",
    pop_up_blocked: "حظر المتصفح النافذة الجديدة. اسمح بالنوافذ المنبثقة لهذا الموقع واضغط على الزر مرة أخرى.",
    reopen_page: "إذا لم يعد الزر يعمل، فأغلق هذه الصفحة وافتحها من جديد.",
    selection_received: "تم استلام الاختيار.",
    nothing_selected: "لم يتم اختيار أي شيء.",
    close_page: "يمكنك إغلاق هذه الصفحة.",
    outside_editor: "لم يستلم المحرر الاختيار لأن هذه النافذة ليست بداخله. أغلق هذه النافذة وأعد تحميل المحرر وتحقق من المحتوى، أو اختره مرة أخرى.",
};

static FINNISH: PageTexts = PageTexts {
    language: "fi",
    is_right_to_left: false,
    title: "Avaaminen ei onnistunut",
    error_code: "Virhekoodi",
    reference: "Viitetunnus",
    back: "Takaisin alustalle",
    sign_in: "Kirjaudu sisään",
    expired: "Tämä linkki on jo käytetty tai vanhentunut. Palaa sinne, mistä tulit, ja avaa se uudelleen.",
    platform_refused: "Alusta ei päästänyt tätä läpi. Kirjaudu alustalle uudelleen ja avaa linkki vielä kerran.",
    not_connected: "Järjestelmiä ei ole yhdistetty toisiinsa. Ota yhteyttä kurssin vastuuhenkilöön tai alustan ylläpitäjään.",
    content: "Sisältöä ei ole olemassa tai sitä ei voi avata täältä. Ota yhteyttä kurssin vastuuhenkilöön.",
    account: "Olet kirjautunut eri tilillä kuin sillä, jolle tämä linkki kuuluu.",
    invalid_request: "Toinen järjestelmä lähetti virheellisen pyynnön. Yritä uudelleen ja ota yhteyttä kurssin vastuuhenkilöön tai alustan ylläpitäjään, jos ongelma toistuu.",
    too_many_requests: "Pyyntöjä oli liikaa. Odota muutama minuutti ja yritä uudelleen.",
    internal: "Meillä meni jokin vikaan. Yritä uudelleen muutaman minuutin kuluttua.",
    cookie_lost: "Selain ei säilyttänyt evästettä, jota linkin avaaminen tarvitsee. Palaa sinne, mistä tulit, ja avaa linkki uudelleen uudessa ikkunassa.",
    too_many_items: "Valitsit liian monta kohdetta. Valitse tehtävään tai jo olemassa olevaan sisältöön vain yksi ja sivulle enintään 50. Sulje tämä ja valitse sisältö uudelleen.",
    not_signed_in: "Et ole kirjautunut sisään. Kirjaudu sisään, palaa sitten tänne ja avaa työkalu uudelleen.",
    tool_not_available: "Tämä työkalu ei ole käytettävissä tällä kurssilla. Ylläpitäjän täytyy lisätä se.",
    opens_in_new_window: "Tämä sisältö avautuu uuteen ikkunaan.",
    open_in_new_window: "Avaa uudessa ikkunassa",
    reload_course: "Jos painike ei enää toimi, lataa kurssisivu uudelleen ja yritä sitten uudestaan.",
    choose_content: "Valitse sisältö",
    choose_explanation: "Valitset sisällön uudessa ikkunassa. Pidä tämä sivu auki: se lisää valitsemasi sisällön.",
    choosing: "Odotetaan, että teet valinnan toisessa ikkunassa.",
    pop_up_blocked: "Selain esti uuden ikkunan. Salli ponnahdusikkunat tälle sivustolle ja paina painiketta uudelleen.",
    reopen_page: "Jos painike ei enää toimi, sulje tämä sivu ja avaa se uudelleen.",
    selection_received: "Valinta vastaanotettiin.",
    nothing_selected: "Mitään ei valittu.",
    close_page: "Voit sulkea tämän.",
    outside_editor: "Editori ei saanut valintaa, koska tämä ikkuna ei ole sen sisällä. Sulje tämä ikkuna, lataa editori uudelleen ja tarkista sisältö tai valitse se uudelleen.",
};

static NORWEGIAN: PageTexts = PageTexts {
    language: "no",
    is_right_to_left: false,
    title: "Dette kunne ikke åpnes",
    error_code: "Feilkode",
    reference: "Referanse",
    back: "Tilbake til plattformen",
    sign_in: "Logg inn",
    expired: "Lenken er allerede brukt eller har utløpt. Gå tilbake dit du kom fra, og åpne den på nytt.",
    platform_refused: "Plattformen slapp ikke dette gjennom. Logg inn på den igjen og åpne lenken en gang til.",
    not_connected: "Systemene er ikke koblet til hverandre. Kontakt den som er ansvarlig for kurset, eller plattformens administrator.",
    content: "Innholdet finnes ikke eller kan ikke åpnes herfra. Kontakt den som er ansvarlig for kurset.",
    account: "Du er logget inn med en annen konto enn den lenken tilhører.",
    invalid_request: "Det andre systemet sendte en ugyldig forespørsel. Prøv igjen, og kontakt den som er ansvarlig for kurset, eller plattformens administrator hvis det fortsetter.",
    too_many_requests: "Det kom for mange forespørsler. Vent noen minutter og prøv igjen.",
    internal: "Noe gikk galt hos oss. Prøv igjen om noen minutter.",
    cookie_lost: "Nettleseren beholdt ikke informasjonskapselen som trengs for å åpne lenken. Gå tilbake dit du kom fra, og åpne lenken på nytt i et nytt vindu.",
    too_many_items: "For mange elementer ble valgt. Velg bare ett for en oppgave eller for innhold som allerede finnes, og høyst 50 for en side. Lukk dette og velg innholdet på nytt.",
    not_signed_in: "Du er ikke logget inn. Logg inn, kom deretter tilbake hit og åpne verktøyet på nytt.",
    tool_not_available: "Dette verktøyet er ikke tilgjengelig i kurset. En administrator må legge det til.",
    opens_in_new_window: "Innholdet åpnes i et nytt vindu.",
    open_in_new_window: "Åpne i et nytt vindu",
    reload_course: "Hvis knappen ikke lenger virker, last inn kurssiden på nytt og prøv igjen.",
    choose_content: "Velg innhold",
    choose_explanation: "Du velger innholdet i et nytt vindu. Hold denne siden åpen: Den legger til det du velger.",
    choosing: "Venter på at du skal velge i det andre vinduet.",
    pop_up_blocked: "Nettleseren blokkerte det nye vinduet. Tillat popup-vinduer for dette nettstedet og trykk på knappen igjen.",
    reopen_page: "Hvis knappen ikke lenger virker, lukk denne siden og åpne den på nytt.",
    selection_received: "Valget er mottatt.",
    nothing_selected: "Ingenting ble valgt.",
    close_page: "Du kan lukke dette.",
    outside_editor: "Redigeringsprogrammet fikk ikke valget, fordi dette vinduet ikke er inni det. Lukk vinduet, last inn redigeringsprogrammet på nytt og kontroller innholdet, eller velg det på nytt.",
};

static SWEDISH: PageTexts = PageTexts {
    language: "sv",
    is_right_to_left: false,
    title: "Det gick inte att öppna",
    error_code: "Felkod",
    reference: "Referens",
    back: "Tillbaka till plattformen",
    sign_in: "Logga in",
    expired: "Länken har redan använts eller gått ut. Gå tillbaka dit du kom från och öppna den igen.",
    platform_refused: "Plattformen släppte inte igenom detta. Logga in på den igen och öppna länken en gång till.",
    not_connected: "Systemen är inte anslutna till varandra. Kontakta den som ansvarar för kursen eller plattformens administratör.",
    content: "Innehållet finns inte eller kan inte öppnas härifrån. Kontakta den som ansvarar för kursen.",
    account: "Du är inloggad med ett annat konto än det som länken hör till.",
    invalid_request: "Det andra systemet skickade en ogiltig begäran. Försök igen och kontakta den som ansvarar för kursen eller plattformens administratör om det fortsätter.",
    too_many_requests: "Det kom för många förfrågningar. Vänta några minuter och försök igen.",
    internal: "Något gick fel hos oss. Försök igen om några minuter.",
    cookie_lost: "Webbläsaren sparade inte den kaka som behövs för att öppna länken. Gå tillbaka dit du kom från och öppna länken igen i ett nytt fönster.",
    too_many_items: "För många objekt valdes. Välj bara ett för en uppgift eller för innehåll som redan finns, och högst 50 för en sida. Stäng det här och välj innehållet igen.",
    not_signed_in: "Du är inte inloggad. Logga in, kom sedan tillbaka hit och öppna verktyget igen.",
    tool_not_available: "Det här verktyget är inte tillgängligt på kursen. En administratör måste lägga till det.",
    opens_in_new_window: "Innehållet öppnas i ett nytt fönster.",
    open_in_new_window: "Öppna i ett nytt fönster",
    reload_course: "Om knappen inte längre fungerar, ladda om kurssidan och försök igen.",
    choose_content: "Välj innehåll",
    choose_explanation: "Du väljer innehållet i ett nytt fönster. Håll den här sidan öppen: den lägger till det du väljer.",
    choosing: "Väntar på att du ska välja i det andra fönstret.",
    pop_up_blocked: "Webbläsaren blockerade det nya fönstret. Tillåt popupfönster för den här webbplatsen och tryck på knappen igen.",
    reopen_page: "Om knappen inte längre fungerar, stäng den här sidan och öppna den igen.",
    selection_received: "Valet har tagits emot.",
    nothing_selected: "Inget valdes.",
    close_page: "Du kan stänga det här.",
    outside_editor: "Redigeraren fick inte valet, eftersom det här fönstret inte finns inuti den. Stäng fönstret, ladda om redigeraren och kontrollera innehållet, eller välj det igen.",
};

static UKRAINIAN: PageTexts = PageTexts {
    language: "uk",
    is_right_to_left: false,
    title: "Не вдалося відкрити",
    error_code: "Код помилки",
    reference: "Ідентифікатор звернення",
    back: "Повернутися на платформу",
    sign_in: "Увійти",
    expired: "Це посилання вже використано, або його термін дії минув. Поверніться туди, звідки ви прийшли, і відкрийте його знову.",
    platform_refused: "Платформа не пропустила цей запит. Увійдіть на неї знову та відкрийте посилання ще раз.",
    not_connected: "Ці дві системи не під’єднані одна до одної. Зверніться до відповідального за курс або до адміністратора платформи.",
    content: "Вміст не існує, або його не можна відкрити звідси. Зверніться до відповідального за курс.",
    account: "Ви увійшли не з тим обліковим записом, якому належить це посилання.",
    invalid_request: "Інша система надіслала недійсний запит. Спробуйте ще раз, а якщо помилка повторюється, зверніться до відповідального за курс або до адміністратора платформи.",
    too_many_requests: "Було забагато запитів. Зачекайте кілька хвилин і спробуйте ще раз.",
    internal: "Щось пішло не так на нашому боці. Спробуйте ще раз за кілька хвилин.",
    cookie_lost: "Браузер не зберіг файл cookie, потрібний для відкриття посилання. Поверніться туди, звідки ви прийшли, і відкрийте посилання знову в новому вікні.",
    too_many_items: "Вибрано забагато елементів. Для вправи або наявного вмісту виберіть лише один, а для сторінки — не більше 50. Закрийте це вікно та виберіть вміст знову.",
    not_signed_in: "Ви не увійшли. Увійдіть, потім поверніться сюди та відкрийте інструмент знову.",
    tool_not_available: "Цей інструмент недоступний у цьому курсі. Його має додати адміністратор.",
    opens_in_new_window: "Цей вміст відкривається в новому вікні.",
    open_in_new_window: "Відкрити в новому вікні",
    reload_course: "Якщо кнопка більше не працює, перезавантажте сторінку курсу та спробуйте ще раз.",
    choose_content: "Вибрати вміст",
    choose_explanation: "Ви вибираєте вміст у новому вікні. Не закривайте цю сторінку: вона додасть те, що ви виберете.",
    choosing: "Очікуємо, доки ви зробите вибір в іншому вікні.",
    pop_up_blocked: "Браузер заблокував нове вікно. Дозвольте спливні вікна для цього сайту та натисніть кнопку ще раз.",
    reopen_page: "Якщо кнопка більше не працює, закрийте цю сторінку та відкрийте її знову.",
    selection_received: "Вибір отримано.",
    nothing_selected: "Нічого не вибрано.",
    close_page: "Це вікно можна закрити.",
    outside_editor: "Редактор не отримав ваш вибір, бо це вікно відкрито не в ньому. Закрийте це вікно, перезавантажте редактор і перевірте вміст або виберіть його знову.",
};

#[cfg(test)]
mod tests {
    use actix_web::cookie::Cookie;
    use actix_web::test::TestRequest;

    use super::*;

    #[test]
    fn the_language_is_the_chosen_one_or_the_browsers() {
        for (chosen, preferred, language) in [
            (None, "", "en"),
            (None, "fi-FI,fi;q=0.9,en;q=0.8", "fi"),
            (None, "et, sv;q=0.7, en;q=0.3", "sv"),
            (None, "nb-NO", "no"),
            (None, "et", "en"),
            (Some("uk"), "fi", "uk"),
            (Some("en-US"), "fi", "en"),
            (Some("xx"), "ar", "ar"),
        ] {
            let mut request = TestRequest::get().insert_header((ACCEPT_LANGUAGE, preferred));
            if let Some(chosen) = chosen {
                request = request.cookie(Cookie::new(LANGUAGE_COOKIE, chosen));
            }
            let texts = PageTexts::of(&request.to_http_request());
            assert_eq!(texts.language, language, "{chosen:?} {preferred}");
        }
    }
}
