use headless_lms_models::email_layouts::EmailTheme;

use crate::email_processor::EmailGutenbergBlock;
use crate::email_processor::email_blocks::EmailBlockLoadDataInput;
use crate::email_result::EmailResult;

use crate::prelude::*;

pub struct ButtonsEmailBlock;

impl EmailBlock for ButtonsEmailBlock {
    fn as_html(&self, inner_html: &str, _theme: EmailTheme) -> String {
        format!(r#"<div class="email-buttons">{}</div>"#, inner_html)
    }

    fn as_plaintext(&self, inner_plaintext: &str) -> String {
        inner_plaintext.replace("\n\n", "\n")
    }

    async fn load_data(
        _conn: &mut PgConnection,
        _email_block_load_data_input: &EmailBlockLoadDataInput,
        _email_gutenberg_block: EmailGutenbergBlock,
    ) -> EmailResult<Self> {
        Ok(Self)
    }
}
