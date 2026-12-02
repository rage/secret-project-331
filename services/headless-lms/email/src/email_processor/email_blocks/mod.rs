pub mod teacher_newsletter;

use crate::email_result::EmailResult;
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EmailBlockLoadDataInput {
    pub email_delivery_id: Uuid,
    pub user_id: Uuid,
}

pub(crate) trait EmailBlock: Sized {
    fn as_html(&self) -> String;
    fn as_plaintext(&self) -> String;
    fn render(&self, format: EmailBlockFormat) -> String;
    async fn load_data(
        conn: &mut PgConnection,
        email_block_load_data_input: EmailBlockLoadDataInput,
    ) -> EmailResult<Self>;
}

pub(crate) enum EmailBlockFormat {
    Html,
    Text,
}
