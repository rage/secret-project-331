use headless_lms_models::email_layouts::EmailTheme;

use crate::email_processor::EmailGutenbergBlock;
use crate::email_processor::email_blocks::EmailBlockLoadDataInput;
use crate::email_result::EmailResult;

use crate::prelude::*;

pub struct SpacerEmailBlock {
    pub block: EmailGutenbergBlock,
}

impl EmailBlock for SpacerEmailBlock {
    fn as_html(&self, _inner_html: &str, _theme: EmailTheme) -> String {
        let height = self.block.spacer_height_px();
        format!(
            r#"<table role="presentation" class="email-spacer" width="100%" cellpadding="0" cellspacing="0" border="0"><tr><td height="{height}" style="height: {height}px; font-size: {height}px; line-height: {height}px; mso-line-height-rule: exactly; padding: 0; border: 0;">&nbsp;</td></tr></table>"#
        )
    }

    fn as_plaintext(&self, _inner_plaintext: &str) -> String {
        String::new()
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
