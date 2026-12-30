pub mod button;
pub mod buttons;
pub mod callout;
pub mod code;
pub mod heading;
pub mod image;
pub mod list;
pub mod list_item;
pub mod one_time_code;
pub mod paragraph;
pub mod quote;
pub mod separator;
pub mod spacer;
pub mod table;
pub mod teacher_newsletter;

use headless_lms_models::email_layouts::EmailTheme;

use crate::email_processor::EmailGutenbergBlock;
use crate::email_processor::email_blocks::button::ButtonEmailBlock;
use crate::email_processor::email_blocks::buttons::ButtonsEmailBlock;
use crate::email_processor::email_blocks::callout::CalloutEmailBlock;
use crate::email_processor::email_blocks::code::CodeEmailBlock;
use crate::email_processor::email_blocks::heading::HeadingEmailBlock;
use crate::email_processor::email_blocks::image::ImageEmailBlock;
use crate::email_processor::email_blocks::list::ListEmailBlock;
use crate::email_processor::email_blocks::list_item::ListItemEmailBlock;
use crate::email_processor::email_blocks::one_time_code::OneTimeCodeEmailBlock;
use crate::email_processor::email_blocks::paragraph::ParagraphEmailBlock;
use crate::email_processor::email_blocks::quote::QuoteEmailBlock;
use crate::email_processor::email_blocks::separator::SeparatorEmailBlock;
use crate::email_processor::email_blocks::spacer::SpacerEmailBlock;
use crate::email_processor::email_blocks::table::TableEmailBlock;
use crate::email_processor::email_blocks::teacher_newsletter::TeacherNewsletterEmailBlock;
use crate::email_result::EmailResult;
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EmailBlockLoadDataInput {
    pub email_delivery_id: Uuid,
    pub user_id: Option<Uuid>,
    pub base_url: String,
}

pub enum EmailBlockType {
    ButtonEmailBlock(ButtonEmailBlock),
    ButtonsEmailBlock(ButtonsEmailBlock),
    CalloutEmailBlock(CalloutEmailBlock),
    CodeEmailBlock(CodeEmailBlock),
    HeadingEmailBlock(HeadingEmailBlock),
    ImageEmailBlock(ImageEmailBlock),
    ListEmailBlock(ListEmailBlock),
    ListItemEmailBlock(ListItemEmailBlock),
    OneTimeCodeEmailBlock(OneTimeCodeEmailBlock),
    ParagraphEmailBlock(ParagraphEmailBlock),
    QuoteEmailBlock(QuoteEmailBlock),
    SeparatorEmailBlock(SeparatorEmailBlock),
    SpacerEmailBlock(SpacerEmailBlock),
    TableEmailBlock(TableEmailBlock),
    TeacherNewsletterEmailBlock(TeacherNewsletterEmailBlock),
}

pub(crate) trait EmailBlock: Sized {
    fn as_html(&self, inner_html: &str, theme: EmailTheme) -> String;
    fn as_plaintext(&self, inner_plain_text: &str) -> String;
    async fn load_data(
        conn: &mut PgConnection,
        email_block_load_data_input: &EmailBlockLoadDataInput,
        email_gutenberg_block: EmailGutenbergBlock,
    ) -> EmailResult<Self>;
}
