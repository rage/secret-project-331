use headless_lms_models::email_layouts::EmailTheme;
use headless_lms_utils::strings::escape_html;

use crate::email_processor::email_blocks::EmailBlockLoadDataInput;
use crate::email_processor::{EmailGutenbergBlock, url_with_scheme};
use crate::email_result::EmailResult;

use crate::prelude::*;

const LINK_SCHEMES: [&str; 3] = ["https", "http", "mailto"];

pub struct ButtonEmailBlock {
    pub block: EmailGutenbergBlock,
}

impl EmailBlock for ButtonEmailBlock {
    fn as_html(&self, _inner_html: &str, theme: EmailTheme) -> String {
        // Outlook desktop drops padding and background on <a>, so the cell repeats them in bgcolor
        // and `mso-padding-alt`, which only Outlook reads. The arrow is text because Gmail and
        // Outlook drop CSS `::after`.
        let (open_tag, close_tag) =
            match url_with_scheme(self.block.str_attribute("url"), &LINK_SCHEMES) {
                Some(url) => (format!(r#"a href="{}""#, escape_html(url)), "a"),
                None => ("span".to_string(), "span"),
            };
        format!(
            r#"<table role="presentation" class="email-button" cellpadding="0" cellspacing="0" border="0"><tr><td class="email-button-cell" bgcolor="{background}" style="background-color: {background}; border-radius: 6px; mso-padding-alt: 14px 26px;"><{open_tag} class="email-button-link" style="display: inline-block; padding: 14px 26px; font-size: 16px; line-height: 20px; font-weight: 600; color: {text}; text-decoration: none;">{}{}</{close_tag}></td></tr></table>"#,
            self.block.rich_text("text"),
            if self.block.has_style("arrow") {
                "&nbsp;&rarr;"
            } else {
                ""
            },
            background = escape_html(theme.button_background_color),
            text = escape_html(theme.button_text_color),
        )
    }

    fn as_plaintext(&self, _inner_plaintext: &str) -> String {
        let text = self.block.rich_text_as_text("text");
        match url_with_scheme(self.block.str_attribute("url"), &LINK_SCHEMES) {
            Some(url) => format!("{text}: {url}"),
            None => text,
        }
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
