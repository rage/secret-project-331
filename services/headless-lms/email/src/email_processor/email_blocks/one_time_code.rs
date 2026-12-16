use headless_lms_models::email_layouts::EmailTheme;
use headless_lms_utils::strings::escape_html;

use crate::email_processor::EmailGutenbergBlock;
use crate::email_processor::email_blocks::EmailBlockLoadDataInput;
use crate::email_result::EmailResult;

use crate::prelude::*;

pub struct OneTimeCodeEmailBlock {
    pub block: EmailGutenbergBlock,
}

const ONE_TIME_CODE_BACKGROUND_COLOR: &str = "#F7F8F9";
const ONE_TIME_CODE_BORDER_COLOR: &str = "#DDDEE0";
const ONE_TIME_CODE_TEXT_COLOR: &str = "#1A2333";
const ONE_TIME_CODE_FONT_FAMILY: &str =
    "SFMono-Regular, Menlo, Consolas, 'Liberation Mono', 'Courier New', monospace";

impl EmailBlock for OneTimeCodeEmailBlock {
    fn as_html(&self, _inner_html: &str, _theme: EmailTheme) -> String {
        let code = self.block.str_attribute("code").trim();
        if code.is_empty() {
            return String::new();
        }
        // The extra left padding offsets the letter-spacing trailing the last character.
        format!(
            r#"<table role="presentation" class="email-one-time-code" width="100%" cellpadding="0" cellspacing="0" border="0" bgcolor="{ONE_TIME_CODE_BACKGROUND_COLOR}" style="width: 100%; margin: 0 0 18px; background-color: {ONE_TIME_CODE_BACKGROUND_COLOR}; border: 1px solid {ONE_TIME_CODE_BORDER_COLOR}; border-radius: 6px; border-collapse: separate;"><tr><td align="center" style="padding: 16px 16px 16px 20px; border: 0; text-align: center; font-family: {ONE_TIME_CODE_FONT_FAMILY}; font-size: 22px; line-height: 30px; mso-line-height-rule: exactly; font-weight: 600; letter-spacing: 4px; color: {ONE_TIME_CODE_TEXT_COLOR}; overflow-wrap: anywhere; word-break: break-word; user-select: all;">{}</td></tr></table>"#,
            escape_html(code)
        )
    }

    fn as_plaintext(&self, _inner_text: &str) -> String {
        self.block.str_attribute("code").trim().to_string()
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
