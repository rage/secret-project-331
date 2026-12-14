use headless_lms_models::email_layouts::EmailTheme;

use crate::email_processor::email_blocks::EmailBlockLoadDataInput;
use crate::email_processor::{EmailGutenbergBlock, html_to_preformatted_text};
use crate::email_result::EmailResult;

use crate::prelude::*;

pub struct CodeEmailBlock {
    pub block: EmailGutenbergBlock,
}

impl EmailBlock for CodeEmailBlock {
    fn as_html(&self, _inner_html: &str, _theme: EmailTheme) -> String {
        format!(
            "<pre class=\"email-code\"><code>{}</code></pre>",
            self.block.rich_text("content").replace("<br>", "\n")
        )
    }

    fn as_plaintext(&self, _inner_plaintext: &str) -> String {
        html_to_preformatted_text(&self.block.rich_text("content"))
            .lines()
            .map(|line| format!("    {line}").trim_end().to_string())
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
