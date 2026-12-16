use headless_lms_models::email_layouts::EmailTheme;
use headless_lms_models::prelude::serde_json::Value;

use crate::email_processor::email_blocks::EmailBlockLoadDataInput;
use crate::email_processor::{EmailGutenbergBlock, list_to_plaintext};
use crate::email_result::EmailResult;

use crate::prelude::*;

pub struct ListEmailBlock {
    pub block: EmailGutenbergBlock,
}

impl EmailBlock for ListEmailBlock {
    fn as_html(&self, inner_html: &str, _theme: EmailTheme) -> String {
        if !self.block.is_ordered() {
            return format!("<ul>{inner_html}</ul>");
        }
        let start = match self.block.attributes.get("start").and_then(Value::as_i64) {
            Some(start) => format!(r#" start="{start}""#),
            None => String::new(),
        };
        let reversed = if self.block.is_reversed() {
            " reversed"
        } else {
            ""
        };
        format!("<ol{start}{reversed}>{inner_html}</ol>")
    }

    fn as_plaintext(&self, _inner_text: &str) -> String {
        list_to_plaintext(&self.block, 0)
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
