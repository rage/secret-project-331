use crate::prelude::*;

use models::teacher_newsletter_items::TeacherNewsletterItem;

pub(crate) struct TeacherNewsletterEmailBlock {
    pub newsletter_items: Vec<TeacherNewsletterItem>,
}
