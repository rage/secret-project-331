use headless_lms_models::email_layouts::EmailTheme;

use crate::email_processor::email_blocks::EmailBlockLoadDataInput;
use crate::email_processor::{EmailGutenbergBlock, callout_icon_file};
use crate::email_result::EmailResult;

use crate::prelude::*;

const CALLOUT_BACKGROUND_COLOR: &str = "#EDF3F2";
const CALLOUT_BORDER_COLOR: &str = "#DAE6E5";

/// Where the images the renderer links to are served from: `services/main-frontend/public/static/email`.
/// Sent emails keep linking to these files, so they must never be renamed or removed.
const EMAIL_ASSET_BASE_URL: &str = "https://courses.mooc.fi/static/email";

pub struct CalloutEmailBlock {
    pub block: EmailGutenbergBlock,
}

impl EmailBlock for CalloutEmailBlock {
    fn as_html(&self, inner_html: &str, _theme: EmailTheme) -> String {
        let icon_cell = match callout_icon_file(self.block.str_attribute("icon")) {
            Some(file) => format!(
                r#"<td class="email-callout-icon" width="24" valign="top" style="width: 24px; padding: 20px 0 20px 20px; border: 0;"><img src="{EMAIL_ASSET_BASE_URL}/{file}" width="24" height="24" alt="" style="display: block; width: 24px; height: 24px; margin: 1px 0 0; border: 0; border-radius: 0;"></td>"#
            ),
            None => String::new(),
        };
        let body_padding = if icon_cell.is_empty() {
            "20px"
        } else {
            "20px 20px 20px 14px"
        };
        let title = match self.block.rich_text("title").as_str() {
            "" => String::new(),
            title => format!(
                r#"<p class="email-callout-title" style="margin: 0 0 6px;"><strong>{title}</strong></p>"#
            ),
        };
        format!(
            r#"<table role="presentation" class="email-callout" width="100%" cellpadding="0" cellspacing="0" border="0" bgcolor="{CALLOUT_BACKGROUND_COLOR}" style="width: 100%; background-color: {CALLOUT_BACKGROUND_COLOR}; border: 1px solid {CALLOUT_BORDER_COLOR}; border-radius: 8px; border-collapse: separate;"><tr>{icon_cell}<td class="email-callout-body" valign="top" style="padding: {body_padding}; border: 0;">{title}{inner_html}</td></tr></table>"#
        )
    }

    fn as_plaintext(&self, inner_plaintext: &str) -> String {
        [
            self.block.rich_text_as_text("title"),
            inner_plaintext.to_owned(),
        ]
        .into_iter()
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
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
