//! Renders email bodies, stored as the Gutenberg blocks the CMS email editor saves, into the HTML and
//! plain-text parts of a message.
pub mod email_blocks;

use crate::email_processor::email_blocks::button::ButtonEmailBlock;
use crate::email_processor::email_blocks::buttons::ButtonsEmailBlock;
use crate::email_processor::email_blocks::callout::CalloutEmailBlock;
use crate::email_processor::email_blocks::code::CodeEmailBlock;
use crate::email_processor::email_blocks::heading::HeadingEmailBlock;
use crate::email_processor::email_blocks::image::ImageEmailBlock;
use crate::email_processor::email_blocks::list::ListEmailBlock;
use crate::email_processor::email_blocks::list_item::ListItemEmailBlock;
use crate::email_processor::email_blocks::one_time_code::OneTimeCodeEmailBlock;
use crate::email_processor::email_blocks::paragraph::ParagraphEmailBlock;
use crate::email_processor::email_blocks::quote::QuoteEmailBlock;
use crate::email_processor::email_blocks::separator::SeparatorEmailBlock;
use crate::email_processor::email_blocks::spacer::SpacerEmailBlock;
use crate::email_processor::email_blocks::table::TableEmailBlock;
use crate::email_processor::email_blocks::teacher_newsletter::TeacherNewsletterEmailBlock;
use crate::email_processor::email_blocks::{EmailBlockLoadDataInput, EmailBlockType};
use crate::prelude::*;

use once_cell::sync::Lazy;
use regex::{Captures, Regex};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};

use models::email_layouts::EmailTheme;

use utils::strings::{decode_html_entities, escape_html};

static ALL_TAG_REGEX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"<.+?>").expect("invalid all_tags regex"));
static LINK_REGEX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"(?s)<a\s[^>]*?href="([^"]*)"[^>]*>(.*?)</a>"#).expect("invalid link regex")
});
static WHITESPACE_REGEX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\s+").expect("invalid whitespace regex"));
static PLACEHOLDER_REGEX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\{\{(\w+)\}\}").expect("invalid placeholder regex"));
// Gutenberg's link inputs turn `{{LINK}}` into `https://{{LINK}}`. The CMS strips this on save, but
// templates saved before it did still have it.
static PREPENDED_PROTOCOL_BEFORE_PLACEHOLDER_REGEX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^https?://(\{\{\w+\}\})$").expect("invalid prepended_protocol regex")
});
static PREPENDED_PROTOCOL_IN_HREF_REGEX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"(<a\s[^>]*?href=")https?://(\{\{\w+\}\}")"#)
        .expect("invalid prepended_protocol_in_href regex")
});
static LAYOUT_PLACEHOLDER_REGEX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"\{\{(CONTENT|SUBJECT|PREHEADER|LANGUAGE)\}\}")
        .expect("invalid layout_placeholder regex")
});
static IMG_TAG_REGEX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?is)<img\b[^>]*>").expect("invalid img_tag regex"));
static SRC_ATTRIBUTE_REGEX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"(?is)\ssrc\s*=\s*["']?([^"'\s>]*)"#).expect("invalid src_attribute regex")
});
static HREFLESS_LINK_REGEX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?s)<a>(.*?)</a>").expect("invalid hrefless_link regex"));

/// The inline formatting Gutenberg's rich text produces that email clients render. Not `mark`: old
/// highlights lose their colour styles to the sanitizer, and a bare `mark` is painted yellow.
const RICH_TEXT_TAGS: [&str; 11] = [
    "a", "strong", "b", "em", "i", "s", "sub", "sup", "code", "kbd", "br",
];
const LINK_SCHEMES: [&str; 3] = ["https", "http", "mailto"];

static RICH_TEXT_SANITIZER: Lazy<ammonia::Builder<'static>> =
    Lazy::new(|| rich_text_sanitizer(&[]));

static CSS_INLINER: Lazy<css_inline::CSSInliner<'static>> = Lazy::new(|| {
    // The style tags stay for the clients that read them: media queries cannot be inlined, and
    // their `!important` rules still beat the inlined desktop values.
    css_inline::CSSInliner::options()
        .keep_style_tags(true)
        .keep_link_tags(true)
        .load_remote_stylesheets(false)
        .build()
});

/// What the CMS stores as an image's alt text until the author writes one. Must match
/// `ALT_TEXT_NOT_CHANGED_PLACEHOLDER` in `services/cms/src/services/altTextPlaceholder.ts`.
const UNCHANGED_ALT_TEXT: &str = "Add alt";

/// The width of the content column of the shells: 640px minus 40px padding on both sides.
const MAX_IMAGE_WIDTH_PX: f64 = 560.0;

/// Block types an email body may contain; must match `allowedEmailCoreBlocks` and
/// `blockTypeMapForEmails` in the CMS. Any other type fails deserialization, so a body is never sent
/// with a block silently left out.
#[derive(Debug, Deserialize, Serialize, PartialEq, Eq, Clone, Copy)]
pub enum EmailBlockName {
    #[serde(rename = "core/paragraph")]
    Paragraph,
    #[serde(rename = "core/heading")]
    Heading,
    #[serde(rename = "core/image")]
    Image,
    #[serde(rename = "core/list")]
    List,
    #[serde(rename = "core/list-item")]
    ListItem,
    #[serde(rename = "core/table")]
    Table,
    #[serde(rename = "core/buttons")]
    Buttons,
    #[serde(rename = "core/button")]
    Button,
    #[serde(rename = "core/quote")]
    Quote,
    #[serde(rename = "core/separator")]
    Separator,
    #[serde(rename = "core/spacer")]
    Spacer,
    #[serde(rename = "core/code")]
    Code,
    #[serde(rename = "moocfi/email-callout")]
    Callout,
    #[serde(rename = "moocfi/email-one-time-code")]
    OneTimeCode,
    #[serde(rename = "moocfi/email-teacher-newsletter")]
    TeacherNewsletter,
}

const DEFAULT_SPACER_HEIGHT_PX: u32 = 32;
const MAX_SPACER_HEIGHT_PX: f64 = 160.0;

/// One block of an email body. Rich-text attributes (see `EmailBlockName::is_rich_text_attribute`)
/// are HTML, sanitized when rendered; every other attribute is plain.
#[derive(Debug, Deserialize, Serialize, PartialEq, Clone)]
#[serde(rename_all = "camelCase")]
pub struct EmailGutenbergBlock {
    #[serde(rename = "clientId")]
    pub client_id: Uuid,
    pub name: EmailBlockName,
    #[serde(default)]
    pub attributes: Map<String, Value>,
    #[serde(default)]
    pub inner_blocks: Vec<EmailGutenbergBlock>,
}

impl EmailBlockName {
    /// Table sections count as rich text because their cells' `content` is.
    fn is_rich_text_attribute(self, key: &str) -> bool {
        match self {
            Self::Paragraph | Self::Heading | Self::ListItem | Self::Code => key == "content",
            Self::Image => key == "caption",
            Self::Table => matches!(key, "caption" | "head" | "body" | "foot"),
            Self::Button => key == "text",
            Self::Quote => matches!(key, "value" | "citation"),
            Self::Callout => key == "title",
            Self::List
            | Self::Buttons
            | Self::Separator
            | Self::Spacer
            | Self::OneTimeCode
            | Self::TeacherNewsletter => false,
        }
    }
}

struct TableCell<'a> {
    tag: &'static str,
    content: &'a str,
    colspan: Option<u32>,
    rowspan: Option<u32>,
}

impl EmailGutenbergBlock {
    fn str_attribute(&self, key: &str) -> &str {
        self.attributes
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
    }

    fn rich_text(&self, key: &str) -> String {
        sanitize_rich_text(self.str_attribute(key), &RICH_TEXT_SANITIZER)
    }

    fn rich_text_as_text(&self, key: &str) -> String {
        html_to_text(&self.rich_text(key))
    }

    /// Whether the author picked the block style `name`, which Gutenberg records in `className`.
    fn has_style(&self, name: &str) -> bool {
        self.str_attribute("className")
            .split_whitespace()
            .any(|class| class.strip_prefix("is-style-") == Some(name))
    }

    /// A length in px; Gutenberg stores it as a string like "100px", old content as a number.
    fn px_attribute(&self, key: &str) -> Option<f64> {
        let px = match self.attributes.get(key) {
            Some(Value::Number(number)) => number.as_f64(),
            Some(Value::String(text)) => text.trim().trim_end_matches("px").trim().parse().ok(),
            _ => None,
        };
        px.filter(|px| px.is_finite())
    }

    fn spacer_height_px(&self) -> u32 {
        self.px_attribute("height")
            .map(|height| height.clamp(0.0, MAX_SPACER_HEIGHT_PX).round() as u32)
            .unwrap_or(DEFAULT_SPACER_HEIGHT_PX)
    }

    /// The width an image is shown at: the author's, but never wider than the content column.
    /// Without one the image fills the column.
    fn image_width_px(&self) -> u32 {
        self.px_attribute("width")
            .filter(|width| *width >= 1.0)
            .unwrap_or(MAX_IMAGE_WIDTH_PX)
            .min(MAX_IMAGE_WIDTH_PX)
            .round() as u32
    }

    fn image_alt(&self) -> &str {
        match self.str_attribute("alt").trim() {
            UNCHANGED_ALT_TEXT => "",
            alt => alt,
        }
    }

    fn table_rows(&self, section: &str) -> Vec<Vec<TableCell<'_>>> {
        let Some(Value::Array(rows)) = self.attributes.get(section) else {
            return vec![];
        };
        let span = |cell: &Value, key: &str| {
            let span = match cell.get(key)? {
                Value::Number(number) => number.as_u64(),
                Value::String(text) => text.trim().parse().ok(),
                _ => None,
            }?;
            u32::try_from(span).ok().filter(|span| *span > 1)
        };
        rows.iter()
            .map(|row| {
                row.get("cells")
                    .and_then(Value::as_array)
                    .map(|cells| {
                        cells
                            .iter()
                            .map(|cell| TableCell {
                                tag: match cell.get("tag").and_then(Value::as_str) {
                                    Some("th") => "th",
                                    _ => "td",
                                },
                                content: cell
                                    .get("content")
                                    .and_then(Value::as_str)
                                    .unwrap_or_default(),
                                colspan: span(cell, "colspan"),
                                rowspan: span(cell, "rowspan"),
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            })
            .collect()
    }

    /// Its items' numbers if ordered, honouring `start` and `reversed` like a browser does.
    fn list_item_numbers(&self) -> impl Iterator<Item = i64> + '_ {
        let count = self.inner_blocks.len() as i64;
        let is_reversed = self.is_reversed();
        let start = self
            .attributes
            .get("start")
            .and_then(Value::as_i64)
            .unwrap_or(if is_reversed { count } else { 1 });
        (0..count).map(move |index| {
            if is_reversed {
                start.saturating_sub(index)
            } else {
                start.saturating_add(index)
            }
        })
    }

    fn is_ordered(&self) -> bool {
        self.attributes
            .get("ordered")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }

    fn is_reversed(&self) -> bool {
        self.attributes
            .get("reversed")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }
}

fn rich_text_sanitizer(extra_tags: &[&'static str]) -> ammonia::Builder<'static> {
    let mut sanitizer = ammonia::Builder::empty();
    sanitizer
        .tags(RICH_TEXT_TAGS.iter().chain(extra_tags).copied().collect())
        .generic_attributes(HashSet::new())
        .tag_attributes(HashMap::from([("a", HashSet::from(["href"]))]))
        .url_schemes(HashSet::from(LINK_SCHEMES))
        .url_relative(ammonia::UrlRelative::Deny)
        .link_rel(None);
    sanitizer
}

fn sanitize_rich_text(html: &str, sanitizer: &ammonia::Builder) -> String {
    let sanitized = sanitizer.clean(html).to_string();
    // A link whose target was rejected loses only its href; unwrap it so it does not look like one.
    HREFLESS_LINK_REGEX
        .replace_all(&sanitized, "$1")
        .into_owned()
}

/// `url` trimmed, if it is absolute with one of `schemes`.
fn url_with_scheme<'a>(url: &'a str, schemes: &[&str]) -> Option<&'a str> {
    let url = url.trim();
    let (scheme, _) = url.split_once(':')?;
    schemes
        .iter()
        .any(|allowed| scheme.eq_ignore_ascii_case(allowed))
        .then_some(url)
}

/// Replaces `{{KEY}}` in every attribute, nested blocks included. Values are HTML-escaped in rich
/// text and inserted as is elsewhere; a protocol Gutenberg prepended to a link whose whole target is
/// a placeholder is dropped. Returns the keys found that `replacements` has no value for;
/// those are left in place.
pub fn fill_placeholders(
    blocks: &mut [EmailGutenbergBlock],
    replacements: &HashMap<String, String>,
) -> BTreeSet<String> {
    let mut unfilled = BTreeSet::new();
    fill_placeholders_in_blocks(blocks, replacements, &mut unfilled);
    unfilled
}

fn fill_placeholders_in_blocks(
    blocks: &mut [EmailGutenbergBlock],
    replacements: &HashMap<String, String>,
    unfilled: &mut BTreeSet<String>,
) {
    for block in blocks {
        for (key, value) in block.attributes.iter_mut() {
            let is_html = block.name.is_rich_text_attribute(key);
            fill_placeholders_in_value(value, replacements, is_html, unfilled);
        }
        fill_placeholders_in_blocks(&mut block.inner_blocks, replacements, unfilled);
    }
}

fn fill_placeholders_in_value(
    value: &mut Value,
    replacements: &HashMap<String, String>,
    is_html: bool,
    unfilled: &mut BTreeSet<String>,
) {
    match value {
        Value::String(text) => {
            if let Cow::Owned(filled) =
                fill_placeholders_in_text(text, replacements, is_html, unfilled)
            {
                *text = filled;
            }
        }
        Value::Array(values) => values
            .iter_mut()
            .for_each(|v| fill_placeholders_in_value(v, replacements, is_html, unfilled)),
        Value::Object(fields) => fields
            .values_mut()
            .for_each(|v| fill_placeholders_in_value(v, replacements, is_html, unfilled)),
        _ => {}
    }
}

fn fill_placeholders_in_text<'a>(
    text: &'a str,
    replacements: &HashMap<String, String>,
    is_html: bool,
    unfilled: &mut BTreeSet<String>,
) -> Cow<'a, str> {
    let unprefixed = if is_html {
        PREPENDED_PROTOCOL_IN_HREF_REGEX.replace_all(text, "$1$2")
    } else {
        PREPENDED_PROTOCOL_BEFORE_PLACEHOLDER_REGEX.replace(text, "$1")
    };
    match unprefixed {
        Cow::Borrowed(text) => replace_placeholders(text, replacements, is_html, unfilled),
        Cow::Owned(text) => {
            Cow::Owned(replace_placeholders(&text, replacements, is_html, unfilled).into_owned())
        }
    }
}

fn replace_placeholders<'a>(
    text: &'a str,
    replacements: &HashMap<String, String>,
    is_html: bool,
    unfilled: &mut BTreeSet<String>,
) -> Cow<'a, str> {
    PLACEHOLDER_REGEX.replace_all(text, |caps: &Captures| match replacements.get(&caps[1]) {
        Some(replacement) if is_html => escape_html(replacement),
        Some(replacement) => replacement.clone(),
        None => {
            unfilled.insert(caps[1].to_string());
            caps[0].to_string()
        }
    })
}

/// Renders a body into the HTML a shell's `{{CONTENT}}` is replaced with.
pub fn process_content_to_html(
    blocks: &[EmailGutenbergBlock],
    theme: EmailTheme,
    block_rendering_data: &HashMap<Uuid, EmailBlockType>,
) -> EmailResult<String> {
    blocks
        .iter()
        .map(|block| block_to_html(block, theme, block_rendering_data))
        .collect()
}

async fn get_block_rendering_data(
    conn: &mut PgConnection,
    email_block_load_data_input: &EmailBlockLoadDataInput,
    blocks: &[EmailGutenbergBlock],
) -> EmailResult<HashMap<Uuid, EmailBlockType>> {
    let mut data: HashMap<Uuid, EmailBlockType> = HashMap::new();
    for block in blocks {
        match block.name {
            EmailBlockName::Button => {
                let block_data =
                    ButtonEmailBlock::load_data(conn, email_block_load_data_input, block.clone())
                        .await?;
                data.insert(
                    block.client_id,
                    EmailBlockType::ButtonEmailBlock(block_data),
                );
            }
            EmailBlockName::Buttons => {
                let block_data =
                    ButtonsEmailBlock::load_data(conn, email_block_load_data_input, block.clone())
                        .await?;
                data.insert(
                    block.client_id,
                    EmailBlockType::ButtonsEmailBlock(block_data),
                );
            }
            EmailBlockName::Callout => {
                let block_data =
                    CalloutEmailBlock::load_data(conn, email_block_load_data_input, block.clone())
                        .await?;
                data.insert(
                    block.client_id,
                    EmailBlockType::CalloutEmailBlock(block_data),
                );
            }
            EmailBlockName::Code => {
                let block_data =
                    CodeEmailBlock::load_data(conn, email_block_load_data_input, block.clone())
                        .await?;
                data.insert(block.client_id, EmailBlockType::CodeEmailBlock(block_data));
            }
            EmailBlockName::Heading => {
                let block_data =
                    HeadingEmailBlock::load_data(conn, email_block_load_data_input, block.clone())
                        .await?;
                data.insert(
                    block.client_id,
                    EmailBlockType::HeadingEmailBlock(block_data),
                );
            }
            EmailBlockName::Image => {
                let block_data =
                    ImageEmailBlock::load_data(conn, email_block_load_data_input, block.clone())
                        .await?;
                data.insert(block.client_id, EmailBlockType::ImageEmailBlock(block_data));
            }
            EmailBlockName::List => {
                let block_data =
                    ListEmailBlock::load_data(conn, email_block_load_data_input, block.clone())
                        .await?;
                data.insert(block.client_id, EmailBlockType::ListEmailBlock(block_data));
            }
            EmailBlockName::ListItem => {
                let block_data =
                    ListItemEmailBlock::load_data(conn, email_block_load_data_input, block.clone())
                        .await?;
                data.insert(
                    block.client_id,
                    EmailBlockType::ListItemEmailBlock(block_data),
                );
            }
            EmailBlockName::OneTimeCode => {
                let block_data = OneTimeCodeEmailBlock::load_data(
                    conn,
                    email_block_load_data_input,
                    block.clone(),
                )
                .await?;
                data.insert(
                    block.client_id,
                    EmailBlockType::OneTimeCodeEmailBlock(block_data),
                );
            }
            EmailBlockName::Paragraph => {
                let block_data = ParagraphEmailBlock::load_data(
                    conn,
                    email_block_load_data_input,
                    block.clone(),
                )
                .await?;
                data.insert(
                    block.client_id,
                    EmailBlockType::ParagraphEmailBlock(block_data),
                );
            }
            EmailBlockName::Quote => {
                let block_data =
                    QuoteEmailBlock::load_data(conn, email_block_load_data_input, block.clone())
                        .await?;
                data.insert(block.client_id, EmailBlockType::QuoteEmailBlock(block_data));
            }
            EmailBlockName::Separator => {
                let block_data = SeparatorEmailBlock::load_data(
                    conn,
                    email_block_load_data_input,
                    block.clone(),
                )
                .await?;
                data.insert(
                    block.client_id,
                    EmailBlockType::SeparatorEmailBlock(block_data),
                );
            }
            EmailBlockName::Spacer => {
                let block_data =
                    SpacerEmailBlock::load_data(conn, email_block_load_data_input, block.clone())
                        .await?;
                data.insert(
                    block.client_id,
                    EmailBlockType::SpacerEmailBlock(block_data),
                );
            }
            EmailBlockName::Table => {
                let block_data =
                    TableEmailBlock::load_data(conn, email_block_load_data_input, block.clone())
                        .await?;
                data.insert(block.client_id, EmailBlockType::TableEmailBlock(block_data));
            }
            EmailBlockName::TeacherNewsletter => {
                let block_data = TeacherNewsletterEmailBlock::load_data(
                    conn,
                    email_block_load_data_input,
                    block.clone(),
                )
                .await?;
                data.insert(
                    block.client_id,
                    EmailBlockType::TeacherNewsletterEmailBlock(block_data),
                );
            }
        }
        if !block.inner_blocks.is_empty() {
            let inner_data = Box::pin(get_block_rendering_data(
                conn,
                email_block_load_data_input,
                &block.inner_blocks,
            ))
            .await?;
            data.extend(inner_data);
        }
    }

    Ok(data)
}

fn block_to_html(
    block: &EmailGutenbergBlock,
    theme: EmailTheme,
    block_rendering_data: &HashMap<Uuid, EmailBlockType>,
) -> EmailResult<String> {
    let inner_html = process_content_to_html(&block.inner_blocks, theme, block_rendering_data)?;

    let block_data = block_rendering_data.get(&block.client_id).ok_or_else(|| {
        email_err!(
            RenderingError,
            format!("Missing rendering data for block {}", block.client_id)
        )
    })?;
    let html = match block_data {
        EmailBlockType::ButtonEmailBlock(b) => b.as_html(&inner_html, theme),
        EmailBlockType::ButtonsEmailBlock(b) => b.as_html(&inner_html, theme),
        EmailBlockType::CalloutEmailBlock(b) => b.as_html(&inner_html, theme),
        EmailBlockType::CodeEmailBlock(b) => b.as_html(&inner_html, theme),
        EmailBlockType::HeadingEmailBlock(b) => b.as_html(&inner_html, theme),
        EmailBlockType::ImageEmailBlock(b) => b.as_html(&inner_html, theme),
        EmailBlockType::ListEmailBlock(b) => b.as_html(&inner_html, theme),
        EmailBlockType::ListItemEmailBlock(b) => b.as_html(&inner_html, theme),
        EmailBlockType::OneTimeCodeEmailBlock(b) => b.as_html(&inner_html, theme),
        EmailBlockType::ParagraphEmailBlock(b) => b.as_html(&inner_html, theme),
        EmailBlockType::QuoteEmailBlock(b) => b.as_html(&inner_html, theme),
        EmailBlockType::SeparatorEmailBlock(b) => b.as_html(&inner_html, theme),
        EmailBlockType::SpacerEmailBlock(b) => b.as_html(&inner_html, theme),
        EmailBlockType::TableEmailBlock(b) => b.as_html(&inner_html, theme),
        EmailBlockType::TeacherNewsletterEmailBlock(b) => b.as_html(&inner_html, theme),
    };
    Ok(html)
}

/// The hosted PNG for a callout's `icon` attribute; `None` for "none" and unknown values.
fn callout_icon_file(icon: &str) -> Option<&'static str> {
    match icon {
        "info" => Some("icon-info.png"),
        "calendar" => Some("icon-calendar.png"),
        "warning" => Some("icon-warning.png"),
        "check" => Some("icon-check.png"),
        _ => None,
    }
}

/// Renders a body into the plain-text part of a message. Links keep their targets in the text.
pub fn process_content_to_plaintext(
    blocks: &[EmailGutenbergBlock],
    block_rendering_data: &HashMap<Uuid, EmailBlockType>,
) -> EmailResult<String> {
    Ok(blocks
        .iter()
        .map(|b| block_to_plaintext(b, block_rendering_data))
        .collect::<EmailResult<Vec<_>>>()?
        .into_iter()
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n"))
}

fn block_to_plaintext(
    block: &EmailGutenbergBlock,
    block_rendering_data: &HashMap<Uuid, EmailBlockType>,
) -> EmailResult<String> {
    let inner_plaintext = process_content_to_plaintext(&block.inner_blocks, block_rendering_data)?;

    let block_data = block_rendering_data.get(&block.client_id).ok_or_else(|| {
        email_err!(
            RenderingError,
            format!("Missing rendering data for block {}", block.client_id)
        )
    })?;

    let plaintext = match block_data {
        EmailBlockType::ButtonEmailBlock(b) => b.as_plaintext(&inner_plaintext),
        EmailBlockType::ButtonsEmailBlock(b) => b.as_plaintext(&inner_plaintext),
        EmailBlockType::CalloutEmailBlock(b) => b.as_plaintext(&inner_plaintext),
        EmailBlockType::CodeEmailBlock(b) => b.as_plaintext(&inner_plaintext),
        EmailBlockType::HeadingEmailBlock(b) => b.as_plaintext(&inner_plaintext),
        EmailBlockType::ImageEmailBlock(b) => b.as_plaintext(&inner_plaintext),
        EmailBlockType::ListEmailBlock(b) => b.as_plaintext(&inner_plaintext),
        EmailBlockType::ListItemEmailBlock(b) => b.as_plaintext(&inner_plaintext),
        EmailBlockType::OneTimeCodeEmailBlock(b) => b.as_plaintext(&inner_plaintext),
        EmailBlockType::ParagraphEmailBlock(b) => b.as_plaintext(&inner_plaintext),
        EmailBlockType::QuoteEmailBlock(b) => b.as_plaintext(&inner_plaintext),
        EmailBlockType::SeparatorEmailBlock(b) => b.as_plaintext(&inner_plaintext),
        EmailBlockType::SpacerEmailBlock(b) => b.as_plaintext(&inner_plaintext),
        EmailBlockType::TableEmailBlock(b) => b.as_plaintext(&inner_plaintext),
        EmailBlockType::TeacherNewsletterEmailBlock(b) => b.as_plaintext(&inner_plaintext),
    };
    Ok(plaintext)
}

fn list_to_plaintext(list: &EmailGutenbergBlock, depth: usize) -> String {
    let indent = "  ".repeat(depth);
    let mut numbers = list.list_item_numbers();
    let is_ordered = list.is_ordered();
    let mut lines = vec![];
    for item in &list.inner_blocks {
        let number = numbers.next();
        let marker = match number {
            Some(number) if is_ordered => format!("{number}."),
            _ => "*".to_string(),
        };
        lines.push(format!(
            "{indent}{marker} {}",
            item.rich_text_as_text("content")
        ));
        for nested in &item.inner_blocks {
            lines.push(list_to_plaintext(nested, depth + 1));
        }
    }
    lines.join("\n")
}

/// The inbox preview: the first paragraph as one line of text, or empty when there is none.
pub fn preheader(blocks: &[EmailGutenbergBlock]) -> String {
    blocks
        .iter()
        .find(|block| block.name == EmailBlockName::Paragraph)
        .map(|block| {
            let text = block.rich_text_as_text("content");
            WHITESPACE_REGEX.replace_all(&text, " ").into_owned()
        })
        .unwrap_or_default()
}

/// Rich text to plain text. A link keeps its target, since the plain-text part has no other way to
/// show it.
fn html_to_text(html: &str) -> String {
    html_to_preformatted_text(html).trim().to_string()
}

/// Like [`html_to_text`], but keeps the first line's indentation.
fn html_to_preformatted_text(html: &str) -> String {
    let with_links = LINK_REGEX.replace_all(html, |caps: &Captures| {
        let href = &caps[1];
        let text = ALL_TAG_REGEX.replace_all(&caps[2], "");
        if text.trim() == href || text.trim().is_empty() {
            href.to_string()
        } else {
            format!("{text} ({href})")
        }
    });
    let with_breaks = with_links.replace("<br>", "\n");
    let text = ALL_TAG_REGEX.replace_all(&with_breaks, "");
    decode_html_entities(&text)
        .trim_start_matches(['\r', '\n'])
        .trim_end()
        .to_string()
}

/// What a shell's placeholders are filled with.
pub struct EmailLayoutFields<'a> {
    /// Rendered body HTML, inserted as is.
    pub content_html: &'a str,
    pub subject: &'a str,
    pub preheader: &'a str,
    /// BCP 47 tag for `lang`; empty when unknown.
    pub language: &'a str,
}

/// Wraps a rendered body in an email shell: `{{CONTENT}}` gets the body as is, `{{SUBJECT}}`,
/// `{{PREHEADER}}` and `{{LANGUAGE}}` their escaped values. One pass, so placeholders inside the body
/// are never expanded.
pub fn wrap_in_layout(layout_html: &str, fields: &EmailLayoutFields) -> String {
    LAYOUT_PLACEHOLDER_REGEX
        .replace_all(layout_html, |caps: &Captures| match &caps[1] {
            "CONTENT" => fields.content_html.to_string(),
            "SUBJECT" => escape_html(fields.subject),
            "PREHEADER" => escape_html(fields.preheader),
            _ => escape_html(fields.language),
        })
        .into_owned()
}

/// What a message is rendered from: a body and subject with `{{KEY}}` placeholders, and the layout
/// it is wrapped in.
pub struct EmailRenderInput<'a> {
    pub layout_html: &'a str,
    pub theme: EmailTheme<'a>,
    pub subject: &'a str,
    pub body: Vec<EmailGutenbergBlock>,
    /// BCP 47 tag for `lang`; empty when unknown.
    pub language: &'a str,
    pub replacements: &'a HashMap<String, String>,
}

pub struct TeacherNewsletterContent {
    pub html: String,
    pub text: String,
}

/// A message ready to hand to the mail relay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedEmail {
    pub subject: String,
    pub html: String,
    pub plain_text: String,
    /// Placeholders in the subject or body that `replacements` had no value for, left as typed.
    pub unfilled_placeholders: BTreeSet<String>,
}

/// Renders a whole message. The one path both sending and previewing go through, so a preview shows
/// what is sent.
pub async fn render_email(
    input: EmailRenderInput<'_>,
    email_delivery_id: Uuid,
    user_id: Option<Uuid>,
    base_url: String,
    conn: &mut PgConnection,
) -> EmailResult<RenderedEmail> {
    let email_block_load_data_input = EmailBlockLoadDataInput {
        email_delivery_id,
        user_id,
        base_url,
    };

    let EmailRenderInput {
        layout_html,
        theme,
        subject,
        mut body,
        language,
        replacements,
    } = input;

    let mut unfilled_placeholders = fill_placeholders(&mut body, replacements);
    // Not escaped: the subject header is not HTML, and `wrap_in_layout` escapes it for the shell.
    let subject =
        fill_placeholders_in_text(subject, replacements, false, &mut unfilled_placeholders)
            .into_owned();

    let block_rendering_data =
        get_block_rendering_data(conn, &email_block_load_data_input, &body).await?;

    let html = wrap_in_layout(
        layout_html,
        &EmailLayoutFields {
            content_html: &process_content_to_html(&body, theme, &block_rendering_data)?,
            subject: &subject,
            preheader: &preheader(&body),
            language,
        },
    );
    Ok(RenderedEmail {
        html: inline_css(html),
        plain_text: process_content_to_plaintext(&body, &block_rendering_data)?,
        subject,
        unfilled_placeholders,
    })
}

/// Copies the `<style>` rules onto the elements they match, for clients that drop `<style>`.
fn inline_css(html: String) -> String {
    match CSS_INLINER.inline(&html) {
        Ok(inlined) => inlined,
        Err(err) => {
            tracing::warn!("Could not inline the CSS of an email, sending it as is: {err}");
            html
        }
    }
}

/// Problems that make a shell render badly: a missing `{{SUBJECT}}`, `{{PREHEADER}}` or
/// `{{LANGUAGE}}`, or an image not loaded over https, which clients block or warn about. Empty when
/// none is found; a heuristic, not validation.
pub fn layout_warnings(layout_html: &str) -> Vec<String> {
    let mut warnings: Vec<String> = ["{{SUBJECT}}", "{{PREHEADER}}", "{{LANGUAGE}}"]
        .into_iter()
        .filter(|placeholder| !layout_html.contains(placeholder))
        .map(|placeholder| format!("missing {placeholder}"))
        .collect();
    for img in IMG_TAG_REGEX.find_iter(layout_html) {
        let src = SRC_ATTRIBUTE_REGEX
            .captures(img.as_str())
            .map(|caps| caps[1].to_string())
            .unwrap_or_default();
        if !src.to_ascii_lowercase().starts_with("https://") {
            warnings.push(format!("image source is not https: {src:?}"));
        }
    }
    warnings
}

#[cfg(test)]
mod email_processor_tests {
    use models::email_layouts::DEFAULT_EMAIL_THEME;
    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::*;

    fn blocks(value: Value) -> Vec<EmailGutenbergBlock> {
        serde_json::from_value(value).unwrap()
    }

    fn paragraph(content: &str) -> Value {
        json!({ "clientId": Uuid::new_v4(),  "name": "core/paragraph", "attributes": { "content": content, "dropCap": false }, "innerBlocks": [] })
    }

    fn list(ordered: bool, items: &[&str]) -> Value {
        let items: Vec<Value> = items
            .iter()
            .map(|item| json!({ "clientId": Uuid::new_v4(), "name": "core/list-item", "attributes": { "content": item }, "innerBlocks": [] }))
            .collect();
        json!({ "clientId": Uuid::new_v4(), "name": "core/list", "attributes": { "ordered": ordered }, "innerBlocks": items })
    }

    fn collect_test_rendering_data(
        blocks: &[EmailGutenbergBlock],
    ) -> HashMap<Uuid, EmailBlockType> {
        let mut data = HashMap::new();
        for block in blocks {
            let block_type = match block.name {
                EmailBlockName::Paragraph => {
                    EmailBlockType::ParagraphEmailBlock(ParagraphEmailBlock {
                        block: block.clone(),
                    })
                }
                EmailBlockName::List => EmailBlockType::ListEmailBlock(ListEmailBlock {
                    block: block.clone(),
                }),
                EmailBlockName::ListItem => {
                    EmailBlockType::ListItemEmailBlock(ListItemEmailBlock {
                        block: block.clone(),
                    })
                }
                EmailBlockName::Image => EmailBlockType::ImageEmailBlock(ImageEmailBlock {
                    block: block.clone(),
                }),
                EmailBlockName::Heading => EmailBlockType::HeadingEmailBlock(HeadingEmailBlock {
                    block: block.clone(),
                }),
                _ => panic!("Unhandled block type in test helper: {:?}", block.name),
            };

            data.insert(block.client_id, block_type);
            data.extend(collect_test_rendering_data(&block.inner_blocks));
        }
        data
    }

    #[test]
    fn it_converts_paragraph_correctly_to_plain_text() {
        let input = blocks(json!([paragraph("testi paragraph.")]));

        let block_rendering_data = collect_test_rendering_data(&input);

        assert_eq!(
            "testi paragraph.",
            process_content_to_plaintext(&input, &block_rendering_data).unwrap()
        );
    }

    #[test]
    fn it_converts_paragraph_wrapped_in_tags_correctly_to_plain_text() {
        let input = blocks(json!([paragraph(
            "<strong><em>testi paragraph.</em></strong>"
        )]));

        let block_rendering_data = collect_test_rendering_data(&input);

        assert_eq!(
            "testi paragraph.",
            process_content_to_plaintext(&input, &block_rendering_data).unwrap()
        );
    }

    #[test]
    fn it_converts_heading_correctly_to_plain_text() {
        let input = blocks(
            json!([{ "clientId": Uuid::new_v4(), "name": "core/heading", "attributes": { "content": "Email heading", "level": 2 } }]),
        );

        let block_rendering_data = collect_test_rendering_data(&input);

        assert_eq!(
            "Email heading",
            process_content_to_plaintext(&input, &block_rendering_data).unwrap()
        );
    }

    #[test]
    fn it_converts_image_containing_double_quotes_correctly_to_plain_text() {
        let input = blocks(
            json!([{"clientId": Uuid::new_v4(), "name": "core/image", "attributes": { "alt": r#""Alternative title""#, "url": "https://example.com/a.png" } }]),
        );

        let block_rendering_data = collect_test_rendering_data(&input);

        assert_eq!(
            "\"Alternative title\", <https://example.com/a.png>",
            process_content_to_plaintext(&input, &block_rendering_data).unwrap()
        );
    }

    #[test]
    fn it_converts_unordered_list_containing_other_tags_correctly_to_plain_text() {
        let input = blocks(json!([list(
            false,
            &["<code>1</code>", "<kbd>2</kbd>", "3"]
        )]));

        let block_rendering_data = collect_test_rendering_data(&input);

        assert_eq!(
            "* 1\n* 2\n* 3",
            process_content_to_plaintext(&input, &block_rendering_data).unwrap()
        );
    }

    #[test]
    fn it_converts_ordered_list_correctly_to_plain_text() {
        let input = blocks(json!([list(true, &["first", "second", "third"])]));

        let block_rendering_data = collect_test_rendering_data(&input);

        assert_eq!(
            "1. first\n2. second\n3. third",
            process_content_to_plaintext(&input, &block_rendering_data).unwrap()
        );
    }

    #[tokio::test]
    async fn it_converts_paragraph_correctly_to_html() {
        let input = blocks(json!([paragraph("testi paragraph.")]));

        let block_rendering_data = collect_test_rendering_data(&input);

        assert_eq!(
            "<p>testi paragraph.</p>",
            process_content_to_html(&input, DEFAULT_EMAIL_THEME, &block_rendering_data).unwrap()
        );
    }

    #[tokio::test]
    async fn it_converts_heading_correctly_to_html() {
        let input = blocks(
            json!([{ "clientId": Uuid::new_v4(), "name": "core/heading", "attributes": { "content": "Email heading", "level": 3 } }]),
        );

        let block_rendering_data = collect_test_rendering_data(&input);

        assert_eq!(
            "<h3>Email heading</h3>",
            process_content_to_html(&input, DEFAULT_EMAIL_THEME, &block_rendering_data).unwrap()
        );
    }

    #[tokio::test]
    async fn it_converts_image_correctly_to_html() {
        let input = blocks(
            json!([{ "clientId": Uuid::new_v4(), "name": "core/image", "attributes": { "alt": "A \"title\"", "url": "https://example.com/a.png" } }]),
        );

        let block_rendering_data = collect_test_rendering_data(&input);

        assert_eq!(
            r#"<img src="https://example.com/a.png" alt="A &quot;title&quot;" width="560" style="width: 100%; max-width: 560px; height: auto;">"#,
            process_content_to_html(&input, DEFAULT_EMAIL_THEME, &block_rendering_data).unwrap()
        );
    }

    #[tokio::test]
    async fn it_converts_lists_correctly_to_html() {
        let input = blocks(json!([
            list(false, &["<code>1</code>", "2"]),
            list(true, &["first", "second"])
        ]));

        let block_rendering_data = collect_test_rendering_data(&input);

        assert_eq!(
            "<ul><li><code>1</code></li><li>2</li></ul><ol><li>first</li><li>second</li></ol>",
            process_content_to_html(&input, DEFAULT_EMAIL_THEME, &block_rendering_data).unwrap()
        );
    }
}
