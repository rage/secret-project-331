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

use crate::email_processor::EmailGutenbergBlock;
use crate::email_result::EmailResult;
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EmailBlockLoadDataInput {
    pub email_delivery_id: Uuid,
    pub user_id: Uuid,
}

pub(crate) enum EmailBlockType {
    ButtonEmailBlock,
    ButtonsEmailBlock,
    CalloutEmailBlock,
    CodeEmailBlock,
    HeadingEmailBlock,
    ImageEmailBlock,
    ListEmailBlock,
    ListItemEmailBlock,
    OneTimeCodeEmailBlock,
    ParagraphEmailBlock,
    QuoteEmailBlock,
    SeparatorEmailBlock,
    SpacerEmailBlock,
    TableEmailBlock,
    TeacherNewsletterEmailBlock,
}

pub(crate) trait EmailBlock: Sized {
    fn as_html(&self) -> String;
    fn as_plaintext(&self) -> String;
    async fn load_data(
        conn: &mut PgConnection,
        email_block_load_data_input: EmailBlockLoadDataInput,
        email_gutenberg_block: EmailGutenbergBlock,
    ) -> EmailResult<Self>;
}
