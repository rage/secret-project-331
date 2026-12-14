use crate::email_processor::EmailGutenbergBlock;
use crate::email_processor::email_blocks::EmailBlockLoadDataInput;

use std::collections::HashMap;

use crate::prelude::*;

use headless_lms_models::email_layouts::EmailTheme;
use headless_lms_utils::strings::escape_html;
use models::courses::all_courses_with_role_teacher_for_user;
use models::teacher_newsletter_delivery_periods::get_teacher_newsletter_period_by_email_delivery_id;
use models::teacher_newsletter_items::{TeacherNewsletterItem, get_newsletter_items};

#[derive(Debug, Clone, PartialEq)]
pub struct TeacherNewsletterEmailBlock {
    pub course_names: HashMap<Uuid, String>,
    pub newsletter_items: Vec<TeacherNewsletterItem>,
    pub base_url: String,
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

    fn summary_block(
        &self,
        format: &EmailBlockFormat,
        unread_feedback_count_total: i32,
        proposal_count_total: i32,
        flagged_cheaters_count_total: i32,
    ) -> String {
        match format {
            EmailBlockFormat::Html => {
                format!(
                    r#"
            <table style="width: 100%;">
                <tbody>
                    <tr>
                        <td style="border: none; background: #FAF6E3; border-left: 2px solid #E0C341;">
                            <h2 style="margin-top: 0;">Items waiting for review: </h2>
                            <ul>
                            {}
                            {}
                            {}
                            </ul>
                            <p style="font-weight: bold; margin-bottom: 0;">See individual courses below for details</p>
                        </td>
                    </tr>
                </tbody>
            </table>
        "#,
                    if unread_feedback_count_total > 0 {
                        format!("<li>{unread_feedback_count_total} unread feedback</li>")
                    } else {
                        String::new()
                    },
                    if proposal_count_total > 0 {
                        format!("<li>{proposal_count_total} pending proposals</li>")
                    } else {
                        String::new()
                    },
                    if flagged_cheaters_count_total > 0 {
                        format!("<li>{flagged_cheaters_count_total} flagged cheaters</li>")
                    } else {
                        String::new()
                    },
                )
            }
            EmailBlockFormat::Text => {
                format!(
                    "Items waiting for review:\n{}{}{}\nSee individual courses below for details\n\n",
                    if unread_feedback_count_total > 0 {
                        format!("* {unread_feedback_count_total} unread feedback\n")
                    } else {
                        String::new()
                    },
                    if proposal_count_total > 0 {
                        format!("* {proposal_count_total} pending proposals\n")
                    } else {
                        String::new()
                    },
                    if flagged_cheaters_count_total > 0 {
                        format!("* {flagged_cheaters_count_total} flagged cheaters\n")
                    } else {
                        String::new()
                    },
                )
            }
        }
    }

    fn render(&self, format: EmailBlockFormat) -> String {
        let unread_feedback_count_total: i32 = self
            .newsletter_items
            .iter()
            .map(|i| i.unread_feedback_count_total)
            .sum();
        let proposal_count_total: i32 = self
            .newsletter_items
            .iter()
            .map(|i| i.proposal_count_total)
            .sum();
        let flagged_cheaters_count_total: i32 = self
            .newsletter_items
            .iter()
            .map(|i| i.flagged_cheaters_count_total)
            .sum();

        let period_start_formatted = self.newsletter_items[0].period_start.format("%Y-%m-%d");
        let period_end_formatted = self.newsletter_items[0].period_end.format("%Y-%m-%d");

        let result = self.newsletter_items
            .iter()
            .map(|item| {
                let course_name = self
                    .course_names
                    .get(&item.course_id)
                    .map(|s| s.as_str())
                    .unwrap_or("Unknown course");

                let cheaters = self.section_block(
                    &format,
                    item.flagged_cheaters_count_total,
                    item.flagged_cheaters_count_period,
                    "Suspected cheaters",
                    "Students flagged by automatic detection as possible cheaters.",
                    format!(
                        "{}/manage/courses/{}/other/cheaters/suspected",
                        self.base_url,
                        item.course_id
                    ),
                );

                let feedback = self.section_block(
                    &format,
                    item.unread_feedback_count_total,
                    item.unread_feedback_count_period,
                    "Feedback",
                    "Unread feedback from students.",
                    format!(
                        "{}/manage/courses/{}/feedback/feedback/unread",
                        self.base_url,
                        item.course_id
                    ),
                );

                let proposals = self.section_block(
                    &format,
                    item.proposal_count_total,
                    item.proposal_count_period,
                    "Proposals",
                    "Proposals suggested by students regarding course material.",
                    format!(
                        "{}/manage/courses/{}/feedback/change-requests/pending",
                        self.base_url,
                        item.course_id
                    ),
                );

                let returned = self.stats_block(
                    &format,
                    item.exercise_submitters_count_period,
                    "Students returned exercises",
                );

                let completed = self.stats_block(
                    &format,
                    item.completed_course_count_period,
                    "Students completed course",
                );

                let started = self.stats_block(
                    &format,
                    item.started_course_count_period,
                    "Students started course",
                );

                match format {
                    EmailBlockFormat::Html => format!(
                        r#"<h2 style="font-family: sans-serif; font-size: 24px; margin: 24px 0 12px; color: #1a2333;">{}</h2> {cheaters} {feedback} {proposals} <table style="width: 100%; border-collapse: separate; border-spacing: 5px; table-layout: fixed; padding-bottom: 24px;"> <tbody> <tr>{returned}{completed}{started}</tr> </tbody> </table>"#,
                        escape_html(course_name)
                    ),
                    EmailBlockFormat::Text => format!(
                        "{course_name}\n\n{cheaters}{feedback}{proposals}{started}{returned}{completed}\n\n"
                    ),
                }
            })
            .collect::<Vec<_>>()
            .join(" ");

        let summary = if unread_feedback_count_total == 0
            && proposal_count_total == 0
            && flagged_cheaters_count_total == 0
        {
            String::new()
        } else {
            self.summary_block(
                &format,
                unread_feedback_count_total,
                proposal_count_total,
                flagged_cheaters_count_total,
            )
        };

        match format {
            EmailBlockFormat::Html => {
                format!(
                    r#"<h2 style="text-align: center; font-size: 32px; font-style: italic;">Weekly update</h2>
                    <p style="text-align: center; margin-bottom: 32px; font-style: italic;">({period_start_formatted} to {period_end_formatted})<p>
                    {summary}
                    {result}
                    "#
                )
            }
            EmailBlockFormat::Text => format!(
                "Weekly update ({period_start_formatted} to {period_end_formatted})\n{summary}\n{result}"
            ),
        }
    }
}

impl EmailBlock for TeacherNewsletterEmailBlock {
    fn as_html(&self, _inner_html: &str, _theme: EmailTheme) -> String {
        self.render(EmailBlockFormat::Html)
    }

    fn as_plaintext(&self, _inner_plaintext: &str) -> String {
        self.render(EmailBlockFormat::Text)
    }

    async fn load_data(
        conn: &mut PgConnection,
        email_block_load_data_input: &EmailBlockLoadDataInput,
        _email_gutenberg_block: EmailGutenbergBlock,
    ) -> EmailResult<Self> {
        let EmailBlockLoadDataInput {
            email_delivery_id,
            user_id,
            base_url,
        } = email_block_load_data_input;

        let Some(user_id) = *user_id else {
            return Err(email_err!(
                LoadingDataError,
                "Cannot load data for teacher newsletter email block due to missing user id"
            ));
        };

        let courses = all_courses_with_role_teacher_for_user(conn, user_id).await?;

        let course_ids: Vec<Uuid> = courses.iter().map(|course| course.id).collect();

        let course_names: HashMap<Uuid, String> =
            courses.into_iter().map(|c| (c.id, c.name)).collect();

        let period =
            get_teacher_newsletter_period_by_email_delivery_id(conn, *email_delivery_id).await?;

        let newsletter_items =
            get_newsletter_items(conn, &course_ids, period.period_start, period.period_end).await?;

        Ok(Self {
            course_names,
            newsletter_items,
            base_url: base_url.to_string(),
        })
    }
}
