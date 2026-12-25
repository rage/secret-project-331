use anyhow::Result;
use headless_lms_server::openapi::{
    AuthApiDoc, CmsApiDoc, CourseMaterialApiDoc, ErrorsApiDoc, ExerciseServicesClientApiDoc,
    MainFrontendApiDoc,
};
use headless_lms_server::programs;
use std::future::Future;
use std::path::{Path, PathBuf};
use utoipa::OpenApi;

#[cfg(not(target_env = "msvc"))]
use tikv_jemallocator::Jemalloc;

/// Using jemalloc instead of the system allocator for:
/// 1. Better performance in long-running processes
/// 2. Better memory fragmentation handling - prevents memory usage from appearing to grow over time
///    (particularly important for async web servers)
///
/// Windows builds use system allocator as jemalloc isn't well-supported there.
#[cfg(not(target_env = "msvc"))]
#[global_allocator]
static GLOBAL: Jemalloc = Jemalloc;

struct Program {
    name: &'static str,
    execute: Box<dyn Fn() -> Result<()> + Sync>,
}

fn main() -> Result<()> {
    // Only aws-lc-rs offers the X25519MLKEM768 post-quantum key exchange; ring does not.
    rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .expect("failed to install rustls aws-lc-rs crypto provider");

    let programs_list = vec![
        Program {
            name: "credit-registrar",
            execute: Box::new(|| {
                tokio_run(programs::credit_registration_workers::credit_registrar_main())
            }),
        },
        Program {
            name: "course-designer-weekly-digest",
            execute: Box::new(|| tokio_run(programs::course_designer_weekly_digest::main())),
        },
        Program {
            name: "doc-file-generator",
            execute: Box::new(|| tokio_run(programs::doc_file_generator::main())),
        },
        Program {
            name: "email-deliver",
            execute: Box::new(|| tokio_run(programs::email_deliver::main())),
        },
        Program {
            name: "teacher-newsletter",
            execute: Box::new(|| tokio_run(programs::teacher_newsletter::main())),
        },
        Program {
            name: "ended-exams-processor",
            execute: Box::new(|| tokio_run(programs::ended_exams_processor::main())),
        },
        Program {
            name: "exercise-answer-upload-reaper",
            execute: Box::new(|| tokio_run(programs::exercise_answer_upload_reaper::main())),
        },
        Program {
            name: "exercise-spec-upload-reaper",
            execute: Box::new(|| tokio_run(programs::exercise_spec_upload_reaper::main())),
        },
        Program {
            name: "open-university-registration-link-fetcher",
            execute: Box::new(|| {
                tokio_run(programs::open_university_registration_link_fetcher::main())
            }),
        },
        Program {
            name: "lti-failure-digest",
            execute: Box::new(|| tokio_run(programs::lti_failure_digest::main())),
        },
        Program {
            name: "lti-reaper",
            execute: Box::new(|| tokio_run(programs::lti_reaper::main())),
        },
        Program {
            name: "lti-syncer",
            execute: Box::new(|| tokio_run(programs::lti_syncer::main())),
        },
        Program {
            name: "regrader",
            execute: Box::new(|| tokio_run(programs::regrader::main())),
        },
        Program {
            name: "seed",
            execute: Box::new(|| tokio_run(programs::seed::main())),
        },
        Program {
            name: "service-info-fetcher",
            execute: Box::new(|| tokio_run(programs::service_info_fetcher::main())),
        },
        Program {
            name: "peer-review-updater",
            execute: Box::new(|| tokio_run(programs::peer_review_updater::main())),
        },
        Program {
            name: "start-server",
            // we'll run the server on the actix runtime without boxing it
            execute: Box::new(|| actix_run(programs::start_server::main())),
        },
        Program {
            name: "sorter",
            execute: Box::new(|| {
                // not async so no need to involve a runtime
                programs::sorter::sort()?;
                Ok(())
            }),
        },
        Program {
            name: "suotar-syncer",
            execute: Box::new(|| {
                tokio_run(programs::credit_registration_workers::suotar_syncer_main())
            }),
        },
        Program {
            name: "sync-tmc-users",
            execute: Box::new(|| tokio_run(programs::sync_tmc_users::main())),
        },
        Program {
            name: "calculate-page-visit-stats",
            execute: Box::new(|| tokio_run(programs::calculate_page_visit_stats::main())),
        },
        Program {
            name: "chatbot-syncer",
            execute: Box::new(|| tokio_run(programs::chatbot_syncer::main())),
        },
        Program {
            name: "mailchimp-syncer",
            execute: Box::new(|| tokio_run(programs::mailchimp_syncer::main())),
        },
        Program {
            name: "export-openapi",
            execute: Box::new(export_openapi_specs),
        },
    ];

    let program_name = std::env::args().nth(1).unwrap_or_else(|| {
        eprintln!("Error: No program name provided as the first argument.");
        print_valid_programs(&programs_list);
        std::process::exit(1);
    });

    match programs_list
        .iter()
        .find(|p| p.name == program_name.as_str())
    {
        Some(program) => {
            (program.execute)()?;
        }
        _ => {
            eprintln!("Error: Unknown program name: '{}'.", program_name);
            print_valid_programs(&programs_list);
            std::process::exit(1);
        }
    }

    Ok(())
}

/// Prints all valid program names to stderr.
fn print_valid_programs(programs: &[Program]) {
    eprintln!("Valid program names are:");
    for program in programs {
        eprintln!("  - {}", program.name);
    }
}

// tokio's default runtime can use multiple threads, so it's less prone to stack overflows when spawning lots of tasks
// making it better suited for non-actix-web tasks
fn tokio_run<F>(f: F) -> Result<()>
where
    F: Future<Output = Result<()>> + 'static,
{
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    rt.block_on(f)
}

fn actix_run<F>(f: F) -> Result<()>
where
    F: Future<Output = Result<()>> + 'static,
{
    let rt = actix_web::rt::Runtime::new()?;
    rt.block_on(f)
}

/// Generates OpenAPI JSON files for all frontend consumers.
fn export_openapi_specs() -> Result<()> {
    let output_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../server/openapi");
    std::fs::create_dir_all(&output_dir)?;
    write_spec(
        &output_dir.join("main-frontend.openapi.generated.json"),
        MainFrontendApiDoc::openapi(),
    )?;
    write_spec(
        &output_dir.join("cms.openapi.generated.json"),
        CmsApiDoc::openapi(),
    )?;
    write_spec(
        &output_dir.join("course-material.openapi.generated.json"),
        CourseMaterialApiDoc::openapi(),
    )?;
    write_spec(
        &output_dir.join("auth.openapi.generated.json"),
        AuthApiDoc::openapi(),
    )?;
    write_spec(
        &output_dir.join("errors.openapi.generated.json"),
        ErrorsApiDoc::openapi(),
    )?;
    write_spec(
        &output_dir.join("exercise-services-client.openapi.generated.json"),
        ExerciseServicesClientApiDoc::openapi(),
    )?;
    Ok(())
}

/// Writes one OpenAPI document into a pretty-printed JSON file.
fn write_spec(path: &Path, spec: utoipa::openapi::OpenApi) -> Result<()> {
    let json = serde_json::to_string_pretty(&spec)?;
    std::fs::write(path, json)?;
    println!("Wrote {}", path.display());
    Ok(())
}
