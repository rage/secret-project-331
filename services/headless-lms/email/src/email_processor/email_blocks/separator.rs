use crate::email_processor::EmailGutenbergBlock;
use crate::email_processor::email_blocks::EmailBlockLoadDataInput;
use crate::email_result::EmailResult;

use crate::prelude::*;

pub struct SeparatorEmailBlock {
    block: EmailGutenbergBlock,
}

impl EmailBlock for SeparatorEmailBlock {
    fn as_html(&self) -> String {
        r##"<table role="presentation" class="email-separator" width="100%" cellpadding="0" cellspacing="0" border="0"><tr><td height="1" style="height: 1px; font-size: 1px; line-height: 1px; mso-line-height-rule: exactly; border-top: 1px solid #DDDEE0;">&nbsp;</td></tr></table>"##.to_string()
    }

    fn as_plaintext(&self) -> String {
        "---".to_string()
    }

    async fn load_data(
        _conn: &mut PgConnection,
        _email_block_load_data_input: EmailBlockLoadDataInput,
        email_gutenberg_block: EmailGutenbergBlock,
    ) -> EmailResult<Self> {
        Ok(Self {
            block: email_gutenberg_block,
        })
    }
}
