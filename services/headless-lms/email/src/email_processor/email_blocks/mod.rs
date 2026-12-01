pub mod email_block_errors;
pub mod teacher_newsletter;

use crate::prelude::*;
use email_block_errors::EmailBlockResult;

pub(crate) struct EmailBlockLoadDataInput {
    pub email_delivery_id: Uuid,
    pub user_id: Uuid,
}

pub(crate) trait EmailBlock: Sized {
    fn as_html(&self) -> String;
    fn as_plaintext(&self) -> String;
    async fn load_data(
        conn: &mut PgConnection,
        email_block_load_data_input: EmailBlockLoadDataInput,
    ) -> EmailBlockResult<Self>;
}
