use headless_lms_models::email_layouts::EmailTheme;
use headless_lms_utils::strings::escape_html;

use crate::email_processor::email_blocks::EmailBlockLoadDataInput;
use crate::email_processor::{EmailGutenbergBlock, url_with_scheme};
use crate::email_result::EmailResult;

use crate::prelude::*;

pub struct ImageEmailBlock {
    pub block: EmailGutenbergBlock,
}

const IMAGE_SCHEMES: [&str; 2] = ["https", "http"];
const LINK_SCHEMES: [&str; 3] = ["https", "http", "mailto"];

impl EmailBlock for ImageEmailBlock {
    fn as_html(&self, _inner_html: &str, _theme: EmailTheme) -> String {
        // The width attribute is for Outlook desktop, which ignores CSS widths on images.
        let img = match url_with_scheme(self.block.str_attribute("url"), &IMAGE_SCHEMES) {
            Some(src) => {
                let width = self.block.image_width_px();
                format!(
                    r#"<img src="{}" alt="{}" width="{width}" style="width: 100%; max-width: {width}px; height: auto;">"#,
                    escape_html(src),
                    escape_html(self.block.image_alt())
                )
            }
            None => String::new(),
        };
        let img = match url_with_scheme(self.block.str_attribute("href"), &LINK_SCHEMES) {
            Some(href) if !img.is_empty() => {
                format!(r#"<a href="{}">{img}</a>"#, escape_html(href))
            }
            _ => img,
        };
        match self.block.rich_text("caption").as_str() {
            "" => img,
            caption => format!(
                r#"<div class="email-image">{img}<p class="email-image-caption">{caption}</p></div>"#
            ),
        }
    }

    fn as_plaintext(&self, _inner_plaintext: &str) -> String {
        let alt = self.block.image_alt().replace('"', "");
        let image = url_with_scheme(self.block.str_attribute("url"), &IMAGE_SCHEMES).map(|url| {
            match (
                url_with_scheme(self.block.str_attribute("href"), &LINK_SCHEMES),
                alt.as_str(),
            ) {
                (Some(href), "") => href.to_string(),
                (Some(href), alt) => format!("{alt}: {href}"),
                (None, "") => format!("<{url}>"),
                (None, alt) => format!("\"{alt}\", <{url}>"),
            }
        });
        let caption = Some(self.block.rich_text_as_text("caption")).filter(|text| !text.is_empty());
        image
            .into_iter()
            .chain(caption)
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
