use headless_lms_base::config::ApplicationConfiguration;
use headless_lms_base::error::backend_error::BackendError;
use headless_lms_models::{
    application_task_default_language_models::TaskLMSpec,
    chatbot_conversation_message_messages::MessageRole,
    course_module_ending_questions_answers::CourseModuleEndingQuestionWithAnswer,
};

use crate::{
    azure_chatbot::azure::protocol::{InputItem, LLMRequestResponseFormatParam},
    chatbot_error::chatbot_err,
    llm_utils::{
        APIInputMessage, MessageContent, get_params_for_model, request_structured_json,
        string_list_response_format,
    },
    prelude::{ChatbotError, ChatbotErrorType, ChatbotResult},
};

/// Shape of the structured LLM output response, defined by the JSONSchema in
/// [response_format]
#[derive(serde::Deserialize)]
struct FollowUpQuestionResponse {
    questions: Vec<String>,
}

/// Names this feature's structured output to Azure. The test-mode mock Azure API picks its canned
/// answer for this feature by this name.
pub const RESPONSE_FORMAT_NAME: &str = "FollowUpQuestionResponse";

/// The structured output format the LLM is asked to answer in. Must stay in
/// sync with [FollowUpQuestionResponse].
fn response_format() -> LLMRequestResponseFormatParam {
    string_list_response_format(RESPONSE_FORMAT_NAME, "questions")
}

const SYSTEM_PROMPT: &str = r#"todo
"#;

const USER_PROMPT: &str = r#"Give 2-3 follow-up questions."#;

fn format_end_questions_answers(
    mut end_questions: Vec<CourseModuleEndingQuestionWithAnswer>,
) -> String {
    end_questions.sort_by_key(|x| x.question_serial_number);
    let lol: Vec<String> = end_questions
        .iter()
        .map(|x| {
            let mut res = format!(
                "Question {}:\n\"{}\"",
                x.question_serial_number, x.question_text
            );
            if let Some(labels) = &x.select_labels {
                let l: String = labels
                    .iter()
                    .map(|y| format!("[{}]", y))
                    .collect::<Vec<String>>()
                    .join(" ");
                let s = x
                    .answer_select_value
                    .to_owned()
                    .map(|m| format!("[{}]", m))
                    .unwrap_or("No selection".to_string());
                res += &format!("\nSelect one:\nOptions: {}\nStudent's selection: {}", l, s);
            }
            if let Some(labels) = &x.multi_select_labels {
                let l: String = labels
                    .iter()
                    .map(|y| format!("[{}]", y))
                    .collect::<Vec<String>>()
                    .join(" ");
                let s = x
                    .answer_multi_select_value
                    .to_owned()
                    .map(|m| format!("[{}]", m.join(", ")))
                    .unwrap_or("No selection".to_string());
                res += &format!(
                    "\nSelect multible:\nOptions: {}\nStudent's selection: {}",
                    l, s
                );
            }
            if let Some(ins) = &x.question_free_text_instruction {
                res += &format!("\nInstructions: \"{}\"", ins)
            }
            if let Some(ans) = &x.answer_text_value {
                res += &format!("\nStudent answer: \"{}\"", ans)
            }
            res
        })
        .collect();
    lol.join("\n\n")
}

pub async fn generate_follow_up_end_questions(
    app_config: &ApplicationConfiguration,
    task_lm: TaskLMSpec,
    end_questions: Vec<CourseModuleEndingQuestionWithAnswer>,
) -> ChatbotResult<Vec<String>> {
    let prompt = SYSTEM_PROMPT.to_owned()
        + &"Questions and student's answers:\n\n"
        + &format_end_questions_answers(end_questions);

    let system_prompt = APIInputMessage {
        message_type: InputItem::Message {
            role: MessageRole::System,
            content: MessageContent::Text(prompt),
        },
    };

    let user_prompt = APIInputMessage {
        message_type: InputItem::Message {
            role: MessageRole::User,
            content: MessageContent::Text(USER_PROMPT.to_string()),
        },
    };

    // if the model supports it, we want the LLM to reason in this task
    let (params, max_output_tokens) = (
        get_params_for_model(&task_lm.model, &task_lm.model_type, None),
        Some(7000),
    );

    let response: FollowUpQuestionResponse = request_structured_json(
        vec![system_prompt, user_prompt],
        task_lm.model.to_owned(),
        params,
        max_output_tokens,
        response_format(),
        app_config,
        || {
            chatbot_err!(
                ChatbotMessageSuggestError,
                "The end question follow up generation LLM returned an incorrectly formatted response."
                    .to_string()
            )
        },
    )
    .await?;

    Ok(response.questions)
}

#[cfg(test)]
mod tests {
    use chrono::DateTime;
    use headless_lms_models::course_module_ending_questions_answers::CourseModuleEndingQuestionWithAnswer;
    use uuid::Uuid;

    use crate::end_question_follow_up_questions::format_end_questions_answers;

    #[test]
    fn test_formatting() {
        let student_answer = CourseModuleEndingQuestionWithAnswer {
            question_id: Uuid::nil(),
            answer_id: Uuid::nil(),
            answer_created_at: DateTime::default(),
            answer_updated_at: DateTime::default(),
            answer_deleted_at: None,
            user_id: Uuid::nil(),
            course_module_id: Uuid::nil(),
            question_serial_number: 1,
            question_text: "What did you learn on the course?".to_string(),
            question_free_text_instruction: Some("Elaborate".to_string()),
            select_labels: Some(vec![
                "Well".to_string(),
                "Ok".to_string(),
                "Poorly".to_string(),
            ]),
            multi_select_labels: Some(vec![
                "I learned something interesting".to_string(),
                "I learned something useful".to_string(),
                "I learned something fun".to_string(),
            ]),
            answer_text_value: Some(
                "I think i did ok good on the course and i spent a lot of time on the exercises"
                    .to_string(),
            ),
            answer_select_value: Some("Ok".to_string()),
            answer_multi_select_value: Some(vec![
                "I learned something fun".to_string(),
                "I learned something useful".to_string(),
            ]),
        };
        let answers = vec![student_answer.to_owned(), student_answer.to_owned()];
        let formatted = format_end_questions_answers(answers);
        assert_eq!(
            "Question 1:\n\"What did you learn on the course?\"\nSelect one:\nOptions: [Well] [Ok] [Poorly]\nStudent's selection: [Ok]\nSelect multible:\nOptions: [I learned something interesting] [I learned something useful] [I learned something fun]\nStudent's selection: [I learned something fun, I learned something useful]\nInstructions: \"Elaborate\"\nStudent answer: \"I think i did ok good on the course and i spent a lot of time on the exercises\"\n\nQuestion 1:\n\"What did you learn on the course?\"\nSelect one:\nOptions: [Well] [Ok] [Poorly]\nStudent's selection: [Ok]\nSelect multible:\nOptions: [I learned something interesting] [I learned something useful] [I learned something fun]\nStudent's selection: [I learned something fun, I learned something useful]\nInstructions: \"Elaborate\"\nStudent answer: \"I think i did ok good on the course and i spent a lot of time on the exercises\"",
            formatted
        )
    }
}
