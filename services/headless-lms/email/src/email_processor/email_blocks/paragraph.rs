use headless_lms_models::email_layouts::EmailTheme;

use crate::email_processor::EmailGutenbergBlock;
use crate::email_processor::email_blocks::EmailBlockLoadDataInput;
use crate::email_result::EmailResult;

use crate::prelude::*;

pub struct ParagraphEmailBlock {
    pub block: EmailGutenbergBlock,
}

impl EmailBlock for ParagraphEmailBlock {
    fn as_html(&self, _inner_html: &str, _theme: EmailTheme) -> String {
        let content = self.block.rich_text("content");
        // Inline, not `h1 + p` in the shell: Gmail and Outlook ignore sibling selectors.
        if self.block.has_style("lead") {
            format!(
                r#"<p class="email-lead" style="font-size: 18px; line-height: 28px;">{content}</p>"#
            )
        } else {
            format!("<p>{content}</p>")
        }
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
