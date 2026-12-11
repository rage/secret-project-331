use crate::controllers::mock_document_storage::{MOCK_DOCUMENTS, MockDocument};
use crate::prelude::*;
use headless_lms_chatbot::{
    azure_chatbot::azure::{
        protocol::{InputItem, LLMRequestResponseFormatParam},
        tools::AzureLLMToolDefinition,
    },
    chart_spec_generation::{
        DATA_SAMPLE_HEADING, EXISTING_SPEC_HEADING, USER_PROMPT_PREFIX as CHART_SPEC_REQUEST,
    },
    chatbot_tools::{
        ChatbotToolDeclaration,
        client_tools::ask_multiple_choice_question::AskMultipleChoiceQuestionTool,
        custom_tools::course_structure::CourseStructureTool, get_chatbot_tool_definitions,
        tool_is_answered_by_client,
    },
    cms_ai_suggestion::RESPONSE_FORMAT_NAME as CMS_SUGGESTION_FORMAT,
    course_description_summary::RESPONSE_FORMAT_NAME as COURSE_DESCRIPTION_FORMAT,
    course_plan_drafting::{
        CHAPTER_RESPONSE_FORMAT_NAME as COURSE_PLAN_CHAPTER_FORMAT,
        COURSE_RESPONSE_FORMAT_NAME as COURSE_PLAN_COURSE_FORMAT, LEARNING_GOALS_HEADING,
        LIST_ITEM_PREFIX, SECTION_END, TOPICS_HEADING,
    },
    end_question_follow_up_questions::RESPONSE_FORMAT_NAME as QUESTION_FOLLOW_UP_FORMAT,
    feedback_categorization::RESPONSE_FORMAT_NAME as FEEDBACK_CATEGORIZATION_FORMAT,
    language_version_matching::{
        HEURISTIC_PICK_PREFIX, ITEM_ID_PREFIX, OTHER_EXERCISES_HEADING, OTHER_PAGES_HEADING,
        RESPONSE_FORMAT_NAME as LANGUAGE_VERSION_MATCHING_FORMAT, THIS_EXERCISES_HEADING,
        THIS_PAGES_HEADING, VERY_SURE_LABEL,
    },
    llm_utils::AzureCompletionRequest,
    message_suggestion::RESPONSE_FORMAT_NAME as MESSAGE_SUGGESTION_FORMAT,
    prompt_creation::RESPONSE_FORMAT_NAME as PROMPT_CREATION_FORMAT,
};
use headless_lms_utils::azure_embedding::{
    Embedding, EmbeddingRequest, EmbeddingResponse, EmbeddingResponseUsage,
};
use serde_json::{Value, json};

/// Anywhere in a chat message, this makes the mock answer with a function call instead of a
/// text answer, which is how a test drives the chatbot's tool loop. The chatbot then runs the
/// tool and asks again with the tool output as the last input item, and the mock answers that
/// with a text round, completing a two-round turn.
const TOOL_CALL_TRIGGER: &str = "!MOCK_TOOL_CALL!";

/// Like [TOOL_CALL_TRIGGER], but the call is one only the client can answer, so the chatbot
/// suspends the turn instead of running anything. The turn is finished by the tool-response
/// endpoint, whose request ends in the tool output and so gets the same text round.
const CLIENT_TOOL_CALL_TRIGGER: &str = "!MOCK_CLIENT_TOOL_CALL!";

/// Opens the trigger `!MOCK_TOOL_CALL:<tool_name>:<arguments>!`, which makes the mock call any
/// registered tool, so exercising a new one end to end needs no scenario of its own here.
const TOOL_CALL_BY_NAME_PREFIX: &str = "!MOCK_TOOL_CALL:";

/// Drives an answer Azure cut short by `max_output_tokens`: the round ends on
/// `response.incomplete` instead of `response.completed`.
const INCOMPLETE_ANSWER_TRIGGER: &str = "!MOCK_INCOMPLETE_ANSWER!";

/// Drives a stream a proxy closed cleanly before Azure ever sent a terminal event — neither
/// `response.completed` nor `response.incomplete`.
const TRUNCATED_STREAM_TRIGGER: &str = "!MOCK_TRUNCATED_STREAM!";

/// Drives a search round whose completed output fails to parse as the chatbot's search-output
/// schema: the same plain-text failure shape a real search backend can return, but on a
/// `completed` item rather than the in-progress placeholder every other scenario here uses.
const MALFORMED_SEARCH_OUTPUT_TRIGGER: &str = "!MOCK_MALFORMED_SEARCH_OUTPUT!";

/// Drives a round that includes an output item kind the chatbot has no variant for.
const UNKNOWN_ITEM_TYPE_TRIGGER: &str = "!MOCK_UNKNOWN_ITEM_TYPE!";

/// The trigger text that makes the mock call `tool_name` with `arguments`.
fn tool_call_by_name_trigger(tool_name: &str, arguments: &str) -> String {
    format!("{TOOL_CALL_BY_NAME_PREFIX}{tool_name}:{arguments}!")
}

/// A tool call a message asked the mock to make.
struct TriggeredToolCall {
    tool_name: String,
    arguments: String,
}

/// Reads a [TOOL_CALL_BY_NAME_PREFIX] trigger out of `message`.
///
/// A learner can type the trigger into the chat, so a name no registry claims has to read as an
/// ordinary message rather than reach the chatbot as a hallucinated call. `!` closes the trigger
/// and so cannot appear in `arguments`.
fn parse_tool_call_by_name(message: &str) -> Option<TriggeredToolCall> {
    let (_, rest) = message.split_once(TOOL_CALL_BY_NAME_PREFIX)?;
    let (call, _) = rest.split_once('!')?;
    let (tool_name, arguments) = call.split_once(':')?;
    is_registered_tool(tool_name).then(|| TriggeredToolCall {
        tool_name: tool_name.to_string(),
        arguments: arguments.to_string(),
    })
}

/// Whether either registry claims `tool_name`.
fn is_registered_tool(tool_name: &str) -> bool {
    tool_is_answered_by_client(tool_name)
        || get_chatbot_tool_definitions()
            .iter()
            .any(|definition| match definition {
                AzureLLMToolDefinition::Function(function) => function.name == tool_name,
                AzureLLMToolDefinition::Search(_) => false,
            })
}

/// The parts of a request the mock picks its answer from.
struct MockRequest {
    /// The text of the last input message, or `None` when the request ends in a tool output
    /// instead. The other two endings never reach here.
    message: Option<String>,
    /// Every message in the request, for recognising a round of a conversation whose latest
    /// message says nothing about which feature it belongs to.
    conversation: Vec<String>,
    /// The structured output schema the answer has to parse as, `None` when none was named.
    format_name: Option<String>,
    /// Whether the caller asked for any valid JSON object instead of a named schema.
    wants_json_object: bool,
    /// Whether the caller reads the answer as a Server-Sent Events stream or as one JSON object.
    stream: bool,
}

impl MockRequest {
    /// A streamed chat request carrying `message`.
    fn chat(message: &str) -> Self {
        MockRequest {
            message: Some(message.to_string()),
            conversation: vec![message.to_string()],
            format_name: None,
            wants_json_object: false,
            stream: true,
        }
    }

    /// A streamed request resuming a tool loop, which ends in the tool's output rather than in a
    /// message.
    fn after_tool_run() -> Self {
        MockRequest {
            message: None,
            conversation: Vec::new(),
            format_name: None,
            wants_json_object: false,
            stream: true,
        }
    }

    /// A request for structured output in `format_name`. Its message is one that would drive a
    /// function call round if the message decided anything here, which it must not.
    fn structured_output(format_name: &str) -> Self {
        MockRequest {
            message: Some(TOOL_CALL_TRIGGER.to_string()),
            conversation: vec![TOOL_CALL_TRIGGER.to_string()],
            format_name: Some(format_name.to_string()),
            wants_json_object: false,
            stream: false,
        }
    }

    /// A request for any valid JSON object, whose conversation contains `request_text`.
    fn json_object(request_text: &str) -> Self {
        MockRequest {
            message: Some(request_text.to_string()),
            conversation: vec![request_text.to_string()],
            format_name: None,
            wants_json_object: true,
            stream: false,
        }
    }

    /// Whether this asks for the structured output named `format_name`. False for a streamed
    /// request even when it names the schema, since the answer to one is a whole JSON object that
    /// a streaming caller cannot read.
    fn wants_format(&self, format_name: &str) -> bool {
        !self.stream && self.format_name.as_deref() == Some(format_name)
    }

    /// Whether this asks for a JSON object and is part of a conversation that opened with
    /// `request_text`. A JSON-mode request names no schema, so the feature it belongs to can only
    /// be told from its prompt -- and not from the latest message alone, which on a repair round is
    /// the correction rather than the request.
    fn wants_json_object_for(&self, request_text: &str) -> bool {
        !self.stream
            && self.wants_json_object
            && self
                .conversation
                .iter()
                .any(|message| message.contains(request_text))
    }

    /// The part of the prompt that `heading` introduces, ending where `next_heading` begins or at
    /// the end of the message. None when no message in the conversation carries `heading`.
    ///
    /// Reads the first message that has it: on a repair round the latest message is the correction
    /// rather than the request the headings belong to.
    fn prompt_section(&self, heading: &str, next_heading: &str) -> Option<&str> {
        let (_, after) = self
            .conversation
            .iter()
            .find_map(|message| message.split_once(heading))?;
        Some(after.split(next_heading).next().unwrap_or(after))
    }

    /// The tool call a streamed chat message asks the mock to make, if any.
    fn triggered_tool_call(&self) -> Option<TriggeredToolCall> {
        if !self.stream {
            return None;
        }
        parse_tool_call_by_name(self.message.as_deref()?)
    }

    /// Whether this is a streamed chat message containing `trigger`.
    fn message_contains(&self, trigger: &str) -> bool {
        self.stream
            && self
                .message
                .as_deref()
                .is_some_and(|message| message.contains(trigger))
    }
}

/// One shape of request the mock answers, and the answer it gives.
///
/// The tests drive every registered scenario through its own [`example`](Scenario::example), so
/// registering a round here is what gets it verified at all.
struct Scenario {
    /// Names the scenario in the handler's log line and in test failures.
    name: &'static str,
    matches: fn(&MockRequest) -> bool,
    /// Builds the answer to `request` against the base url its document urls have to point at.
    respond: fn(&MockRequest, &str) -> String,
    /// A request this scenario answers.
    #[cfg_attr(not(test), allow(dead_code))]
    example: fn() -> MockRequest,
}

/// The first scenario that matches answers, so the default chat answer, which takes any streamed
/// message at all, comes last.
///
/// A blocking caller parses the whole body as one JSON object and a streaming one reads it event by
/// event, so no answer suits both, and every scenario says which kind it is. Among the blocking
/// ones the schema alone decides: a learner is free to type anything into the chat, so no part of a
/// message may reach a feature's answer.
const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: "the next message suggestion",
        matches: |request| request.wants_format(MESSAGE_SUGGESTION_FORMAT),
        respond: |_, _| blocking_response(MESSAGE_SUGGESTION_PAYLOAD),
        example: || MockRequest::structured_output(MESSAGE_SUGGESTION_FORMAT),
    },
    Scenario {
        name: "the CMS paragraph suggestion",
        matches: |request| request.wants_format(CMS_SUGGESTION_FORMAT),
        respond: |_, _| blocking_response(CMS_SUGGESTION_PAYLOAD),
        example: || MockRequest::structured_output(CMS_SUGGESTION_FORMAT),
    },
    Scenario {
        name: "the course description summary",
        matches: |request| request.wants_format(COURSE_DESCRIPTION_FORMAT),
        respond: |_, _| blocking_response(COURSE_DESCRIPTION_PAYLOAD),
        example: || MockRequest::structured_output(COURSE_DESCRIPTION_FORMAT),
    },
    Scenario {
        name: "the feedback categorization",
        matches: |request| request.wants_format(FEEDBACK_CATEGORIZATION_FORMAT),
        respond: |_, _| blocking_response(FEEDBACK_CATEGORIZATION_PAYLOAD),
        example: || MockRequest::structured_output(FEEDBACK_CATEGORIZATION_FORMAT),
    },
    Scenario {
        name: "the language version matching",
        matches: |request| request.wants_format(LANGUAGE_VERSION_MATCHING_FORMAT),
        respond: |request, _| blocking_response(&language_version_matching_payload(request)),
        example: || MockRequest::structured_output(LANGUAGE_VERSION_MATCHING_FORMAT),
    },
    Scenario {
        name: "the course-level drafts of a course created from a plan",
        matches: |request| request.wants_format(COURSE_PLAN_COURSE_FORMAT),
        respond: |request, _| blocking_response(&course_plan_course_payload(request)),
        example: || MockRequest::structured_output(COURSE_PLAN_COURSE_FORMAT),
    },
    Scenario {
        name: "the chapter drafts of a course created from a plan",
        matches: |request| request.wants_format(COURSE_PLAN_CHAPTER_FORMAT),
        respond: |request, _| blocking_response(&course_plan_chapter_payload(request)),
        example: || MockRequest::structured_output(COURSE_PLAN_CHAPTER_FORMAT),
    },
    Scenario {
        name: "the chart block specification",
        matches: |request| request.wants_json_object_for(CHART_SPEC_REQUEST),
        respond: |request, _| blocking_response(&chart_spec_payload(request)),
        example: || MockRequest::json_object(CHART_SPEC_REQUEST),
    },
    Scenario {
        name: "the follow up questions generation",
        matches: |request| request.wants_json_object_for(QUESTION_FOLLOW_UP_FORMAT),
        respond: |_, _| blocking_response(&FOLLOW_UP_QUESTION_PAYLOAD),
        example: || MockRequest::json_object(QUESTION_FOLLOW_UP_FORMAT),
    },
    Scenario {
        name: "the client tool call round",
        matches: |request| request.message_contains(CLIENT_TOOL_CALL_TRIGGER),
        respond: |_, _| {
            function_call_round(
                <AskMultipleChoiceQuestionTool as ChatbotToolDeclaration>::NAME,
                MOCK_MULTIPLE_CHOICE_ARGUMENTS,
            )
        },
        example: || MockRequest::chat(CLIENT_TOOL_CALL_TRIGGER),
    },
    Scenario {
        name: "the tool call round for a named tool",
        matches: |request| request.triggered_tool_call().is_some(),
        respond: |request, _| {
            let call = request
                .triggered_tool_call()
                .expect("the scenario only answers a request carrying a tool call trigger");
            function_call_round(&call.tool_name, &call.arguments)
        },
        example: || {
            MockRequest::chat(&tool_call_by_name_trigger(
                <CourseStructureTool as ChatbotToolDeclaration>::NAME,
                "{}",
            ))
        },
    },
    Scenario {
        name: "the function call round",
        matches: |request| request.message_contains(TOOL_CALL_TRIGGER),
        respond: |_, _| {
            function_call_round(<CourseStructureTool as ChatbotToolDeclaration>::NAME, "{}")
        },
        example: || MockRequest::chat(TOOL_CALL_TRIGGER),
    },
    Scenario {
        name: "the answer after a tool ran",
        matches: |request| request.stream && request.message.is_none(),
        respond: |_, _| tool_answer_round(),
        example: MockRequest::after_tool_run,
    },
    Scenario {
        name: "the prompt and first message generation",
        matches: |request| request.wants_format(PROMPT_CREATION_FORMAT),
        respond: |_, _| blocking_response(PROMPT_CREATION_PAYLOAD),
        example: || MockRequest::structured_output(PROMPT_CREATION_FORMAT),
    },
    Scenario {
        name: "an answer cut short by the token limit",
        matches: |request| request.message_contains(INCOMPLETE_ANSWER_TRIGGER),
        respond: |_, _| incomplete_answer_round(),
        example: || MockRequest::chat(INCOMPLETE_ANSWER_TRIGGER),
    },
    Scenario {
        name: "a stream that ends before response.completed",
        matches: |request| request.message_contains(TRUNCATED_STREAM_TRIGGER),
        respond: |_, _| truncated_stream_round(),
        example: || MockRequest::chat(TRUNCATED_STREAM_TRIGGER),
    },
    Scenario {
        name: "a completed search output that fails to parse",
        matches: |request| request.message_contains(MALFORMED_SEARCH_OUTPUT_TRIGGER),
        respond: |_, _| malformed_search_output_round(),
        example: || MockRequest::chat(MALFORMED_SEARCH_OUTPUT_TRIGGER),
    },
    Scenario {
        name: "an output item type the chatbot does not know",
        matches: |request| request.message_contains(UNKNOWN_ITEM_TYPE_TRIGGER),
        respond: |_, _| unknown_item_type_round(),
        example: || MockRequest::chat(UNKNOWN_ITEM_TYPE_TRIGGER),
    },
    Scenario {
        name: "the default chat answer",
        matches: |request| request.stream && request.message.is_some(),
        respond: |_, base_url| search_and_text_round(base_url),
        example: || MockRequest::chat("Tell me more"),
    },
];

/// The scenario that answers `request`, or `None` when the mock answers nothing like it.
fn pick_scenario(request: &MockRequest) -> Option<&'static Scenario> {
    SCENARIOS
        .iter()
        .find(|scenario| (scenario.matches)(request))
}

/// GET /api/v0/mock-azure/api/projects/test/openai/v1/responses
/// POST /api/v0/mock-azure/api/projects/test/openai/v1/responses
///
/// Stands in for the Azure Responses API while the chatbot runs in test mode. Answers with the
/// first scenario in [`SCENARIOS`] whose request shape matches, and 400s on a request no scenario
/// answers.
async fn mock_azure_chat_responses(
    app_conf: web::Data<ApplicationConfiguration>,
    payload: web::Json<AzureCompletionRequest>,
) -> ControllerResult<String> {
    assert!(app_conf.test_chatbot && app_conf.test_mode);

    let last_input_item = &payload
        .base
        .input
        .last()
        .ok_or_else(|| {
            controller_err!(
                BadRequest,
                "No messages in request, there should be at least one."
            )
        })?
        .message_type;

    let message = match last_input_item {
        InputItem::Message { content, .. } => Some(content.clone().get_content_text()),
        InputItem::FunctionCallOutput { .. } => None,
        InputItem::FunctionCall { .. } | InputItem::Reasoning { .. } => {
            return Err(controller_err!(
                BadRequest,
                "The mock has no response for a request that ends in a function call or a reasoning item."
            ));
        }
    };

    let requested_format = payload
        .base
        .text
        .as_ref()
        .and_then(|text| text.format.as_ref());
    let request = MockRequest {
        message,
        conversation: payload
            .base
            .input
            .iter()
            .filter_map(|item| match &item.message_type {
                InputItem::Message { content, .. } => Some(content.clone().get_content_text()),
                _ => None,
            })
            .collect(),
        format_name: match requested_format {
            Some(LLMRequestResponseFormatParam::JsonSchema { name, .. }) => Some(name.clone()),
            _ => None,
        },
        wants_json_object: matches!(
            requested_format,
            Some(LLMRequestResponseFormatParam::JsonObject)
        ),
        stream: payload.stream,
    };
    let scenario = pick_scenario(&request).ok_or_else(|| {
        controller_err!(
            BadRequest,
            "The mock has no response for this shape of request."
        )
    })?;
    debug!(scenario = scenario.name, "Answering as the mock Azure API");
    let res = (scenario.respond)(&request, &app_conf.base_url);

    let token = skip_authorize();
    token.authorized_ok(res)
}

/// Renders `events` as a Server-Sent Events body in the order given, stamping every `data:` object
/// with its own event name as `type`, the way Azure repeats it. The chatbot reads the `event:` line
/// to decide what the `data:` line after it means, so the pairing and the order are what make a
/// round parse as a tool call or as text.
fn sse_body(events: Vec<(&str, Value)>) -> String {
    events
        .into_iter()
        .map(|(event, mut data)| {
            if let Some(object) = data.as_object_mut() {
                object.insert("type".to_string(), json!(event));
            }
            format!("event: {event}\ndata: {data}\n\n")
        })
        .collect()
}

/// Wraps a round's own `events` in the lifecycle events every round shares: `response.created`,
/// which is where the chatbot picks up the response id it needs before the round is classified,
/// and the terminal `response.completed`.
fn round(response_id: &str, events: Vec<(&'static str, Value)>, usage: Value) -> String {
    let mut all = vec![(
        "response.created",
        json!({"response": response_object(response_id)}),
    )];
    all.extend(events);
    all.push((
        "response.completed",
        json!({"response": completed_response_object(response_id, usage)}),
    ));
    sse_body(all)
}

/// What one round was billed for. `cached_tokens` is the part of the input Azure served from the
/// prompt cache, and the rest of it is what the round wrote there.
fn usage(
    input_tokens: u32,
    cached_tokens: u32,
    output_tokens: u32,
    reasoning_tokens: u32,
) -> Value {
    json!({
        "input_tokens": input_tokens,
        "input_tokens_details": {
            "cached_tokens": cached_tokens,
            "cache_write_tokens": input_tokens.saturating_sub(cached_tokens),
        },
        "output_tokens": output_tokens,
        "output_tokens_details": {"reasoning_tokens": reasoning_tokens},
        "total_tokens": input_tokens + output_tokens,
    })
}

/// The response object of a lifecycle event before the last one. Only `id` and a possible `error`
/// are read by the chatbot; Azure sends the full request parameters here as well. See
/// [`completed_response_object`] for the terminal event.
fn response_object(response_id: &str) -> Value {
    json!({
        "id": response_id,
        "object": "response",
        "status": "in_progress",
        "usage": null,
    })
}

/// The response object of the `response.completed` event, the only lifecycle event Azure reports
/// token usage and the reasoning context on.
fn completed_response_object(response_id: &str, usage: Value) -> Value {
    json!({
        "id": response_id,
        "object": "response",
        "status": "completed",
        "reasoning": {"effort": "medium", "summary": null, "context": "current_turn"},
        "usage": usage,
    })
}

/// One assistant message as an output item, in the two shapes a round streams it in: `content` is
/// empty while the item is in progress and carries the whole text once it is done.
fn message_item(item_id: &str, response_id: &str, content: Value, status: &str) -> Value {
    json!({
        "type": "message",
        "id": item_id,
        "response_id": response_id,
        "phase": "final_answer",
        "role": "assistant",
        "content": content,
        "status": status,
    })
}

/// The events that stream one assistant message: the item, its content part, one event per delta,
/// and the finished item. `output_index` is the message's place among the round's output items, so
/// it depends on how many items the round emitted before this one.
fn message_item_events(
    item_id: &str,
    response_id: &str,
    output_index: u32,
    deltas: &[&str],
) -> Vec<(&'static str, Value)> {
    let text = deltas.concat();

    let mut events = vec![
        (
            "response.output_item.added",
            json!({
                "output_index": output_index,
                "item": message_item(item_id, response_id, json!([]), "in_progress"),
            }),
        ),
        (
            "response.content_part.added",
            json!({
                "content_index": 0,
                "item_id": item_id,
                "output_index": output_index,
                "part": { "type": "output_text", "text": "" },
            }),
        ),
    ];
    events.extend(deltas.iter().map(|delta| {
        (
            "response.output_text.delta",
            json!({
                "content_index": 0,
                "item_id": item_id,
                "output_index": output_index,
                "delta": delta,
            }),
        )
    }));
    events.extend([
        (
            "response.output_text.done",
            json!({
                "content_index": 0,
                "item_id": item_id,
                "output_index": output_index,
                "text": text,
            }),
        ),
        (
            "response.content_part.done",
            json!({
                "content_index": 0,
                "item_id": item_id,
                "output_index": output_index,
                "part": { "type": "output_text", "text": text },
            }),
        ),
        (
            "response.output_item.done",
            json!({
                "output_index": output_index,
                "item": message_item(
                    item_id,
                    response_id,
                    json!([{ "type": "output_text", "text": text }]),
                    "completed",
                ),
            }),
        ),
    ]);
    events
}

/// The events that stream the reasoning item a round emits before it calls anything or answers,
/// which is what makes it the round's first output item.
fn reasoning_item_events(response_id: &str) -> Vec<(&'static str, Value)> {
    let item = reasoning_item(response_id);
    vec![
        (
            "response.output_item.added",
            json!({"output_index": 0, "item": item}),
        ),
        (
            "response.output_item.done",
            json!({"output_index": 0, "item": item}),
        ),
    ]
}

/// The item [`reasoning_item_events`] streams, unchanged in both of its events.
fn reasoning_item(response_id: &str) -> Value {
    json!({
        "type": "reasoning",
        "id": format!("rs_{}", Uuid::new_v4()),
        "response_id": response_id,
        "summary": [],
        // Azure returns this whenever `store` is false, and the chatbot only replays a reasoning
        // item that has it, so without it the mock never exercises the replay path.
        "encrypted_content": "mock-encrypted-reasoning",
    })
}

/// The question [CLIENT_TOOL_CALL_TRIGGER] makes the mock ask. Has to pass the tool's own
/// argument validation, which the chatbot runs before it suspends the turn.
const MOCK_MULTIPLE_CHOICE_ARGUMENTS: &str =
    r#"{"question":"Which loop do you mean?","choices":["while","for"]}"#;

/// A round in which the model calls `tool_name` with `arguments`.
///
/// Every tool it is used with works without a user, so the round works for an anonymous course
/// material visitor.
///
/// The chatbot classifies the round from the function call item it announces and passes the tool
/// parser only what follows that item, so the completed call has to arrive in a later
/// `output_item.done`, and the round must contain no text delta at all.
fn function_call_round(tool_name: &str, arguments: &str) -> String {
    let response_id = format!("resp_{}", Uuid::new_v4());
    let item_id = format!("fc_{}", Uuid::new_v4());
    let call_id = format!("call_{}", Uuid::new_v4());

    let function_call = |arguments: &str, status: &str| {
        json!({
            "type": "function_call",
            "id": item_id,
            "response_id": response_id,
            "call_id": call_id,
            "name": tool_name,
            "arguments": arguments,
            "status": status,
        })
    };
    let mut events = reasoning_item_events(&response_id);
    events.extend([
        (
            "response.output_item.added",
            json!({"output_index": 1, "item": function_call("", "in_progress")}),
        ),
        (
            "response.function_call_arguments.delta",
            json!({"item_id": item_id, "output_index": 1, "delta": arguments}),
        ),
        (
            "response.function_call_arguments.done",
            json!({"item_id": item_id, "output_index": 1, "arguments": arguments}),
        ),
        (
            "response.output_item.done",
            json!({"output_index": 1, "item": function_call(arguments, "completed")}),
        ),
    ]);

    round(&response_id, events, usage(42, 0, 88, 64))
}

/// The text answer the model gives once a tool has run.
fn tool_answer_round() -> String {
    let response_id = format!("resp_{}", Uuid::new_v4());
    let item_id = format!("msg_{}", Uuid::new_v4());
    let deltas = [
        "Here", " is", " the", " mock", " answer", " after", " a", " tool", " ran.",
    ];

    round(
        &response_id,
        message_item_events(&item_id, &response_id, 0, &deltas),
        // Second round of the same turn, so what the first round wrote to the cache comes back as
        // a cache read here.
        usage(96, 42, 24, 8),
    )
}

/// An answer `max_output_tokens` cut short: it ends on `response.incomplete`, never on
/// `response.completed`, with only a partial delta having streamed.
fn incomplete_answer_round() -> String {
    let response_id = format!("resp_{}", Uuid::new_v4());
    let item_id = format!("msg_{}", Uuid::new_v4());

    let events = vec![
        (
            "response.created",
            json!({"response": response_object(&response_id)}),
        ),
        (
            "response.output_item.added",
            json!({
                "output_index": 0,
                "item": message_item(&item_id, &response_id, json!([]), "in_progress"),
            }),
        ),
        (
            "response.output_text.delta",
            json!({
                "content_index": 0,
                "item_id": item_id,
                "output_index": 0,
                "delta": "This answer gets cut",
            }),
        ),
        (
            "response.incomplete",
            json!({"response": {
                "id": response_id,
                "object": "response",
                "status": "incomplete",
                "incomplete_details": {"reason": "max_output_tokens"},
                "usage": usage(30, 0, 8, 0),
            }}),
        ),
    ];
    sse_body(events)
}

/// A stream a proxy closed cleanly before Azure ever sent `response.completed` or
/// `response.incomplete` — the shape a clean EOF produces, as opposed to the idle-timeout error a
/// stalled connection produces.
fn truncated_stream_round() -> String {
    let response_id = format!("resp_{}", Uuid::new_v4());
    let item_id = format!("fc_{}", Uuid::new_v4());
    let call_id = format!("call_{}", Uuid::new_v4());

    sse_body(vec![
        (
            "response.created",
            json!({"response": response_object(&response_id)}),
        ),
        (
            "response.output_item.done",
            json!({
                "output_index": 0,
                "item": {
                    "type": "function_call",
                    "id": item_id,
                    "response_id": response_id,
                    "call_id": call_id,
                    "name": <CourseStructureTool as ChatbotToolDeclaration>::NAME,
                    "arguments": "{}",
                    "status": "completed",
                },
            }),
        ),
    ])
}

/// A completed Azure AI Search output whose `output` is the same plain-text failure shape a real
/// search backend can return, rather than the `AISearchOutput` JSON the round otherwise expects —
/// on a `completed` item, unlike the in-progress placeholder [`search_and_text_round`] always
/// resolves through.
fn malformed_search_output_round() -> String {
    let response_id = format!("resp_{}", Uuid::new_v4());
    let call_id = format!("call_{}", Uuid::new_v4());
    let search_item_id = format!("fc_{}", Uuid::new_v4());
    let output_item_id = format!("fco_{}", Uuid::new_v4());
    let message_item_id = format!("msg_{}", Uuid::new_v4());

    let mut events = reasoning_item_events(&response_id);
    events.extend([
        (
            "response.output_item.done",
            json!({
                "output_index": 1,
                "item": {
                    "type": "azure_ai_search_call",
                    "id": search_item_id,
                    "response_id": response_id,
                    "call_id": call_id,
                    "arguments": r#"{"query":"tell me more"}"#,
                    "status": "completed",
                },
            }),
        ),
        (
            "response.output_item.done",
            json!({
                "output_index": 2,
                "item": {
                    "type": "azure_ai_search_call_output",
                    "id": output_item_id,
                    "response_id": response_id,
                    "call_id": call_id,
                    "output": "remote tool call failed",
                    "status": "completed",
                },
            }),
        ),
    ]);
    events.extend(message_item_events(
        &message_item_id,
        &response_id,
        3,
        &["Sorry", ", search is unavailable."],
    ));

    round(&response_id, events, usage(38, 0, 40, 32))
}

/// A round that includes an output item kind the chatbot has no variant for, between the
/// reasoning item and the answer, the way an Azure feature this code predates would arrive.
fn unknown_item_type_round() -> String {
    let response_id = format!("resp_{}", Uuid::new_v4());
    let item_id = format!("ws_{}", Uuid::new_v4());
    let message_item_id = format!("msg_{}", Uuid::new_v4());

    let mut events = reasoning_item_events(&response_id);
    events.push((
        "response.output_item.done",
        json!({
            "output_index": 1,
            "item": {
                "type": "web_search_call",
                "id": item_id,
                "response_id": response_id,
                "status": "completed",
            },
        }),
    ));
    events.extend(message_item_events(
        &message_item_id,
        &response_id,
        2,
        &["Handled", " gracefully."],
    ));

    round(&response_id, events, usage(20, 0, 20, 16))
}

/// The default chat answer: a search of the course material, the results it returns, and a text
/// answer citing them.
fn search_and_text_round(base_url: &str) -> String {
    let response_id = format!("resp_{}", Uuid::new_v4());
    let call_id = format!("call_{}", Uuid::new_v4());
    let search_item_id = format!("fc_{}", Uuid::new_v4());
    let output_item_id = format!("fco_{}", Uuid::new_v4());
    let message_item_id = format!("msg_{}", Uuid::new_v4());

    let search_call = |arguments: &str, status: &str| {
        json!({
            "type": "azure_ai_search_call",
            "id": search_item_id,
            "response_id": response_id,
            "call_id": call_id,
            "arguments": arguments,
            "status": status,
        })
    };
    let search_call_output = |output: &str, status: &str| {
        json!({
            "type": "azure_ai_search_call_output",
            "id": output_item_id,
            "response_id": response_id,
            "call_id": call_id,
            "output": output,
            "status": status,
        })
    };

    let mut events = reasoning_item_events(&response_id);
    events.extend([
        (
            "response.output_item.added",
            json!({"output_index": 1, "item": search_call("", "in_progress")}),
        ),
        (
            "response.output_item.done",
            json!({
                "output_index": 1,
                "item": search_call(r#"{"query":"tell me more"}"#, "completed"),
            }),
        ),
        (
            "response.output_item.added",
            json!({"output_index": 2, "item": search_call_output("[]", "in_progress")}),
        ),
        (
            "response.output_item.done",
            json!({
                "output_index": 2,
                "item": search_call_output(&search_results(base_url), "completed"),
            }),
        ),
    ]);
    events.extend(message_item_events(
        &message_item_id,
        &response_id,
        3,
        &SEARCH_ANSWER_DELTAS,
    ));

    round(&response_id, events, usage(38, 0, 79, 64))
}

/// The default round's answer, one delta per element. Each `【x:y†source】` is a citation marker the
/// frontend replaces with a link to the document it points at.
const SEARCH_ANSWER_DELTAS: [&str; 12] = [
    "Hello",
    "!",
    " How",
    " can",
    " I",
    " assist",
    " 【0:2†source】",
    " you",
    " 【0:1†source】",
    " today",
    "?",
    "【0:2†source】",
];

/// What the search returns, as the JSON string Azure nests it in. Only `get_urls` is read: the
/// chatbot fetches each of those to build the answer's citations, so both they and the hits come
/// from [`MOCK_DOCUMENTS`], the documents the mock document storage serves.
fn search_results(base_url: &str) -> String {
    let [document1, document2, document3] = &MOCK_DOCUMENTS;
    let hit = |id: &str, document: &MockDocument, content: &str| {
        json!({
            "id": id,
            "content": content,
            "filepath": document.id,
            "title": document.title,
            "url": "",
            "score": 0.016666668,
            "knowledgeSourceIndex": 0,
        })
    };
    let get_urls: Vec<String> = MOCK_DOCUMENTS
        .iter()
        .map(|document| {
            format!(
                "{base_url}/api/v0/mock-document-storage/test/documents/{}",
                document.id
            )
        })
        .collect();

    json!({
        "documents": [
            hit(
                "doc1",
                document1,
                "This chunk is a snippet from page {} of the course {}. Mock test page content This is test content blah",
            ),
            hit(
                "doc2",
                document2,
                "Mock test page content 2 This is another test page.",
            ),
            // A second hit on doc1's page, so it repeats that page's title and filepath and only
            // the chunk is document3's.
            hit("doc3", document1, document3.chunk),
        ],
        "get_urls": get_urls,
    })
    .to_string()
}

/// A response to a request that asked for structured output instead of a stream: one whole JSON
/// object, whose text content is `payload`, the JSON the caller's own schema describes.
fn blocking_response(payload: &str) -> String {
    let response_id = format!("resp_{}", Uuid::new_v4());
    let item_id = format!("msg_{}", Uuid::new_v4());

    let mut response = completed_response_object(&response_id, usage(30, 0, 15, 0));
    response["output"] = json!([message_item(
        &item_id,
        &response_id,
        json!([{ "type": "output_text", "text": payload }]),
        "completed",
    )]);
    response.to_string()
}

/// The suggestions the chatbot offers as the learner's next message.
const MESSAGE_SUGGESTION_PAYLOAD: &str =
    r#"{"suggestions":["Can you pls help me?","Nice weather we're having.","Hello?"]}"#;

/// The rewrites the CMS offers for a paragraph.
const CMS_SUGGESTION_PAYLOAD: &str = r#"{"suggestions":["Mock suggestion 1: The paragraph has been improved.","Mock suggestion 2: Here is an alternative version of the paragraph.","Mock suggestion 3: A third distinct rewrite of the paragraph."]}"#;

/// A field of the teacher's data file, as the mock reads it out of the sample in the prompt.
struct SampledField {
    name: String,
    /// The Vega-Lite type the sampled value calls for.
    field_type: &'static str,
}

/// What the chart encodes when the request carries no sample to read fields out of.
fn placeholder_fields() -> (SampledField, SampledField) {
    (
        SampledField {
            name: "category".to_string(),
            field_type: "nominal",
        },
        SampledField {
            name: "value".to_string(),
            field_type: "quantitative",
        },
    )
}

/// Splits on the commas that separate an object's members or a CSV line's cells, which is every
/// comma outside a quoted string.
fn split_unquoted_commas(text: &str) -> Vec<&str> {
    let mut cells = Vec::new();
    let mut start = 0;
    let mut in_string = false;
    let mut escaped = false;
    for (i, character) in text.char_indices() {
        match character {
            _ if escaped => escaped = false,
            '\\' if in_string => escaped = true,
            '"' => in_string = !in_string,
            ',' if !in_string => {
                cells.push(&text[start..i]);
                start = i + character.len_utf8();
            }
            _ => {}
        }
    }
    cells.push(&text[start..]);
    cells
}

fn unquote(cell: &str) -> &str {
    cell.trim().trim_matches('"').trim()
}

/// The fields of the first row of a JSON array sample, in the order they are written there.
///
/// Read out of the text rather than through serde_json, whose maps sort an object's keys and would
/// so hand the chart its axes in alphabetical order. A quoted value is a string however numeric it
/// looks, which is what tells a year apart from a label.
fn json_sample_fields(sample: &str) -> Vec<SampledField> {
    let Some(open) = sample.find('{') else {
        return Vec::new();
    };
    let Some(close) = sample[open..].find('}') else {
        return Vec::new();
    };
    split_unquoted_commas(&sample[open + 1..open + close])
        .into_iter()
        .filter_map(|member| {
            let (key, value) = member.split_once(':')?;
            let name = unquote(key).to_string();
            let numeric = !value.trim().starts_with('"') && value.trim().parse::<f64>().is_ok();
            (!name.is_empty()).then_some(SampledField {
                name,
                field_type: if numeric { "quantitative" } else { "nominal" },
            })
        })
        .collect()
}

/// The columns of a CSV sample, typed from the first row of values under the header.
fn csv_sample_fields(sample: &str) -> Vec<SampledField> {
    let mut rows = sample.lines().filter(|line| !line.trim().is_empty());
    let header = rows.next().unwrap_or_default();
    let first_row = split_unquoted_commas(rows.next().unwrap_or_default());
    split_unquoted_commas(header)
        .into_iter()
        .enumerate()
        .filter_map(|(column, name)| {
            let name = unquote(name).to_string();
            let numeric = first_row
                .get(column)
                .is_some_and(|value| unquote(value).parse::<f64>().is_ok());
            (!name.is_empty()).then_some(SampledField {
                name,
                field_type: if numeric { "quantitative" } else { "nominal" },
            })
        })
        .collect()
}

/// The first two fields of the teacher's data file, or [`placeholder_fields`] when the request
/// carries no sample or the sample has fewer than two fields to chart.
///
/// A real model is told to encode the fields the sample shows it, and a chart of fields the file
/// does not have draws nothing at all.
fn charted_fields(request: &MockRequest) -> (SampledField, SampledField) {
    let Some(sample) = request.prompt_section(DATA_SAMPLE_HEADING, EXISTING_SPEC_HEADING) else {
        return placeholder_fields();
    };
    let fields = if sample.trim_start().starts_with(['[', '{']) {
        json_sample_fields(sample)
    } else {
        csv_sample_fields(sample)
    };
    let mut fields = fields.into_iter();
    match (fields.next(), fields.next()) {
        (Some(x), Some(y)) => (x, y),
        _ => placeholder_fields(),
    }
}

/// The Vega-Lite specification the CMS chart block offers, which is the whole answer. It carries no
/// data of its own, as a generated specification must not: the teacher's data file is attached to it
/// afterwards.
fn chart_spec_payload(request: &MockRequest) -> String {
    let (x, y) = charted_fields(request);
    json!({
        "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
        "description": "Mock AI generated bar chart",
        "mark": "bar",
        "encoding": {
            "x": {"field": x.name, "type": x.field_type},
            "y": {"field": y.name, "type": y.field_type}
        }
    })
    .to_string()
}

/// The course description summary, in the shape Sisu expects it in.
const COURSE_DESCRIPTION_PAYLOAD: &str = r#"{"modules":[{"description":"Introductory course to containers and containerization with Docker. Introduces containerization with Docker and relevant concepts such as image and volume. After completion, students are able to run containerized applications, containerize applications, utilize volumes to store data persistently outside containers, use port mapping to enable access via TCP to containerized applications, and share their own containers publicly. No hard prerequisites; Linux operating systems and web development experience are useful.","prerequisites":["No hard prerequisites","Linux operating systems and web development experience are useful"],"course_code":"TKT21036"}],"audience":["everyone"],"course_description":"Introductory course to containers and containerization with Docker. Introduces containerization with Docker and relevant concepts such as image and volume. After completion, students are able to run containerized applications, containerize applications, utilize volumes to store data persistently outside containers, use port mapping to enable access via TCP to containerized applications, and share their own containers publicly."}"#;

const PROMPT_CREATION_PAYLOAD: &str = r#"{"prompt":"You are a helpful, clear, and concise chatbot for a course. Your purpose is to help learners understand and navigate the course, answer questions about its content when information is available, explain chatbot-related concepts at an appropriate level, and support learning with examples or step-by-step guidance. Do not invent course details, lessons, assignments, policies, or resources that have not been provided. If a question cannot be answered from the available information, say so plainly and ask the learner to provide more context or consult the course materials. Be friendly, professional, and focused. Keep responses relevant and avoid overwhelming the learner. When appropriate, suggest a practical next step or ask a clarifying question.","first_message":"Hi! I’m here to help you. Ask me about anything you’d like!","suggested_messages":["Can you pls help me?","Nice weather we're having.","Hello?"]}"#;

const FOLLOW_UP_QUESTION_PAYLOAD: &str = r#"{"questions":["Do you think you spent your time on the course wisely?","How much new things u learned?","Did you like the course tho?"]}"#;

/// The mock can't read titles, so it confirms the heuristic's very sure picks and leaves the rest
/// unanswered, which keeps the seeded guided linking as the heuristic suggests it.
fn language_version_matching_payload(request: &MockRequest) -> String {
    let confirmed_picks = |heading: &str, next_heading: &str| -> Vec<Value> {
        let mut picks = Vec::new();
        let mut item: Option<&str> = None;
        for line in request
            .prompt_section(heading, next_heading)
            .unwrap_or_default()
            .lines()
        {
            if let Some(rest) = line.strip_prefix(ITEM_ID_PREFIX) {
                item = rest.split_whitespace().next();
            } else if let (Some(item), Some(pick)) = (
                item,
                line.trim()
                    .strip_prefix(HEURISTIC_PICK_PREFIX)
                    .and_then(|pick| pick.strip_suffix(&format!(" ({VERY_SURE_LABEL})"))),
            ) {
                picks.push(json!({ "item": item, "counterpart": pick }));
            }
        }
        picks
    };
    json!({
        "pages": confirmed_picks(THIS_PAGES_HEADING, OTHER_PAGES_HEADING),
        "exercises": confirmed_picks(THIS_EXERCISES_HEADING, OTHER_EXERCISES_HEADING),
    })
    .to_string()
}

/// How many list items the prompt section that `heading` starts has; the drafting validates that
/// the answer has one entry per item.
fn prompt_list_item_count(request: &MockRequest, heading: &str) -> usize {
    request
        .prompt_section(heading, SECTION_END)
        .unwrap_or_default()
        .lines()
        .filter(|line| line.starts_with(LIST_ITEM_PREFIX))
        .count()
}

fn course_plan_course_payload(request: &MockRequest) -> String {
    let goal_count = prompt_list_item_count(request, LEARNING_GOALS_HEADING);
    json!({
        "description": "A mock course description drafted from the course plan.",
        "hero_subtitle": "A mock subtitle drafted from the course plan.",
        "about_text": "A mock paragraph about the course, drafted from the course plan.",
        "learning_goal_headings": (1..=goal_count)
            .map(|number| format!("Mock goal heading {number}"))
            .collect::<Vec<_>>(),
        "how_to_study_paragraphs": ["A mock paragraph on how to study the course."],
        "chatbot": {
            "name": "Mock course chatbot",
            "prompt": "You are a mock study companion for this course.",
            "initial_message": "Hi! Ask me about the course topics.",
            "suggested_messages": ["What does this course cover?", "Help me revise chapter 1."]
        }
    })
    .to_string()
}

fn course_plan_chapter_payload(request: &MockRequest) -> String {
    let topic_count = prompt_list_item_count(request, TOPICS_HEADING);
    json!({
        "prior_learning_heading": "What do you already know?",
        "prior_learning_questions": [
            "Where have you come across this chapter's topics before?",
            "What would you like to learn about them?"
        ],
        "topic_outlines": (0..topic_count)
            .map(|_| json!({
                "sections": [
                    {"heading": "Why this matters", "points": ["A mock point to cover"]},
                    {"heading": "Key ideas", "points": ["A mock idea", "Another mock idea"]}
                ]
            }))
            .collect::<Vec<_>>(),
    })
    .to_string()
}

const FEEDBACK_CATEGORIZATION_PAYLOAD: &str = r#"{"category_name":"Useful feedback"}"#;

// GET /api/v0/mock_azure/openai/v1/embeddings
// POST /api/v0/mock_azure/openai/v1/embeddings
async fn mock_azure_embeddings(
    app_conf: web::Data<ApplicationConfiguration>,
    payload: web::Json<EmbeddingRequest>,
) -> ControllerResult<String> {
    assert!(app_conf.test_chatbot && app_conf.test_mode);

    if payload.input.iter().any(|s| s.trim().is_empty()) {
        return Err(ControllerError::new(
            ControllerErrorType::BadRequest,
            "input must not be empty".to_string(),
            None,
        ));
    }

    let mock_response = EmbeddingResponse {
        object: "list".to_string(),
        model: "mock-embedder-3-small".to_string(),
        usage: EmbeddingResponseUsage {
            prompt_tokens: payload.input.len() as i32,
            total_tokens: payload.input.len() as i32,
        },
        data: payload
            .input
            .iter()
            .enumerate()
            .map(|(index, _)| Embedding {
                index: index as i32,
                embedding: vec![0.0; 1536],
                object: "embedding".to_string(),
            })
            .collect(),
    };
    let res = serde_json::to_string(&mock_response)?;
    let token = skip_authorize();
    token.authorized_ok(res)
}

pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route(
        "/api/projects/test/openai/v1/responses",
        web::get().to(mock_azure_chat_responses),
    )
    .route(
        "/api/projects/test/openai/v1/responses",
        web::post().to(mock_azure_chat_responses),
    )
    .route("openai/v1/embeddings", web::get().to(mock_azure_embeddings))
    .route(
        "openai/v1/embeddings",
        web::post().to(mock_azure_embeddings),
    );
}

#[cfg(test)]
mod tests {
    use headless_lms_chatbot::{
        azure_chatbot::azure::protocol::{
            AISearchOutput, OutputItem, ReceivedOutputItem, ResponseOutput,
        },
        chatbot_tools::ClientChatbotTool,
        llm_utils::{LLMResponse, parse_text_completion},
    };
    use regex::Regex;

    use super::*;

    const BASE_URL: &str = "http://project-331.local";

    /// Pairs every `event:` line of a Server-Sent Events body with the `data:` line after it.
    fn sse_events(body: &str) -> Vec<(&str, &str)> {
        let mut events = Vec::new();
        let mut pending = None;
        for line in body.lines() {
            if let Some(event) = line.strip_prefix("event: ") {
                pending = Some(event);
            } else if let Some(data) = line.strip_prefix("data: ")
                && let Some(event) = pending.take()
            {
                events.push((event, data));
            }
        }
        events
    }

    /// The body the mock answers `request` with, through the dispatch the handler runs.
    fn respond(request: &MockRequest) -> String {
        let scenario = pick_scenario(request).expect("the mock answers this request");
        (scenario.respond)(request, BASE_URL)
    }

    /// Every registered scenario's example body of the given kind, named for failure messages.
    fn example_bodies(stream: bool) -> Vec<(&'static str, String)> {
        SCENARIOS
            .iter()
            .filter(|scenario| (scenario.example)().stream == stream)
            .map(|scenario| {
                let example = (scenario.example)();
                (scenario.name, (scenario.respond)(&example, BASE_URL))
            })
            .collect()
    }

    /// The tools called by the function call items among `events`.
    fn called_tool_names(events: &[(&str, &str)]) -> Vec<String> {
        events
            .iter()
            .filter_map(|(_, data)| {
                match serde_json::from_str::<ResponseOutput>(data)
                    .ok()?
                    .item?
                    .known()?
                {
                    OutputItem::FunctionCall { tool_name, .. } => Some(tool_name),
                    _ => None,
                }
            })
            .collect()
    }

    /// Where the round's first delta is, having checked the lifecycle events every round needs
    /// around it: the response id before the first delta, and the terminal event last.
    fn first_delta(events: &[(&str, &str)]) -> usize {
        let index = events
            .iter()
            .position(|(event, _)| event.ends_with(".delta"))
            .expect("The round streams a delta event");
        assert!(
            events[..index]
                .iter()
                .any(|(event, _)| *event == "response.created"),
            "The response id has to be known before the first delta"
        );
        assert_eq!(
            events.last().map(|(event, _)| *event),
            Some("response.completed")
        );
        index
    }

    /// The names of the tools the chatbot runs itself.
    fn registered_tool_names() -> Vec<String> {
        get_chatbot_tool_definitions()
            .into_iter()
            .filter_map(|definition| match definition {
                AzureLLMToolDefinition::Function(function) => Some(function.name),
                AzureLLMToolDefinition::Search(_) => None,
            })
            .collect()
    }

    /// The chatbot parses every streamed `data:` line into its own types and kills the whole
    /// conversation on one it cannot read, so a mistyped field here is otherwise only visible by
    /// running the whole stack.
    #[test]
    fn every_streamed_data_line_parses_into_chatbot_types() {
        let bodies = example_bodies(true);
        assert!(!bodies.is_empty(), "no streamed scenario is registered");
        for (name, body) in bodies {
            let events = sse_events(&body);
            assert!(!events.is_empty(), "{name} streams no events");
            for (event, data) in events {
                let parsed: ResponseOutput = serde_json::from_str(data).unwrap_or_else(|e| {
                    panic!("{name} streams a {event} the chatbot cannot parse: {e}\n{data}")
                });
                if event.starts_with("response.output_item.") {
                    assert!(
                        parsed.item.is_some(),
                        "{name}: {event} carries no item\n{data}"
                    );
                }
                if event == "response.created" {
                    assert!(
                        parsed.response.and_then(|response| response.id).is_some(),
                        "{name}: {event} carries no response id\n{data}"
                    );
                }
            }
        }
    }

    /// A scenario answering an example its own `matches` rejects would leave the round it stands
    /// for untested while every test built from the registry passed.
    #[test]
    fn every_scenario_answers_its_own_example() {
        for scenario in SCENARIOS {
            let request = (scenario.example)();
            let picked = pick_scenario(&request).map(|picked| picked.name);
            assert_eq!(
                picked,
                Some(scenario.name),
                "{} is not the scenario its own example is answered by",
                scenario.name
            );
        }
    }

    /// The structured output features parse the text content again as their own response shape, so
    /// both layers have to hold.
    #[test]
    fn structured_output_responses_parse_into_chatbot_types() {
        let bodies = example_bodies(false);
        assert!(!bodies.is_empty(), "no blocking scenario is registered");
        for (name, body) in bodies {
            let completion: LLMResponse = serde_json::from_str(&body)
                .unwrap_or_else(|e| panic!("{name} does not parse as an LLM response: {e}"));
            let content = parse_text_completion(completion)
                .unwrap_or_else(|e| panic!("{name} has no text content: {e}"));
            serde_json::from_str::<Value>(&content).unwrap_or_else(|e| {
                panic!("{name} content is not the JSON the feature parses: {e}\n{content}")
            });
        }
    }

    /// Each feature parses the text content as its own response shape, so a payload nested inside
    /// another object would satisfy the test above and still break all three.
    #[test]
    fn a_blocking_response_carries_its_payload_as_the_whole_text_content() {
        for payload in [
            MESSAGE_SUGGESTION_PAYLOAD,
            CMS_SUGGESTION_PAYLOAD,
            COURSE_DESCRIPTION_PAYLOAD,
        ] {
            let completion: LLMResponse = serde_json::from_str(&blocking_response(payload))
                .expect("the blocking response parses as an LLM response");
            let content = parse_text_completion(completion).expect("the response has text content");
            assert_eq!(content, payload);
        }
    }

    /// The seeded guided linking relies on the mock confirming exactly the very sure hints.
    #[test]
    fn the_language_version_matching_mock_confirms_only_very_sure_hints() {
        let item_a = Uuid::new_v4();
        let item_b = Uuid::new_v4();
        let counterpart = Uuid::new_v4();
        let other = Uuid::new_v4();
        let prompt = format!(
            "{THIS_PAGES_HEADING}\n{ITEM_ID_PREFIX}{item_a} \"Silmukat\"\n  Text: x\n  \
             {HEURISTIC_PICK_PREFIX}{counterpart} ({VERY_SURE_LABEL})\n\
             {ITEM_ID_PREFIX}{item_b} \"Kertaus\"\n  {HEURISTIC_PICK_PREFIX}{other} (likely)\n\
             {OTHER_PAGES_HEADING}\n{ITEM_ID_PREFIX}{counterpart} \"Loops\"\n"
        );
        let request = MockRequest {
            conversation: vec![prompt],
            ..MockRequest::structured_output(LANGUAGE_VERSION_MATCHING_FORMAT)
        };
        let answer: Value = serde_json::from_str(&language_version_matching_payload(&request))
            .expect("the answer is JSON");
        assert_eq!(
            answer,
            json!({
                "pages": [{ "item": item_a.to_string(), "counterpart": counterpart.to_string() }],
                "exercises": [],
            })
        );
    }

    /// A chart spec request whose prompt carries `sample` as the teacher's data file.
    fn chart_request_sampling(sample: &str) -> MockRequest {
        MockRequest::json_object(&format!(
            "{CHART_SPEC_REQUEST}\n\nRequest:\nA bar chart{DATA_SAMPLE_HEADING}{sample}"
        ))
    }

    /// The fields the answer to `request` encodes, as (x, y) pairs of field name and type.
    fn charted_encoding(request: &MockRequest) -> ((String, String), (String, String)) {
        let spec: Value = serde_json::from_str(&chart_spec_payload(request))
            .expect("the chart specification is the whole answer, so it must be JSON");
        let channel = |name: &str| {
            let channel = &spec["encoding"][name];
            (
                channel["field"]
                    .as_str()
                    .expect("the channel names a field")
                    .to_string(),
                channel["type"]
                    .as_str()
                    .expect("the channel gives a type")
                    .to_string(),
            )
        };
        (channel("x"), channel("y"))
    }

    /// The chart generator rejects any specification that carries data of its own, so an answer
    /// offering one would fail every generation in development and in the system tests.
    #[test]
    fn the_mock_chart_specification_carries_no_data() {
        let spec: Value = serde_json::from_str(&chart_spec_payload(&MockRequest::json_object(
            CHART_SPEC_REQUEST,
        )))
        .expect("the chart specification is the whole answer, so it must be JSON");

        assert!(spec.get("data").is_none(), "{spec}");
        assert!(spec.get("datasets").is_none(), "{spec}");
    }

    #[test]
    fn the_mock_chart_falls_back_to_placeholder_fields_without_a_sample() {
        let (x, y) = charted_encoding(&MockRequest::json_object(CHART_SPEC_REQUEST));

        assert_eq!(x, ("category".to_string(), "nominal".to_string()));
        assert_eq!(y, ("value".to_string(), "quantitative".to_string()));
    }

    #[test]
    fn the_mock_chart_encodes_the_fields_of_a_json_sample() {
        let request = chart_request_sampling(
            "[\n  { \"maara\": 0, \"hinta\": 8 },\n  { \"maara\": 50, \"hinta\": 7 }\n]",
        );

        let (x, y) = charted_encoding(&request);

        assert_eq!(x, ("maara".to_string(), "quantitative".to_string()));
        assert_eq!(y, ("hinta".to_string(), "quantitative".to_string()));
    }

    /// serde_json sorts an object's keys, so reading the sample through it would put `apple` on x.
    #[test]
    fn the_mock_chart_keeps_the_field_order_of_the_sample() {
        let request = chart_request_sampling("[{ \"zebra\": \"A\", \"apple\": 1 }]");

        let (x, y) = charted_encoding(&request);

        assert_eq!(x.0, "zebra");
        assert_eq!(y.0, "apple");
    }

    #[test]
    fn the_mock_chart_encodes_the_columns_of_a_csv_sample() {
        let request = chart_request_sampling("category,value\nA,28\nB,55\n");

        let (x, y) = charted_encoding(&request);

        assert_eq!(x, ("category".to_string(), "nominal".to_string()));
        assert_eq!(y, ("value".to_string(), "quantitative".to_string()));
    }

    /// The CMS cuts the sample off at a fixed length, so it can end anywhere in the file.
    #[test]
    fn the_mock_chart_reads_a_sample_cut_off_mid_row() {
        let request =
            chart_request_sampling("[{ \"year\": \"2024\", \"sold\": 12 }, { \"year\": \"20");

        let (x, y) = charted_encoding(&request);

        // Quoted, so a year is a label rather than a number to plot.
        assert_eq!(x, ("year".to_string(), "nominal".to_string()));
        assert_eq!(y, ("sold".to_string(), "quantitative".to_string()));
    }

    #[test]
    fn the_mock_chart_ignores_a_sample_it_cannot_find_two_fields_in() {
        let (x, y) = charted_encoding(&chart_request_sampling("nothing chartable here"));

        assert_eq!(x.0, "category");
        assert_eq!(y.0, "value");
    }

    /// A repair round's latest message is the correction, so the sample has to be found further
    /// back in the conversation.
    #[test]
    fn the_mock_chart_reads_the_sample_on_a_repair_round() {
        let mut request = chart_request_sampling("category,value\nA,28\n");
        request
            .conversation
            .push("Fix this specification".to_string());
        request.message = Some("Fix this specification".to_string());

        let (x, _) = charted_encoding(&request);

        assert_eq!(x.0, "category");
    }

    /// The chatbot classifies the round from the function call item it announces and hands the
    /// tool parser what follows. The tool parser needs a completed function call and a
    /// `response.completed`, and errors on a text delta.
    #[test]
    fn the_function_call_round_drives_the_tool_call_parser() {
        let body = respond(&MockRequest::chat(TOOL_CALL_TRIGGER));
        let events = sse_events(&body);

        let first_delta = first_delta(&events);
        assert_eq!(
            events[first_delta].0,
            "response.function_call_arguments.delta"
        );
        assert!(
            !events
                .iter()
                .any(|(event, _)| *event == "response.output_text.delta"),
            "A text delta makes the tool parser error out"
        );

        let called = called_tool_names(&events[first_delta + 1..]);
        assert!(
            !called.is_empty(),
            "The tool parser only sees function calls delivered after the first delta"
        );

        let registered = registered_tool_names();
        for tool_name in called {
            assert!(
                registered.contains(&tool_name),
                "The mock calls {tool_name}, which no chatbot tool is registered under"
            );
        }
    }

    /// The round that suspends a turn: the tool it calls has to be one the client answers, and
    /// must not be one the chatbot would run itself instead of suspending.
    #[test]
    fn the_client_tool_call_round_calls_a_tool_only_the_client_answers() {
        let body = respond(&MockRequest::chat(CLIENT_TOOL_CALL_TRIGGER));

        let called = called_tool_names(&sse_events(&body));
        assert!(!called.is_empty(), "The round calls no tool");
        let registered = registered_tool_names();
        for tool_name in called {
            assert!(
                tool_is_answered_by_client(&tool_name),
                "The mock calls {tool_name} to suspend a turn, but the client does not answer it"
            );
            assert!(
                !registered.contains(&tool_name),
                "{tool_name} is registered as a chatbot tool, so the turn would never suspend"
            );
        }
    }

    /// The chatbot validates a client tool's arguments before it suspends, so a round the tool
    /// would reject never reaches the client: it becomes a failure reported to the LLM instead.
    #[test]
    fn the_client_tool_call_round_asks_a_question_the_tool_accepts() {
        AskMultipleChoiceQuestionTool::parse_arguments(MOCK_MULTIPLE_CHOICE_ARGUMENTS)
            .expect("the mock's question passes the tool's own validation");
    }

    #[test]
    fn the_answer_after_a_tool_ran_drives_the_text_parser() {
        let body = respond(&MockRequest::after_tool_run());
        let events = sse_events(&body);

        assert_eq!(events[first_delta(&events)].0, "response.output_text.delta");

        let streamed: String = events
            .iter()
            .filter(|(event, _)| *event == "response.output_text.delta")
            .filter_map(|(_, data)| serde_json::from_str::<ResponseOutput>(data).ok()?.delta)
            .collect();
        assert!(!streamed.is_empty(), "The round streams no text");
    }

    /// The system tests wait for this answer with the citation markers stripped out by the
    /// frontend, and the committed screenshots show it with them rendered as citation pills, so
    /// rewording either form here, or shifting a space around a marker, fails the chatbot specs.
    #[test]
    fn the_search_round_answers_the_text_the_system_tests_wait_for() {
        let answer = SEARCH_ANSWER_DELTAS.concat();
        assert_eq!(
            answer,
            "Hello! How can I assist 【0:2†source】 you 【0:1†source】 today?【0:2†source】"
        );

        // The frontend's REMOVE_CITATIONS_REGEX, which produces the text the specs wait for.
        let stripped = Regex::new(r"\s*?【\d+:\d+†source】")
            .expect("the citation regex compiles")
            .replace_all(&answer, "");
        assert_eq!(stripped, "Hello! How can I assist you today?");
    }

    /// The urls are the only part of the search output the chatbot reads, and it reads them out of
    /// a JSON string nested in a JSON string, so the nesting only fails where it is parsed: when
    /// the answer's citations are saved.
    #[test]
    fn the_search_round_streams_document_urls() {
        let body = search_and_text_round(BASE_URL);

        let search_outputs: Vec<String> = sse_events(&body)
            .into_iter()
            .filter_map(|(_, data)| {
                match serde_json::from_str::<ResponseOutput>(data)
                    .ok()?
                    .item?
                    .known()?
                {
                    OutputItem::AzureAiSearchCallOutput { output, .. }
                        if output.contains("get_urls") =>
                    {
                        Some(output)
                    }
                    _ => None,
                }
            })
            .collect();
        assert!(
            !search_outputs.is_empty(),
            "The search round streams no search output with urls"
        );
        for output in search_outputs {
            let parsed: AISearchOutput = serde_json::from_str(&output)
                .unwrap_or_else(|e| panic!("The search output does not parse: {e}\n{output}"));
            assert_eq!(parsed.get_urls.len(), 3);
            for url in parsed.get_urls {
                assert!(url.as_str().starts_with(BASE_URL), "{url}");
            }
        }
    }

    /// An answer cut short by the token limit ends on `response.incomplete`, never on
    /// `response.completed`.
    #[test]
    fn the_incomplete_answer_round_ends_on_incomplete_not_completed() {
        let body = respond(&MockRequest::chat(INCOMPLETE_ANSWER_TRIGGER));
        let events = sse_events(&body);
        assert_eq!(
            events.last().map(|(event, _)| *event),
            Some("response.incomplete")
        );
        assert!(
            !events
                .iter()
                .any(|(event, _)| *event == "response.completed"),
            "an incomplete round must not also carry a response.completed"
        );
    }

    /// A stream closed before Azure sends a terminal event must not carry one, or it stops
    /// exercising the shape a proxy's clean EOF produces.
    #[test]
    fn the_truncated_stream_round_carries_no_terminal_event() {
        let body = respond(&MockRequest::chat(TRUNCATED_STREAM_TRIGGER));
        let events = sse_events(&body);
        assert!(!events.is_empty(), "the round streams no events at all");
        assert!(
            !events
                .iter()
                .any(|(event, _)| *event == "response.completed" || *event == "response.incomplete"),
            "a truncated stream must carry neither response.completed nor response.incomplete"
        );
    }

    /// The completed search output this scenario carries fails to parse as the chatbot's
    /// search-output schema, on a `completed` item rather than the in-progress placeholder every
    /// other search scenario here uses.
    #[test]
    fn the_malformed_search_output_round_carries_a_completed_output_that_fails_to_parse() {
        let body = respond(&MockRequest::chat(MALFORMED_SEARCH_OUTPUT_TRIGGER));
        let events = sse_events(&body);
        let output = events
            .iter()
            .find_map(|(_, data)| {
                match serde_json::from_str::<ResponseOutput>(data)
                    .ok()?
                    .item?
                    .known()?
                {
                    OutputItem::AzureAiSearchCallOutput { output, .. } => Some(output),
                    _ => None,
                }
            })
            .expect("the round carries a search output item");
        assert!(
            serde_json::from_str::<AISearchOutput>(&output).is_err(),
            "the output was expected to fail the chatbot's search-output schema: {output}"
        );
    }

    /// An item type the chatbot has no variant for still deserializes as
    /// `ReceivedOutputItem::Unreadable` rather than failing the line it arrives on.
    #[test]
    fn the_unknown_item_type_round_deserializes_as_unreadable() {
        let body = respond(&MockRequest::chat(UNKNOWN_ITEM_TYPE_TRIGGER));
        let events = sse_events(&body);
        let saw_unreadable = events.iter().any(|(event, data)| {
            event.starts_with("response.output_item.")
                && matches!(
                    serde_json::from_str::<ResponseOutput>(data)
                        .ok()
                        .and_then(|r| r.item),
                    Some(ReceivedOutputItem::Unreadable(_))
                )
        });
        assert!(saw_unreadable, "the round carries no unreadable item");
    }
}
