use headless_lms_models::email_layouts::EmailTheme;
use headless_lms_models::prelude::serde_json::Value;

use crate::email_processor::EmailGutenbergBlock;
use crate::email_processor::email_blocks::EmailBlockLoadDataInput;
use crate::email_result::EmailResult;

use crate::prelude::*;

pub struct HeadingEmailBlock {
    pub block: EmailGutenbergBlock,
}

impl EmailBlock for HeadingEmailBlock {
    fn as_html(&self, _inner_html: &str, _theme: EmailTheme) -> String {
        let level = self
            .block
            .attributes
            .get("level")
            .and_then(Value::as_u64)
            .filter(|level| (1..=6).contains(level))
            .unwrap_or(2);
        format!("<h{level}>{}</h{level}>", self.block.rich_text("content"))
    }

    fn as_plaintext(&self, _inner_plaintext: &str) -> String {
        self.block.rich_text_as_text("content")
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
