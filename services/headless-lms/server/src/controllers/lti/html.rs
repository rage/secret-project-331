//! The HTML pages the protocol endpoints answer with. Served from here because Next.js pages carry
//! `form-action 'self'` and cannot post to another origin.

use actix_web::http::{
    StatusCode,
    header::{CACHE_CONTROL, CONTENT_SECURITY_POLICY, ContentType, HeaderValue, REFERRER_POLICY},
};
use headless_lms_lti::LtiErrorCode;
use headless_lms_lti::platform::notice::{Notice, NoticeTexts};
use headless_lms_lti::protocol::error_code::LtiProblem;
use headless_lms_lti::tool::linking::ReturnUrl;
use headless_lms_utils::strings::escape_html;
use secrecy::{ExposeSecret, SecretString};

use super::page_texts::{self, PageTexts};
use crate::prelude::*;

const ENGLISH: &str = "en";
/// Of every page that is served from here.
pub(super) const STYLE: &str = "body{font-family:system-ui,sans-serif;line-height:1.5;color:#1a2333;max-width:36rem;margin:2rem auto;padding:0 1rem}\
h1{font-size:1.5rem;line-height:1.3}a{color:#1f6964}\
button{font:inherit;font-weight:600;color:#fff;background:#1f6964;border:0;border-radius:.5rem;padding:.625rem 1.125rem;cursor:pointer}\
code{font:inherit;overflow-wrap:anywhere}";

const POST_FORM_SCRIPT: &str = "HTMLFormElement.prototype.submit.call(document.forms[0])";

/// A page that posts `fields` to `action` as soon as it loads, with a button for browsers without
/// scripts. Escapes everything it is given; an `action` that is not HTTP(S) gets the error page.
pub fn auto_submit_form(action: &Url, fields: &[(&str, &str)]) -> HttpResponse {
    // A `javascript:` action would run in this origin.
    if !matches!(action.scheme(), "https" | "http") {
        return error_page(&page_texts::ENGLISH, LtiErrorCode::InternalError, None);
    }
    let inputs = hidden_inputs(fields.iter().copied());
    // `form.submit` would be the input if a field were named `submit`, so call the prototype's.
    let body = format!(
        r#"<form method="post" action="{}">{inputs}<p>If nothing happens, press the button.</p><button>Continue</button></form>
<script>{POST_FORM_SCRIPT}</script>"#,
        escape_html(action.as_str())
    );
    page(StatusCode::OK, ENGLISH, "Continue", &body)
}

/// What a tool receives. `launch` is where the button posts and its code; without it, no button.
/// Only our own pages may frame it, so that no other site can trick the user into pressing it.
pub fn notice_page(notice: &Notice, launch: Option<(&str, &SecretString)>) -> HttpResponse {
    let texts = NoticeTexts::for_language(&notice.language);
    let tool = escape_html(&notice.tool_name);
    let title = texts.title.replace("{tool}", &tool);
    let content = notice.content;
    // Only a content picker is opened from no link.
    let for_learner = |text: &str| {
        if content.shows_link {
            format!(" {text}")
        } else {
            String::new()
        }
    };
    let operator = match &notice.operator_name {
        // The names come from the tool: one that holds a placeholder must not be filled in again.
        Some(name) => fill(
            texts.operator,
            &[("{tool}", &tool), ("{operator}", &escape_html(name))],
        ),
        None => {
            fill(texts.operator_unknown, &[("{tool}", &tool)]) + &for_learner(texts.ask_teacher)
        }
    };
    let items: String = [
        (true, texts.random_id),
        (true, texts.role),
        (true, texts.course),
        (content.shows_link, texts.link),
        (content.shows_name, texts.name),
        (content.shows_email, texts.email),
    ]
    .iter()
    .filter(|(is_shown, _)| *is_shown)
    .map(|(_, text)| format!("<li>{text}</li>"))
    .collect();
    let policy = match &notice.privacy_policy_url {
        Some(url) => format!(
            r#"<a href="{}" target="_blank" rel="noopener noreferrer">{}</a>"#,
            escape_html(url.as_str()),
            texts.privacy_policy
        ),
        None => texts.privacy_policy_unknown.to_string(),
    };
    let mut body = format!(
        "<h1>{title}</h1>\n<p>{operator}</p>\n<p>{}</p>\n<ul>{items}</ul>\n",
        texts.receives
    );
    if !content.shows_name && !content.shows_email {
        body += &format!("<p>{}</p>\n", texts.no_personal_data);
    }
    body += &format!("<p>{policy}</p>");
    if let Some((action, code)) = launch {
        body += &format!(
            r#"
<p>{}{}</p>
<form method="post" action="{}"><input type="hidden" name="code" value="{}"><button>{}</button></form>"#,
            texts.opens_on_continue,
            for_learner(texts.leave_page),
            escape_html(action),
            escape_html(code.expose_secret()),
            texts.continue_button
        );
    }
    let language = language_attributes(texts.language, texts.is_right_to_left);
    let mut response = page(StatusCode::OK, &language, &title, &body);
    response.headers_mut().insert(
        CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("frame-ancestors 'self'"),
    );
    response
}

/// The value of `lang`, which also ends it and adds `dir` for a right-to-left language.
pub(super) fn language_attributes(language: &str, is_right_to_left: bool) -> String {
    if is_right_to_left {
        format!(r#"{language}" dir="rtl"#)
    } else {
        language.to_string()
    }
}

/// Puts values into a text in one pass, so that a value is never read as a placeholder.
fn fill(text: &str, values: &[(&str, &str)]) -> String {
    let mut filled = String::new();
    let mut rest = text;
    while let Some((at, placeholder, value)) = values
        .iter()
        .filter_map(|(placeholder, value)| Some((rest.find(placeholder)?, *placeholder, *value)))
        .min()
    {
        filled += &rest[..at];
        filled += value;
        rest = &rest[at + placeholder.len()..];
    }
    filled + rest
}

/// The page for a refused launch: what went wrong, the code, and the `lti_launches` id to give to
/// support.
pub fn error_page(
    texts: &PageTexts,
    code: LtiErrorCode,
    reference_id: Option<Uuid>,
) -> HttpResponse {
    error_page_with_return(texts, code, reference_id, None)
}

/// [`error_page`] with a link back to the platform.
pub fn error_page_with_return(
    texts: &PageTexts,
    code: LtiErrorCode,
    reference_id: Option<Uuid>,
    return_url: Option<&ReturnUrl>,
) -> HttpResponse {
    let back = return_url
        .map(|url| {
            format!(
                "\n<p><a href=\"{}\">{}</a></p>",
                escape_html(url.as_str()),
                escape_html(texts.back)
            )
        })
        .unwrap_or_default();
    let status = match code {
        LtiErrorCode::InternalError => StatusCode::INTERNAL_SERVER_ERROR,
        LtiErrorCode::TooManyRequests => StatusCode::TOO_MANY_REQUESTS,
        _ => StatusCode::BAD_REQUEST,
    };
    let reference = reference_id
        .map(|id| format!("<br>{}: <code>{id}</code>", escape_html(texts.reference)))
        .unwrap_or_default();
    // In a new window, because the page may be in a frame on a page with unsaved work.
    let sign_in = match code {
        LtiErrorCode::NotSignedIn => format!(
            r#"<p><a href="/login" target="_blank" rel="noopener">{}</a></p>"#,
            escape_html(texts.sign_in)
        ),
        _ => String::new(),
    };
    let title = escape_html(texts.title);
    let body = format!(
        "<h1>{title}</h1>\n<p>{}</p>{sign_in}\n<p>{}: <code>{code}</code>{reference}</p>{back}",
        escape_html(explanation(texts, code)),
        escape_html(texts.error_code)
    );
    let language = language_attributes(texts.language, texts.is_right_to_left);
    page(status, &language, &title, &body)
}

/// What the user can do about it. Four codes have a text of their own; the others share that of their
/// problem.
fn explanation(texts: &PageTexts, code: LtiErrorCode) -> &'static str {
    match code {
        LtiErrorCode::StateMismatch => texts.cookie_lost,
        LtiErrorCode::TooManyItems => texts.too_many_items,
        LtiErrorCode::NotSignedIn => texts.not_signed_in,
        LtiErrorCode::ToolNotAvailable => texts.tool_not_available,
        _ => match code.problem() {
            LtiProblem::Expired => texts.expired,
            LtiProblem::PlatformRefused => texts.platform_refused,
            LtiProblem::NotConnected => texts.not_connected,
            LtiProblem::Content => texts.content,
            LtiProblem::Account => texts.account,
            LtiProblem::InvalidRequest => texts.invalid_request,
            LtiProblem::TooManyRequests => texts.too_many_requests,
            LtiProblem::Internal => texts.internal,
        },
    }
}

/// `title` and `body` are HTML. Never cached, because a form can carry a signed token. `no-referrer` would
/// turn the `Origin` of the form posts into `null`.
fn page(status: StatusCode, language: &str, title: &str, body: &str) -> HttpResponse {
    HttpResponse::build(status)
        .insert_header(ContentType::html())
        .insert_header((CACHE_CONTROL, "no-store"))
        .insert_header((REFERRER_POLICY, "strict-origin"))
        .body(document(language, title, STYLE, body))
}

/// The markup around `body`. Escapes nothing.
pub(super) fn document(language: &str, title: &str, style: &str, body: &str) -> String {
    format!(
        r#"<!DOCTYPE html>
<html lang="{language}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<style>{style}</style>
</head>
<body>
{body}
</body>
</html>
"#
    )
}

/// Escapes the names and values.
pub(super) fn hidden_inputs<'a>(fields: impl IntoIterator<Item = (&'a str, &'a str)>) -> String {
    fields
        .into_iter()
        .map(|(name, value)| {
            format!(
                r#"<input type="hidden" name="{}" value="{}">"#,
                escape_html(name),
                escape_html(value)
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use actix_web::body::to_bytes;
    use models::lti::lti_tool_notices::LtiToolNoticeContent;

    use super::*;

    async fn html(response: HttpResponse) -> String {
        let headers = response.headers();
        assert_eq!(headers.get(CACHE_CONTROL).unwrap(), "no-store");
        assert_eq!(headers.get(REFERRER_POLICY).unwrap(), "strict-origin");
        assert_eq!(
            headers.get("content-type").unwrap(),
            "text/html; charset=utf-8"
        );
        let bytes = to_bytes(response.into_body()).await.unwrap();
        String::from_utf8(bytes.to_vec()).unwrap()
    }

    #[actix_web::test]
    async fn the_form_escapes_action_names_and_values() {
        let action = Url::parse("https://tool.example/launch?a=1&b='2'").unwrap();
        let html = html(auto_submit_form(
            &action,
            &[
                ("id_token", "aaa.bbb-_c"),
                (
                    r#"x" onfocus="alert(1)"#,
                    r#""><script>alert('2')</script>&amp;"#,
                ),
            ],
        ))
        .await;
        assert!(html.contains(r#"<input type="hidden" name="id_token" value="aaa.bbb-_c">"#));
        assert!(html.contains(
            r#"name="x&quot; onfocus=&quot;alert(1)" value="&quot;&gt;&lt;script&gt;alert(&#39;2&#39;)&lt;/script&gt;&amp;amp;">"#
        ));
        assert!(html.contains("https://tool.example/launch?a=1&amp;b="));
        assert_eq!(html.matches("<script>").count(), 1);
    }

    /// Byte for byte, so that a change for one page cannot alter the others unnoticed.
    #[actix_web::test]
    async fn the_form_page_is_exactly_this() {
        let action = Url::parse("https://tool.example/launch").unwrap();
        let html = html(auto_submit_form(&action, &[("state", "s")])).await;
        assert_eq!(
            html,
            r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Continue</title>
<style>body{font-family:system-ui,sans-serif;line-height:1.5;color:#1a2333;max-width:36rem;margin:2rem auto;padding:0 1rem}h1{font-size:1.5rem;line-height:1.3}a{color:#1f6964}button{font:inherit;font-weight:600;color:#fff;background:#1f6964;border:0;border-radius:.5rem;padding:.625rem 1.125rem;cursor:pointer}code{font:inherit;overflow-wrap:anywhere}</style>
</head>
<body>
<form method="post" action="https://tool.example/launch"><input type="hidden" name="state" value="s"><p>If nothing happens, press the button.</p><button>Continue</button></form>
<script>HTMLFormElement.prototype.submit.call(document.forms[0])</script>
</body>
</html>
"#
        );
    }

    fn notice(tool_name: &str, language: &str, content: LtiToolNoticeContent) -> Notice {
        Notice {
            tool_name: tool_name.to_string(),
            operator_name: None,
            privacy_policy_url: None,
            content,
            language: language.to_string(),
        }
    }

    #[actix_web::test]
    async fn the_notice_escapes_what_the_tool_chose() {
        let mut notice = notice("<b>{operator}</b>", "en", LtiToolNoticeContent::default());
        notice.operator_name = Some("{tool}<script>".to_string());
        let response = notice_page(&notice, Some(("/continue", &"the-code".into())));
        assert_eq!(
            response.headers().get(CONTENT_SECURITY_POLICY).unwrap(),
            "frame-ancestors 'self'"
        );
        let html = html(response).await;
        assert!(html.contains(
            "&lt;b&gt;{operator}&lt;/b&gt; is an external tool run by {tool}&lt;script&gt;."
        ));
        assert!(!html.contains("<script") && !html.contains("<b>"));
        assert!(html.contains(r#"<input type="hidden" name="code" value="the-code">"#));
    }

    #[actix_web::test]
    async fn the_notice_says_what_is_missing_and_what_the_tool_gets() {
        let texts = NoticeTexts::for_language("en");
        let page = html(notice_page(&notice("Tool", "en", Default::default()), None)).await;
        for text in [
            texts.no_personal_data,
            texts.privacy_policy_unknown,
            "We have no information about who runs it.",
        ] {
            assert!(page.contains(text), "{text}");
        }
        // Only for reading, so nothing on it goes on to the tool.
        assert!(!page.contains("<form") && !page.contains(texts.opens_on_continue));

        // A page or an exercise opens a link; a content picker does not.
        for shows_link in [true, false] {
            let content = LtiToolNoticeContent {
                shows_link,
                ..Default::default()
            };
            let launch = Some(("/continue", &"the-code".into()));
            let page = html(notice_page(&notice("Tool", "en", content), launch)).await;
            let line = "<li>the title of the link you open and the address of its page</li>";
            for only_for_learners in [line, texts.ask_teacher, texts.leave_page] {
                assert_eq!(page.contains(only_for_learners), shows_link);
            }
        }

        let with_email = LtiToolNoticeContent {
            shows_email: true,
            ..Default::default()
        };
        let page = html(notice_page(&notice("Tool", "ar", with_email), None)).await;
        let texts = NoticeTexts::for_language("ar");
        assert!(page.contains(r#"<html lang="ar" dir="rtl">"#));
        assert!(page.contains(texts.email) && !page.contains(texts.no_personal_data));
    }

    #[actix_web::test]
    async fn a_script_action_is_refused() {
        let action = Url::parse("javascript:alert(1)").unwrap();
        let response = auto_submit_form(&action, &[]);
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert!(!html(response).await.contains("javascript:"));
    }

    #[actix_web::test]
    async fn every_error_page_shows_its_code_and_reference() {
        let id = Uuid::new_v4();
        for code in LtiErrorCode::ALL {
            let response = error_page(&page_texts::ENGLISH, *code, Some(id));
            assert!(response.status().is_client_error() || response.status().is_server_error());
            let html = html(response).await;
            assert!(html.contains(&format!("<code>{code}</code>")));
            assert!(html.contains(&id.to_string()));
        }
        let without_id = html(error_page(
            &page_texts::ENGLISH,
            LtiErrorCode::StateMissing,
            None,
        ))
        .await;
        assert!(!without_id.contains("Reference"));
    }

    #[actix_web::test]
    async fn the_error_page_is_in_the_users_language() {
        let request = actix_web::test::TestRequest::get()
            .insert_header((actix_web::http::header::ACCEPT_LANGUAGE, "ar"))
            .to_http_request();
        let texts = PageTexts::of(&request);
        let html = html(error_page(texts, LtiErrorCode::StateMismatch, None)).await;
        assert!(html.contains(r#"<html lang="ar" dir="rtl">"#));
        assert!(html.contains(texts.title) && html.contains(texts.cookie_lost));
    }
}
