use headless_lms_models::{email_layouts::EmailTheme, prelude::PgConnection};
use once_cell::sync::Lazy;

use crate::{
    email_processor::{
        EmailGutenbergBlock,
        email_blocks::{EmailBlock, EmailBlockLoadDataInput},
        html_to_text, rich_text_sanitizer, sanitize_rich_text,
    },
    email_result::EmailResult,
};

static RICH_TEXT_SANITIZER: Lazy<ammonia::Builder<'static>> =
    Lazy::new(|| rich_text_sanitizer(&[]));

pub struct TableEmailBlock {
    pub block: EmailGutenbergBlock,
}

impl EmailBlock for TableEmailBlock {
    fn as_html(&self, _inner_html: &str, _theme: EmailTheme) -> String {
        let section = |name: &str, tag: &str| {
            let rows = self.block.table_rows(name);
            if rows.is_empty() {
                return String::new();
            }
            let rows: String = rows
                .iter()
                .map(|cells| {
                    let cells: String = cells
                        .iter()
                        .map(|cell| {
                            let mut spans = String::new();
                            if let Some(colspan) = cell.colspan {
                                spans.push_str(&format!(r#" colspan="{colspan}""#));
                            }
                            if let Some(rowspan) = cell.rowspan {
                                spans.push_str(&format!(r#" rowspan="{rowspan}""#));
                            }
                            format!(
                                "<{tag}{spans}>{}</{tag}>",
                                sanitize_rich_text(cell.content, &RICH_TEXT_SANITIZER),
                                tag = cell.tag
                            )
                        })
                        .collect();
                    format!("<tr>{cells}</tr>")
                })
                .collect();
            format!("<{tag}>{rows}</{tag}>")
        };
        let caption = match self.block.rich_text("caption").as_str() {
            "" => String::new(),
            caption => format!("<caption>{caption}</caption>"),
        };
        format!(
            "<table>{caption}{}{}{}</table>",
            section("head", "thead"),
            section("body", "tbody"),
            section("foot", "tfoot")
        )
    }

    fn as_plaintext(&self, _inner_plaintext: &str) -> String {
        let mut lines = vec![];
        let caption = self.block.rich_text_as_text("caption");
        if !caption.is_empty() {
            lines.push(caption);
        }
        for section in ["head", "body", "foot"] {
            for cells in self.block.table_rows(section) {
                let cells: Vec<String> = cells
                    .iter()
                    .map(|cell| {
                        html_to_text(&sanitize_rich_text(cell.content, &RICH_TEXT_SANITIZER))
                    })
                    .collect();
                lines.push(cells.join(" | "));
            }
        }
        lines.join("\n")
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
