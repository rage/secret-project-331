use crate::email_processor::email_blocks::EmailBlockLoadDataInput;
use crate::email_processor::email_blocks::email_block_errors::EmailBlockResult;
use crate::prelude::*;

use models::courses::all_courses_with_role_teacher_for_user;
use models::teacher_newsletter_delivery_periods::get_teacher_newsletter_period_by_email_delivery_id;
use models::teacher_newsletter_items::{TeacherNewsletterItem, get_newsletter_items};

pub(crate) struct TeacherNewsletterEmailBlock {
    pub newsletter_items: Vec<TeacherNewsletterItem>,
}

impl EmailBlock for TeacherNewsletterEmailBlock {
    fn as_html(&self) -> String {
        todo!()
    }

    fn as_plaintext(&self) -> String {
        todo!()
    }

    async fn load_data(
        conn: &mut PgConnection,
        email_block_load_data_input: super::EmailBlockLoadDataInput,
    ) -> EmailBlockResult<Self> {
        let EmailBlockLoadDataInput {
            email_delivery_id,
            user_id,
        } = email_block_load_data_input;
        let courses = all_courses_with_role_teacher_for_user(conn, Some(user_id)).await?;

        let course_ids: Vec<Uuid> = courses.iter().map(|course| course.id).collect();

        let period =
            get_teacher_newsletter_period_by_email_delivery_id(conn, email_delivery_id).await?;

        let period_start = period.period_start;
        let period_end = period.period_end;

        let newsletter_items =
            get_newsletter_items(conn, &course_ids, period_start, period_end).await?;

        Ok(Self { newsletter_items })
    }
}
