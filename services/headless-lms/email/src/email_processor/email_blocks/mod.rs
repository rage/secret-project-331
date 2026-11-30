pub mod teacher_newsletter;

use crate::prelude::*;

pub(crate) struct EmailBlockLoadDataInput {
    pub email_delivery_id: Uuid,
    pub user_id: Uuid,
}

pub(crate) trait EmailBlock {
    fn as_html(&self) -> String;
    fn as_plaintext(&self) -> String;
    fn load_data(
        conn: &mut PgConnection,
        email_block_load_data_input: EmailBlockLoadDataInput,
    ) -> Self;
}
