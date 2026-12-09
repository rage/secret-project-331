use crate::email_processor::EmailGutenbergBlock;
use crate::email_processor::email_blocks::EmailBlockLoadDataInput;
use crate::email_result::EmailResult;

use crate::prelude::*;

use models::courses::all_courses_with_role_teacher_for_user;
use models::teacher_newsletter_delivery_periods::get_teacher_newsletter_period_by_email_delivery_id;
use models::teacher_newsletter_items::{TeacherNewsletterItem, get_newsletter_items};

#[derive(Debug, Clone, PartialEq)]
pub struct TeacherNewsletterEmailBlock {
    pub newsletter_items: Vec<TeacherNewsletterItem>,
}

pub enum EmailBlockFormat {
    Html,
    Text,
}

impl TeacherNewsletterEmailBlock {
    fn section_block(
        &self,
        format: &EmailBlockFormat,
        count_total: i32,
        count_period: i32,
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

    fn stats_block(&self, format: &EmailBlockFormat, count: i32, label: &str) -> String {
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
    fn as_html(&self, _inner_html: &str) -> String {
        let mut result: Vec<String> = Vec::new();
        for item in &self.newsletter_items {
            let cheaters = self.section_block(
                &EmailBlockFormat::Html,
                item.flagged_cheaters_count_total,
                item.flagged_cheaters_count_period,
                "Suspected cheaters",
                "Students flagged by automatic detection as possible cheaters.",
                format!(
                    "base_url/manage/courses/{}/other/cheaters/suspected",
                    item.course_id
                ),
            );

            let feedback = self.section_block(
                &EmailBlockFormat::Html,
                item.unread_feedback_count_total,
                item.unread_feedback_count_period,
                "Feedback",
                "Unread feedback from students.",
                format!(
                    "base_url/manage/courses/{}/feedback/feedback/unread",
                    item.course_id
                ),
            );

            let proposals = self.section_block(
                &EmailBlockFormat::Html,
                item.proposal_count_total,
                item.proposal_count_period,
                "Proposals",
                "Proposals suggested by students regarding course material.",
                format!(
                    "base_url/manage/courses/{}/feedback/change-requests/pending",
                    item.course_id
                ),
            );

            let returned = self.stats_block(
                &EmailBlockFormat::Html,
                item.exercise_submitters_count_period,
                "Students returned exercises",
            );

            let completed = self.stats_block(
                &EmailBlockFormat::Html,
                item.completed_course_count_period,
                "Students completed course",
            );

            let started = self.stats_block(
                &EmailBlockFormat::Html,
                item.started_course_count_period,
                "Students started course",
            );

            let aa = format!(
                r#"<h2 style="font-family: sans-serif; font-size: 24px; margin: 24px 0 12px; color: #1a2333;">{}</h2>
                {cheaters}
                {feedback}
                {proposals}
                <table style="width: 100%; border-collapse: separate; border-spacing: 5px; table-layout: fixed; padding-bottom: 24px;">
                    <tbody>
                        <tr>{returned}{completed}{started}</tr>
                    </tbody>
                </table>"#,
                "escape_html(course_name)"
            );
            result.push(aa);
        }
        result.join(" ")
    }

    fn as_plaintext(&self, _inner_plaintext: &str) -> String {
        let mut result: Vec<String> = Vec::new();
        for item in &self.newsletter_items {
            let cheaters = self.section_block(
                &EmailBlockFormat::Text,
                item.flagged_cheaters_count_total,
                item.flagged_cheaters_count_period,
                "Suspected cheaters",
                "Students flagged by automatic detection as possible cheaters.",
                format!(
                    "base_url/manage/courses/{}/other/cheaters/suspected",
                    item.course_id
                ),
            );

            let feedback = self.section_block(
                &EmailBlockFormat::Text,
                item.unread_feedback_count_total,
                item.unread_feedback_count_period,
                "Feedback",
                "Unread feedback from students.",
                format!(
                    "base_url/manage/courses/{}/feedback/feedback/unread",
                    item.course_id
                ),
            );

            let proposals = self.section_block(
                &EmailBlockFormat::Text,
                item.proposal_count_total,
                item.proposal_count_period,
                "Proposals",
                "Proposals suggested by students regarding course material.",
                format!(
                    "base_url/manage/courses/{}/feedback/change-requests/pending",
                    item.course_id
                ),
            );

            let returned = self.stats_block(
                &EmailBlockFormat::Text,
                item.exercise_submitters_count_period,
                "Students returned exercises",
            );

            let completed = self.stats_block(
                &EmailBlockFormat::Text,
                item.completed_course_count_period,
                "Students completed course",
            );

            let started = self.stats_block(
                &EmailBlockFormat::Text,
                item.started_course_count_period,
                "Students started course",
            );

            let aa = format!(
                "course_name\n\n{cheaters}{feedback}{proposals}{started}{returned}{completed}\n\n"
            );

            result.push(aa);
        }
        result.join(" ")
    }

    async fn load_data(
        conn: &mut PgConnection,
        email_block_load_data_input: &EmailBlockLoadDataInput,
        _email_gutenberg_block: EmailGutenbergBlock,
    ) -> EmailResult<Self> {
        let EmailBlockLoadDataInput {
            email_delivery_id,
            user_id,
        } = email_block_load_data_input;
        let courses = all_courses_with_role_teacher_for_user(conn, Some(*user_id)).await?;

        let course_ids: Vec<Uuid> = courses.iter().map(|course| course.id).collect();

        let period =
            get_teacher_newsletter_period_by_email_delivery_id(conn, *email_delivery_id).await?;

        let period_start = period.period_start;
        let period_end = period.period_end;

        let newsletter_items =
            get_newsletter_items(conn, &course_ids, period_start, period_end).await?;

        Ok(Self { newsletter_items })
    }
}
