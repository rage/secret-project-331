use crate::email_processor::email_blocks::error::EmailBlockResult;
use crate::email_processor::email_blocks::{EmailBlockFormat, EmailBlockLoadDataInput};

use crate::prelude::*;

use headless_lms_models::email_deliveries::Email;
use models::courses::all_courses_with_role_teacher_for_user;
use models::teacher_newsletter_delivery_periods::get_teacher_newsletter_period_by_email_delivery_id;
use models::teacher_newsletter_items::{TeacherNewsletterItem, get_newsletter_items};

pub(crate) struct TeacherNewsletterEmailBlock {
    pub newsletter_items: Vec<TeacherNewsletterItem>,
}

impl TeacherNewsletterEmailBlock {
    fn section_block(
        &self,
        format: EmailBlockFormat,
        count_total: i64,
        count_period: i64,
        title: &str,
        label: &str,
        link: String,
    ) -> String {
        match format {
            EmailBlockFormat::Html => {
                format!(
                    r#"
            <table style="border-collapse: separate; width: 100%; margin-bottom: 8px;">
                <tbody>
                    <tr>
                        <td style="border: 3px solid #EBEDEE; padding-left: 16px; border-radius: 12px;">
                            <h2 style="margin-top: 0; margin-bottom: 0; font-weight: 600;">{title}</h2>
                            <p>{label}</p>
                            <table style="margin-bottom: 0;">
                                <tbody>
                                    <tr>
                                        <td style="padding: 0; color: #1F6964; font-size: 32px; border: none; font-weight: bold;">{count_total}</td>
                                        <td style="border: none; padding: 0; padding-left: 5px;">(+{count_period} new)</td>
                                        <td style="border: none; padding: 0 5px;"></td>
                                        <td style="background-color: #1F6964; border-radius: 6px; mso-padding-alt: 2px 10px; padding: 2px 10px; border: none;">
                                          <a href="{link}" style="display: inline-block; font-size: 16px; line-height: 20px; font-weight: 600; color: #FFFFFF; text-decoration: none; border: none;" >Review</a>
                                        </td>
                                    </tr>
                                </tbody>
                            </table>
                            <span style="font-weight: 500;">Total</span>
                        </td>
                    </tr>
                </tbody>
            </table>
            "#
                )
            }
            EmailBlockFormat::Text => {
                format!("* {title}: {count_total} (+{count_period} new) — {label} Review: {link}\n")
            }
        }
    }

    fn stats_block(&self, format: EmailBlockFormat, count: i64, label: &str) -> String {
        match format {
            EmailBlockFormat::Html => {
                format!(
                    r#"
                <td class="stats-block" style="border: 3px solid #EBEDEE; border-radius: 12px;">
                    <p style="font-size: 32px; text-align: center; margin-top: 1rem; color: #1F6964; font-weight: bold;">{count}</p>
                    <p style="text-align: center; font-weight: 500;">{label}</p>
                </td>
                "#
                )
            }
            EmailBlockFormat::Text => format!("* {label}: {count}\n"),
        }
    }
}

impl EmailBlock for TeacherNewsletterEmailBlock {
    fn as_html(&self) -> String {
        self.render(EmailBlockFormat::Html)
    }

    fn as_plaintext(&self) -> String {
        self.render(EmailBlockFormat::Text)
    }

    fn render(&self, format: EmailBlockFormat) -> String {
        "Hello world".to_string()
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
