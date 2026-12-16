//! Content of the `guide` tool: per block type from the CMS schema export, per topic hand-written.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::engine::{EditError, EditErrorCode, PageType};
use crate::validator::BlockSchemas;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum GuideTopic {
    Editing,
    CourseStructure,
    CourseSettings,
    PublishingAndRisk,
    PreviewsAndChecks,
    CitationsAndGlossary,
    RichText,
    Exercises,
    Uploads,
}

impl GuideTopic {
    pub const ALL: [GuideTopic; 9] = [
        GuideTopic::Editing,
        GuideTopic::CourseStructure,
        GuideTopic::CourseSettings,
        GuideTopic::PublishingAndRisk,
        GuideTopic::PreviewsAndChecks,
        GuideTopic::CitationsAndGlossary,
        GuideTopic::RichText,
        GuideTopic::Exercises,
        GuideTopic::Uploads,
    ];

    fn text(self) -> &'static str {
        match self {
            GuideTopic::Editing => EDITING,
            GuideTopic::CourseStructure => COURSE_STRUCTURE,
            GuideTopic::CourseSettings => COURSE_SETTINGS,
            GuideTopic::PublishingAndRisk => PUBLISHING_AND_RISK,
            GuideTopic::PreviewsAndChecks => PREVIEWS_AND_CHECKS,
            GuideTopic::CitationsAndGlossary => CITATIONS_AND_GLOSSARY,
            GuideTopic::RichText => RICH_TEXT,
            GuideTopic::Exercises => EXERCISES,
            GuideTopic::Uploads => UPLOADS,
        }
    }
}

const EDITING: &str = "\
patch_page_content takes ops {op, path, from, through, value, position, to_page, label, at_text}.
- add: value is a block or a list of blocks; position before/after a block path or start/end of a children list (\"\" or /<id>/innerBlocks).
- replace /<id>: a block, keeping its id; fields you leave out keep their values; a container's replacement needs innerBlocks (use {\"clientId\":\"…\"} stubs to keep children).
- replace /<id>/attributes/<name>: sets one attribute at any depth; a missing key is added. remove on it deletes the attribute.
- replace on a children list or \"\": array rules: a stub keeps a block, a block with clientId replaces it, a block without one is new; leaving out an existing block or naming an unknown id is an error. Use this to reorder.
- move/copy: from (+through) to path+position; to_page moves or copies to another page. move keeps ids, copy assigns new ones (a copied exercise becomes a new exercise without submissions).
- remove: a block or a range (path + through).
- wrap (path, through, value: the container), unwrap (path), split (path, at_text: the second block starts there), merge (from into path; from must be the next sibling).
- Exercise blocks can be moved, copied and removed, not replaced or edited; patch_exercise edits an exercise's name, own deadline and instructions.
- dry_run: true stages nothing and returns the diff; read_back reads the result in the same call.";

const COURSE_STRUCTURE: &str = "\
get_course_structure returns {course: {pages, modules: [{chapters: [{pages}]}]}}. The first page of a chapter is its front page (is_chapter_front_page: true); the course front page (/) is always first in /course/pages; the default module is always first and has no name.
patch_course_structure ops: replace fields (module name; chapter name, color, opens_at, deadline, unlock_points_percentage_override, completion_points_percentage_override; page title, url_path, hidden), remove (field to null, or an entity or page range), add (module, chapter or page; a chapter gets a front page; a page may carry blocks), move, copy (page or chapter; new ids, -copy suffix), reorder (value: exactly the current ids in the new order).
- Chapter numbers and /chapter-N paths are recomputed after every call. A chapter page's url_path is its last segment, e.g. \"loops\" for /chapter-2/loops; the front page's path is always /chapter-N. A hero section's label shows \"chapter N\" by itself while useDefaultTextForLabel is on and the label is unset or \"Chapter number...\"; leave it so, as a hand-set number goes stale when pages move.
- url_path is unique in the course after the call; paths can be swapped in one call. Changed paths get redirects automatically; removed pages get none.
- A new page that translates a page of another language version of the course takes pair_with: <that page's id>; it joins that page's page_language_group_id at publish, so language switching links the two. The source page must be published, and the group can't already have a page in this course.
- dry_run: true returns an outline of the changed chapters and pages (counts, then one line each: old -> new path, title, position) and the redirects; read it against your plan, as detail: true adds the full diff.
- Pages with exercises stay inside chapters. Settings (completion, credits, certificates, chapter opening) are edited with patch_course_settings; see the course-settings topic.
- A chapter's unlock_points_percentage_override (0-100) replaces its module's chapter_unlock_points_percentage for that chapter, and completion_points_percentage_override (0-100) its module's chapter_points_percentage_threshold; null uses the module's value. 0 lifts the opening requirement, or exempts the chapter from both per-chapter completion rules.";

const COURSE_SETTINGS: &str = "\
get_course_settings shows each module's completion and credit settings; patch_course_settings sets one with replace /<module id>/<setting> (remove sets a nullable one to null). The settings of a module must fit together when the call ends, by the same rules as the teacher's module editor, so change related settings in one call.
- exercise_numbering numbers every exercise of the material, quizzes too, in material order: per_chapter (3.2), course_wide (17) or off. Changing it, or moving, adding or removing any exercise, renumbers the exercises after it once published; list_exercises and get_exercise show the numbers students see now.
- Chapter opening: with chapter_locking_enabled on, chapter_unlock_rule lock_previous has students mark a chapter done, which locks its exercises and opens the next one; points_in_previous opens the next chapter once the student has a module's chapter_unlock_points_percentage (1-100) of the previous chapter's points, so every module with exercises needs it. With lock_previous the percentage is optional and is needed before marking a chapter done. Opened chapters stay open: lowering a percentage or switching to points_in_previous opens chapters at once for students who qualify, and raising it closes nothing. A points requirement can't coexist with exercises the teacher reviews after locking (teacher_reviews_answer_after_locking, on by default); the call is refused and names them. replace /course/all_exercises/teacher_reviews_answer_after_locking false turns it off in every exercise of the course: put it in the same call as the rule or percentage change. patch_exercise sets it for one exercise.
- exam_requirement: none, platform (an exam on this platform, linked to the course), examinarium, or elsewhere (then exam_location_description says where). The platform knows nothing about an exam outside it.
- completion_method says how students pass. not_decided grants nothing; new modules start with it. by_requirements completes students automatically once they reach points_threshold and exercises_attempted_threshold (exact counts; an unset one isn't required), and only when no exam is required. by_exam needs exam_requirement platform: students pass when they reach the pass mark of any linked exam that has one, once that exam has ended, and the thresholds are then only the condition for taking the exam. requirement_scope overall counts the thresholds over the whole module; per_chapter instead needs chapter_points_percentage_threshold and/or chapter_exercises_attempted_percentage_threshold (1-100) in every chapter with exercises. Unopened chapters count, so with locking nobody completes until every chapter has opened, and every chapter with exercises added later is a new requirement. Switching scope clears the other scope's thresholds. teacher_adds: the teacher adds the completions; the only choice for an exam outside the platform, and for a platform exam graded manually or without a pass mark.
- credit_registration_route: platform (this platform registers the completions in Sisu; registration_link is then required), certificate_only (no credits, a rare exception; not with an exam outside the platform), or external (the teacher registers the credits outside this platform, e.g. straight from Examinarium; only with an exam outside the platform). external is strongly discouraged: the platform then has no completions, so students get a worse experience, support can't help them, the MOOC Center loses sight of the course and the statistics that affect funding break. Recommend that the teacher adds the exam results here as completions instead.
- uh_course_code and ects_credits are always required. certification_enabled turns certificates on.
- Changing completion_method, requirement_scope, any threshold, exam_requirement, credit_registration_route, uh_course_code, ects_credits or registration_link after students have completed the module is risky, and so is a chapter's completion override. Changing chapter_unlock_rule, a chapter_unlock_points_percentage or a chapter's unlock override while chapters are locked and students are enrolled is risky. So is changing an exercise's teacher_reviews_answer_after_locking while chapters are locked, if it has submissions or is open while students are enrolled.";

const PUBLISHING_AND_RISK: &str = "\
Every write stages into your open changeset for the course; later calls build on it, and reads show it unless state is published. list_changesets shows it, discard_changeset drops it, publish_changeset publishes it.
A change is risky only in live content (not draft, not test mode, not a hidden page, not a chapter that hasn't opened):
- removing an exercise block whose exercise has submissions, or a page or chapter containing one
- removing a visible page or an open chapter
- moving a deadline earlier or adding one to an open chapter; moving an open chapter's opening time later
- changing an exercise's own deadline so that the deadline that applies to it moves earlier, or it gets one, while its chapter is open
- changing an exercise's teacher_reviews_answer_after_locking while the published course locks chapters, if the exercise has submissions or is open while students are enrolled; not while published chapter locking is off, even if the changeset turns it on
- changing how students pass a module, its exam or its credit registration (route, course code, credits, registration link), or the module completion requirement, after completions exist; turning chapter locking on or off; changing what opens chapters (unlock rule, a module's percentage, a chapter's unlock override) while students are enrolled
publish_changeset refuses changesets with risky changes; the teacher publishes those on the review page. Size alone is never risky; moving exercises is never risky, even when the move changes which chapter deadline applies. Publishing fails if a staged page or entity changed live meanwhile: drop just those with discard_changeset and entities, read their published state again and redo your edits to them.
A write fails with staged_state_changed when a parallel call changed what it read; read again and repeat it.
After publishing, get_history lists changes and revert_change undoes one write call.";

const PREVIEWS_AND_CHECKS: &str = "\
get_preview_link returns read-only URLs, valid about 2 hours, no login needed, of staged state or, with nothing staged, of the published pages: without page or pages, one URL for all pages the changeset adds or changes (all course pages when nothing is staged), which the preview page lists and opens one at a time (?page=<id> picks one); page or pages gives a URL per page. Open it with your own browser tooling (playwright-cli) in a desktop or mobile viewport and check: render and console errors, LaTeX errors (.katex-error), broken links and images, and accessibility (axe). The preview shows each exercise's name, task instructions and review instructions, but not the exercise itself to answer, and has no chapter navigation; the changeset URL lists the changed pages and renders the Pages in chapter list on chapter front pages. Checks are expected before a changeset is published.";

const CITATIONS_AND_GLOSSARY: &str = "\
Citations are written in rich text as \\cite{key}, \\cite[postnote]{key} or \\cite[prenote][postnote]{key}, where key is a reference's citation_key. References hold one BibTeX entry each (fields citation_key, bibtex); the entry's key must equal citation_key and be unique in the course. The server checks only an entry's structure; pages render citations with a stricter parser, so keep to standard BibTeX and preview a page that cites a new entry.
Glossary terms (fields term, definition) are highlighted automatically wherever the exact term appears, case-sensitively, as a whole word: a letter (ä and ö included), digit or _ at the term's edge never touches another one, so \"äly\" isn't highlighted in \"tekoäly\" and an inflected form like \"algoritmin\" isn't highlighted for \"algoritmi\". A tag counts as a word edge. Nothing is marked up in the content.
Renaming a citation_key rewrites its citations in page content and exercise instructions. Removing a reference, or renaming or removing a term, changes no content; the result lists the pages and exercise instructions that use it.";

const RICH_TEXT: &str = "\
Rich-text attributes hold the HTML the editor stores, with inline formats only, in exactly the shapes the editor produces (see rich_text_formats). No block-level tags, scripts, event attributes, style attributes or inline images. Inline math is [latex]x^2[/latex], rendered with KaTeX like moocfi/latex blocks; inside it only &amp; is decoded. The editor's <math> format renders as browser MathML and looks different: use it only where the page already does. Write &amp;, &lt; and &gt; as entities. Matching in find_replace sees this markup: <em>for</em> loops doesn't match \"for loops\". The validator normalises harmless differences and rejects anything that would change meaning.";

const EXERCISES: &str = "\
An exercise block on a page holds only the exercise id (exercise_id in reads). get_exercise reads the exercise: name, tasks, review settings and its instructions; patch_exercise edits the name, the own deadline, teacher_reviews_answer_after_locking, each task's instructions (/tasks/<task id>) and the review instructions (/review_instructions) with page-content ops. Everything else (points, tries, task specs, review thresholds and questions) is read-only; the teacher edits it in the editor.
- The effective deadline is the exercise's own, else its chapter's. Chapter deadlines are strongly preferred: own deadlines are easy to miss when dates change. Add one only when the teacher asks; deadline: null clears it. Times are RFC 3339 with an offset.
- /tasks/<task id>/specs reads a task's private, public and model solution specs together; the private spec is what the editor saves and the only authoritative one, and the service derives the others from it, so they can lag behind a staged change until publish. Specs hold answer keys: never copy them into what students see.
- Instructions take the blocks the editor allows there, which the validator checks; exercise blocks can't be nested in them.
- Review instructions show only for exercises with peer or self reviews. Most exercises use the course default review config, so its instructions are shared: review_config edit_course_default edits them for every exercise using it. Prefer that. fork gives one exercise its own copy of the default settings and questions, for an exercise with special needs; use_course_default drops an exercise's own settings again, and the result lists what it drops.
- Switching review settings is allowed after students have given reviews, but the result and the review page warn about it.
- teacher_reviews_answer_after_locking, on by default: in a chapter-locking course, answers get points only after the teacher reviews them once the student locks the chapter. It can't be on in a chapter that needs points to open the next chapter or to be marked done. patch_course_settings replace /course/all_exercises/teacher_reviews_answer_after_locking sets it in every exercise at once; see course-settings.
- Name and instruction edits are never risky; deadline and teacher_reviews_answer_after_locking changes are risky as in publishing-and-risk.
- find_replace and structural_replace include instructions by default (include_exercise_instructions) and find_replace exercise names with include_exercise_names; matches in the course default review instructions are listed once and change every exercise using it. Bulk tools never fork. Regexes (find_replace regex: true, structural_replace text_regex) use Rust regex syntax: no backreferences or lookaround; (?i) for case-insensitive.";

const UPLOADS: &str = "\
Ways to get an image or file into the course:
- Agents that can run a shell: start_file_upload {course, file_name} returns upload_url and url. Send the file with one PUT before expires_at: curl -sS -T <local file> '<upload_url>'. Each link takes one upload.
- Chat clients that can't read the file's bytes: ask the teacher to upload the image in the course editor and give you its URL.
Then add a core/image block with url set to the returned url and alt saying what the image shows for someone who can't see it (alt \"\" only for purely decorative images), and check it with get_preview_link.
The file type comes from its content and must match the file name's extension. HEIC/HEIF photos are refused because browsers can't show them: convert them to JPEG, PNG or WebP first. Images may be at most 10 MiB.";

/// Appended to the exercises topic for global admins, who see the admin-only tools.
pub const EXERCISES_FOR_ADMINS: &str = "\
You are a global admin, so you also have:
- patch_exercise_tasks: an exercise's slides and tasks, staged like other edits. link_repository_exercise makes a task use a repository exercise: it sets the exercise type and builds the private spec as the editor does. A TMC task can't be published without a repository exercise. unlink_repository_exercise switches a task from its repository exercise to the exercise_type it names. replace_task switches a task to another exercise service or replaces its private spec; add_task, remove_task, move_task, add_slide and remove_slide change the structure, and every slide keeps at least one task. New tasks have empty instructions; patch_exercise edits them. Changing the tasks, slides, private specs or repository exercises of an exercise with submissions is risky.
- get_exercise_repositories: the course's repositories, and with repository their exercises with ids, parts and the published tasks using each.
- manage_exercise_repository: add, update, sync or delete a repository. It takes effect immediately and isn't staged, so it can't be discarded or reverted. A private repository needs a deploy key: generate_deploy_key returns a public key to add to the repository; private keys are never taken. A sync runs in the background; read its outcome with get_exercise_repositories. It re-derives specs only for tasks whose exercise changed; sync with refresh_specs: true re-derives every linked task, e.g. after the exercise service changed how it derives specs.
- guide exercise_types [\"<type>\"] returns the JSON Schema, examples and notes of a type's private spec, where the service serves one. patch_exercise_tasks checks the private specs it writes against it; specs of other types are checked by their service at publish, and a refusal there names the exercise, task and service.";

/// The `guide` tool's result: the guide of each block type and topic asked for, or with neither
/// asked for, the index of both. `schemas` may be `None` only when only topics are asked for.
pub fn answer(
    schemas: Option<&BlockSchemas>,
    block_types: &[String],
    topics: &[GuideTopic],
) -> Result<Value, EditError> {
    let mut answer = Map::new();
    if let Some(schemas) = schemas {
        if block_types.is_empty() && topics.is_empty() {
            return Ok(index(schemas));
        }
        if !block_types.is_empty() {
            answer = blocks_guide(schemas, block_types)?;
        }
    }
    if !topics.is_empty() {
        answer.insert("topics".into(), topics_guide(topics));
    }
    Ok(Value::Object(answer))
}

/// What the guide covers: its topics and the block types each page type allows.
fn index(schemas: &BlockSchemas) -> Value {
    json!({
        "topics": GuideTopic::ALL,
        "block_types_by_page_type": schemas.page_types,
        "schema_version": schemas.version,
        "usage": "Call guide with block_types and/or topics for details.",
    })
}

/// The hand-written guide of each topic.
fn topics_guide(topics: &[GuideTopic]) -> Value {
    json!(
        topics
            .iter()
            .map(|topic| json!({"topic": topic, "text": topic.text()}))
            .collect::<Vec<_>>()
    )
}

/// Each block type's schema, nesting rules and an example add op, with the rich-text formats.
/// Errors on an unknown block type, listing similar ones.
fn blocks_guide(
    schemas: &BlockSchemas,
    block_types: &[String],
) -> Result<Map<String, Value>, EditError> {
    let blocks = block_types
        .iter()
        .map(|name| block_guide(schemas, name))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Map::from_iter([
        ("blocks".to_string(), Value::Array(blocks)),
        (
            "rich_text_formats".to_string(),
            json!(schemas.rich_text_formats),
        ),
        ("schema_version".to_string(), json!(schemas.version)),
    ]))
}

fn block_guide(schemas: &BlockSchemas, name: &str) -> Result<Value, EditError> {
    let Some(schema) = schemas.blocks.get(name) else {
        let suffix = name.rsplit('/').next().unwrap_or(name);
        let similar: Vec<&String> = schemas
            .blocks
            .keys()
            .filter(|k| k.contains(suffix))
            .collect();
        return Err(
            EditError::new(EditErrorCode::NotFound, format!("no block type \"{name}\""))
                .with_details(
                    json!({"similar": similar, "all": schemas.blocks.keys().collect::<Vec<_>>()}),
                ),
        );
    };
    let page_types: Vec<&PageType> = schemas
        .page_types
        .iter()
        .filter(|(_, names)| names.iter().any(|n| n == name))
        .map(|(t, _)| t)
        .collect();
    let mut example_op =
        json!({"op": "add", "path": "", "position": "end", "value": schema.example});
    if name == "core/image" {
        // The schema export fills rich-text attributes only; an image is useless without these.
        example_op["value"]["attributes"]["url"] = json!("<url from start_file_upload>");
        example_op["value"]["attributes"]["alt"] = json!("<what the image shows>");
    }
    if schema
        .allowed_parents
        .as_ref()
        .is_some_and(|p| !p.iter().any(|p| p == "root"))
    {
        example_op["path"] = json!("/<parent id>/innerBlocks");
    }
    Ok(json!({
        "name": name,
        "title": schema.title,
        "description": schema.description,
        "attributes": schema.attributes,
        "allowed_parents": schema.allowed_parents,
        "allowed_children": schema.allowed_children,
        "template": schema.template,
        "template_lock": schema.template_lock,
        "page_types": page_types,
        "enabled_by_course_setting": schemas.course_feature_gated_blocks.get(name),
        "example_op": example_op,
    }))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::validator::{BlockSchema, RichTextFormat};

    fn schemas() -> BlockSchemas {
        BlockSchemas {
            version: "abc".into(),
            page_types: BTreeMap::from([(
                PageType::CoursePage,
                vec!["core/paragraph".into(), "core/list-item".into()],
            )]),
            course_feature_gated_blocks: BTreeMap::new(),
            max_request_bytes: 1_000_000,
            rich_text_formats: vec![RichTextFormat {
                name: "core/bold".into(),
                tag: "strong".into(),
                description: "Bold".into(),
            }],
            blocks: BTreeMap::from([
                (
                    "core/paragraph".into(),
                    BlockSchema {
                        title: "Paragraph".into(),
                        description: String::new(),
                        attributes: serde_json::from_value(
                            json!({"content": {"type": "string", "x-rich-text": true}}),
                        )
                        .unwrap(),
                        allowed_parents: None,
                        allowed_children: Some(vec![]),
                        template: None,
                        template_lock: None,
                        example: json!({"name": "core/paragraph", "attributes": {"content": "Example text."}, "innerBlocks": []}),
                    },
                ),
                (
                    "core/list-item".into(),
                    BlockSchema {
                        title: "List item".into(),
                        description: String::new(),
                        attributes: Map::new(),
                        allowed_parents: Some(vec!["core/list".into()]),
                        allowed_children: None,
                        template: None,
                        template_lock: None,
                        example: json!({}),
                    },
                ),
            ]),
        }
    }

    #[test]
    fn index_blocks_and_topics() {
        let index = index(&schemas());
        assert_eq!(index["topics"].as_array().unwrap().len(), 9);
        assert_eq!(index["topics"][1], json!("course-structure"));
        let guide = blocks_guide(
            &schemas(),
            &["core/paragraph".into(), "core/list-item".into()],
        )
        .unwrap();
        assert_eq!(guide["blocks"][0]["example_op"]["path"], json!(""));
        assert_eq!(
            guide["blocks"][1]["example_op"]["path"],
            json!("/<parent id>/innerBlocks")
        );
        assert_eq!(guide["blocks"][0]["page_types"], json!(["course-page"]));
        let topics = topics_guide(&[GuideTopic::RichText]);
        assert_eq!(topics[0]["topic"], json!("rich-text"));
        assert!(topics[0]["text"].as_str().unwrap().contains("[latex]"));
    }

    #[test]
    fn unknown_block_lists_similar() {
        let error = blocks_guide(&schemas(), &["moocfi/paragraph".into()]).unwrap_err();
        assert_eq!(error.details.unwrap()["similar"], json!(["core/paragraph"]));
    }
}
