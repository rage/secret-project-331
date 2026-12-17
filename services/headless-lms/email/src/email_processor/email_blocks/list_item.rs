use headless_lms_models::email_layouts::EmailTheme;

use crate::email_processor::email_blocks::EmailBlockLoadDataInput;
use crate::email_processor::{EmailGutenbergBlock, list_to_plaintext};
use crate::email_result::EmailResult;

use crate::prelude::*;

pub struct ListItemEmailBlock {
    pub block: EmailGutenbergBlock,
}

impl EmailBlock for ListItemEmailBlock {
    fn as_html(&self, inner_html: &str, _theme: EmailTheme) -> String {
        format!("<li>{}{}</li>", self.block.rich_text("content"), inner_html)
    }

    fn as_plaintext(&self, _inner_plaintext: &str) -> String {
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
