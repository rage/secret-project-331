use headless_lms_models::email_layouts::EmailTheme;

use crate::email_processor::EmailGutenbergBlock;
use crate::email_processor::email_blocks::EmailBlockLoadDataInput;
use crate::email_result::EmailResult;

use crate::prelude::*;

pub struct SeparatorEmailBlock;

impl EmailBlock for SeparatorEmailBlock {
    fn as_html(&self, _inner_html: &str, _theme: EmailTheme) -> String {
        // Tables, not <hr> or a sized <div>: Outlook desktop ignores their borders, heights and margins.
        r##"<table role="presentation" class="email-separator" width="100%" cellpadding="0" cellspacing="0" border="0"><tr><td height="1" style="height: 1px; font-size: 1px; line-height: 1px; mso-line-height-rule: exactly; border-top: 1px solid #DDDEE0;">&nbsp;</td></tr></table>"##.to_string()
    }

    fn as_plaintext(&self, _inner_text: &str) -> String {
        "---".to_string()
    }

    async fn load_data(
        _conn: &mut PgConnection,
        _email_block_load_data_input: &EmailBlockLoadDataInput,
        _email_gutenberg_block: EmailGutenbergBlock,
    ) -> EmailResult<Self> {
        Ok(Self)
    }
}
