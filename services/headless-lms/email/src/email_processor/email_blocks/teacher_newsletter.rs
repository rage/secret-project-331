use crate::email_processor::email_blocks::{EmailBlockFormat, EmailBlockLoadDataInput};
use crate::email_result::EmailResult;

use crate::prelude::*;

use models::courses::all_courses_with_role_teacher_for_user;
use models::teacher_newsletter_delivery_periods::get_teacher_newsletter_period_by_email_delivery_id;
use models::teacher_newsletter_items::{TeacherNewsletterItem, get_newsletter_items};

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TeacherNewsletterEmailBlock {
    pub newsletter_items: Vec<TeacherNewsletterItem>,
}

impl TeacherNewsletterEmailBlock {
    fn section_block(
        &self,
        format: &EmailBlockFormat,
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

    fn stats_block(&self, format: &EmailBlockFormat, count: i64, label: &str) -> String {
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
        let mut result: Vec<String> = Vec::new();
        for item in &self.newsletter_items {
            let cheaters = &self.section_block(
                &format,
                item.flagged_cheaters_count_total,
                item.flagged_cheaters_count_period,
                "Suspected cheaters",
                "Students flagged by automatic detection as possible cheaters.",
                format!("/manage/courses//other/cheaters/suspected"),
            );

            let feedback = &self.section_block(
                &format,
                item.unread_feedback_count_total,
                item.unread_feedback_count_period,
                "Feedback",
                "Unread feedback from students.",
                format!("/manage/courses//feedback/feedback/unread"),
            );

            let proposals = &self.section_block(
                &format,
                item.proposal_count_total,
                item.proposal_count_period,
                "Proposals",
                "Proposals suggested by students regarding course material.",
                format!("/manage/courses//feedback/feedback/unread"),
            );

            let returned = &self.stats_block(
                &format,
                item.returned_exercises_count,
                "Students returned exercises",
            );

            let completed = &self.stats_block(
                &format,
                item.completed_course_count,
                "Students completed course",
            );

            let started = &self.stats_block(
                &format,
                item.started_course_count,
                "Students started course",
            );

            let aa = match format {
                EmailBlockFormat::Html => format!(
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
                ),
                EmailBlockFormat::Text => format!(
                    "course_name\n\n{cheaters}{feedback}{proposals}{started}{returned}{completed}\n\n"
                ),
            };
            result.push(aa);
        }
        result.join(" ")
    }

    async fn load_data(
        conn: &mut PgConnection,
        email_block_load_data_input: EmailBlockLoadDataInput,
    ) -> EmailResult<Self> {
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

// use headless_lms_utils::strings::escape_html;
// use uuid::Uuid;

// use crate::programs::teacher_newsletter::blocks::{section_block, stats_block};

// #[derive(Clone, Copy)]
// pub enum TeacherNewsletterItemFormat {
//     Html,
//     Text,
// }

// pub struct TeacherNewsletterItem {
//     pub base_url: String,
//     pub course_id: Uuid,
//     pub course_name: String,
//     pub returned_exercises_count: i64,
//     pub completed_course_count: i64,
//     pub started_course_count: i64,
//     pub flagged_cheaters_count_period: i64,
//     pub flagged_cheaters_count_total: i64,
//     pub unread_feedback_count_period: i64,
//     pub unread_feedback_count_total: i64,
//     pub proposal_count_period: i64,
//     pub proposal_count_total: i64,
// }

// impl TeacherNewsletterItem {
//     pub fn as_html(&self) -> String {
//         self.render(TeacherNewsletterItemFormat::Html)
//     }

//     pub fn as_text(&self) -> String {
//         self.render(TeacherNewsletterItemFormat::Text)
//     }

//     fn render(&self, format: TeacherNewsletterItemFormat) -> String {
//         let course_name = &self.course_name;
//         let base_url = &self.base_url;
//         let course_id = &self.course_id;

//         let cheaters = section_block(
//             format,
//             self.flagged_cheaters_count_total,
//             self.flagged_cheaters_count_period,
//             "Suspected cheaters",
//             "Students flagged by automatic detection as possible cheaters.",
//             format!("{base_url}/manage/courses/{course_id}/other/cheaters/suspected"),
//         );

//         let feedback = section_block(
//             format,
//             self.unread_feedback_count_total,
//             self.unread_feedback_count_period,
//             "Feedback",
//             "Unread feedback from students.",
//             format!("{base_url}/manage/courses/{course_id}/feedback/feedback/unread"),
//         );

//         let proposals = section_block(
//             format,
//             self.proposal_count_total,
//             self.proposal_count_period,
//             "Proposals",
//             "Proposals suggested by students regarding course material.",
//             format!("{base_url}/manage/courses/{course_id}/feedback/change-requests/pending"),
//         );

//         let returned = stats_block(
//             format,
//             self.returned_exercises_count,
//             "Students returned exercises",
//         );

//         let completed = stats_block(
//             format,
//             self.completed_course_count,
//             "Students completed course",
//         );

//         let started = stats_block(format, self.started_course_count, "Students started course");

//         match format {
//             TeacherNewsletterItemFormat::Html => format!(
//                 r#"<h2 style="font-family: sans-serif; font-size: 24px; margin: 24px 0 12px; color: #1a2333;">{}</h2>
//                 {cheaters}
//                 {feedback}
//                 {proposals}
//                 <table style="width: 100%; border-collapse: separate; border-spacing: 5px; table-layout: fixed; padding-bottom: 24px;">
//                     <tbody>
//                         <tr>{returned}{completed}{started}</tr>
//                     </tbody>
//                 </table>"#,
//                 escape_html(course_name)
//             ),
//             TeacherNewsletterItemFormat::Text => format!(
//                 "{course_name}\n\n{cheaters}{feedback}{proposals}{started}{returned}{completed}\n\n"
//             ),
//         }
//     }
// }
