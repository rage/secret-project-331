use headless_lms_models::email_layouts::EmailTheme;
use once_cell::sync::Lazy;

use crate::email_processor::email_blocks::EmailBlockLoadDataInput;
use crate::email_processor::{
    EmailGutenbergBlock, html_to_text, rich_text_sanitizer, sanitize_rich_text,
};
use crate::email_result::EmailResult;

use crate::prelude::*;

/// For the `value` of quotes saved before quotes held inner blocks, which is a run of `<p>`s.
static QUOTE_VALUE_SANITIZER: Lazy<ammonia::Builder<'static>> =
    Lazy::new(|| rich_text_sanitizer(&["p"]));

const QUOTE_BORDER_COLOR: &str = "#DAE6E5";
const QUOTE_TEXT_COLOR: &str = "#535A66";

pub struct QuoteEmailBlock {
    pub block: EmailGutenbergBlock,
}

impl EmailBlock for QuoteEmailBlock {
    fn as_html(&self, inner_html: &str, _theme: EmailTheme) -> String {
        // A cell, not <blockquote>: Outlook desktop ignores padding on a blockquote, so its text would
        // touch the bar.
        let citation = match self.block.rich_text("citation").as_str() {
            "" => String::new(),
            citation => format!(
                r#"<cite style="display: block; margin: 0; font-size: 14px; font-style: normal;">{citation}</cite>"#
            ),
        };
        let body = if self.block.inner_blocks.is_empty() {
            sanitize_rich_text(self.block.str_attribute("value"), &QUOTE_VALUE_SANITIZER)
        } else {
            inner_html.to_string()
        };
        // An empty quote, such as an unfilled optional placeholder, is dropped with its citation.
        if html_to_text(&body).trim().is_empty() {
            return String::new();
        }
        format!(
            r#"<table role="presentation" class="email-quote" width="100%" cellpadding="0" cellspacing="0" border="0" style="width: 100%; margin: 0 0 18px;"><tr><td style="padding: 0 0 0 16px; border: 0; border-left: 4px solid {QUOTE_BORDER_COLOR}; font-size: 16px; line-height: 26px; color: {QUOTE_TEXT_COLOR};">{body}{citation}</td></tr></table>"#
        )
    }

    fn as_plaintext(&self, inner_text: &str) -> String {
        let body = if self.block.inner_blocks.is_empty() {
            let value =
                sanitize_rich_text(self.block.str_attribute("value"), &QUOTE_VALUE_SANITIZER);
            html_to_text(&value.replace("</p>", "\n"))
        } else {
            inner_text.to_owned()
        };
        if body.trim().is_empty() {
            return String::new();
        }
        let mut lines: Vec<String> = body
            .lines()
            .map(|line| format!("> {line}").trim_end().to_string())
            .collect();
        let citation = self.block.rich_text_as_text("citation");
        if !citation.is_empty() {
            lines.push(format!("— {citation}"));
        }
        lines.join("\n")
    }

    async fn load_data(
        _conn: &mut PgConnection,
        _email_block_load_data_input: &EmailBlockLoadDataInput,
        email_gutenberg_block: EmailGutenbergBlock,
    ) -> EmailResult<Self> {
        Ok(Self {
            block: email_gutenberg_block,
        })
    }
}
