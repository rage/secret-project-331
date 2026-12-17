use headless_lms_models::{
    email_templates::{EmailTemplateNew, EmailTemplateType, insert_email_template},
    user_passwords::insert_password_reset_token,
};
use serde_json::json;
use sqlx::{Pool, Postgres};
use uuid::Uuid;

use super::seed_users::SeedUsersResult;

pub async fn seed_generic_emails(
    db_pool: Pool<Postgres>,
    seed_users_result: SeedUsersResult,
) -> anyhow::Result<()> {
    info!("inserting password reset emails");

    let mut conn = db_pool.acquire().await?;

    let english_subject = Some("Reset password request");
    let english_body = json!([
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "95acea49-1c92-4d54-9854-707e1bfee010",
            "attributes": {
                "content": "Hello, it seems you requested a password reset.",
                "dropCap": false
            },
            "innerBlocks": []
        },
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "ceac591d-b291-40b2-8da7-6f437a6a8fce",
            "attributes": {
                "content": "Click the button below to choose a new password.",
                "dropCap": false
            },
            "innerBlocks": []
        },
        {
            "name": "core/buttons",
            "isValid": true,
            "clientId": "e1000000-0000-0000-0000-000000000001",
            "attributes": {},
            "innerBlocks": [
                {
                    "name": "core/button",
                    "isValid": true,
                    "clientId": "e1000000-0000-0000-0000-000000000002",
                    "attributes": {
                        "text": "Reset password",
                        "url": "{{RESET_LINK}}"
                    },
                    "innerBlocks": []
                }
            ]
        },
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "6a4165a1-38e1-4a17-b364-5f265afc7d23",
            "attributes": {
                "content": "If you did not request a password reset, please ignore this message.",
                "dropCap": false
            },
            "innerBlocks": []
        }
    ]);

    let english_template = EmailTemplateNew {
        template_type: EmailTemplateType::ResetPasswordEmail,
        language: Some("en".to_string()),
        content: Some(english_body),
        subject: english_subject.map(|s| s.to_string()),
    };

    insert_email_template(&mut conn, None, english_template, english_subject).await?;

    let finnish_subject = Some("Salasanan palautuspyyntö");
    let finnish_body = json!([
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "a9de49ff-919f-44b4-a085-9210ce0da94b",
            "attributes": {
                "content": "Hei, olet pyytänyt salasanan palautusta.",
                "dropCap": false
            },
            "innerBlocks": []
        },
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "c145bae4-9ff5-4194-8913-50f8900c20c8",
            "attributes": {
                "content": "Valitse uusi salasana alla olevasta painikkeesta.",
                "dropCap": false
            },
            "innerBlocks": []
        },
        {
            "name": "core/buttons",
            "isValid": true,
            "clientId": "e2000000-0000-0000-0000-000000000001",
            "attributes": {},
            "innerBlocks": [
                {
                    "name": "core/button",
                    "isValid": true,
                    "clientId": "e2000000-0000-0000-0000-000000000002",
                    "attributes": {
                        "text": "Palauta salasana",
                        "url": "{{RESET_LINK}}"
                    },
                    "innerBlocks": []
                }
            ]
        },
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "ebd0d430-0ae3-4b85-9e8e-96481660ded4",
            "attributes": {
                "content": "Jos et pyytänyt salasanan palautusta, voit jättää tämän viestin huomiotta.",
                "dropCap": false
            },
            "innerBlocks": []
        }
    ]);

    let finnish_template = EmailTemplateNew {
        template_type: EmailTemplateType::ResetPasswordEmail,
        language: Some("fi".to_string()),
        content: Some(finnish_body),
        subject: finnish_subject.map(|s| s.to_string()),
    };

    insert_email_template(&mut conn, None, finnish_template, finnish_subject).await?;

    info!("inserting password reset token for user");
    let SeedUsersResult { sign_up_user, .. } = seed_users_result;
    insert_password_reset_token(
        &mut conn,
        sign_up_user,
        Uuid::parse_str("5a831370-6b7e-4ece-b962-6bc31c28fe53")?,
    )
    .await?;

    info!("inserting delete account email");

    let delete_subject = Some("Account deletion code");
    let delete_body = json!([
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "11111111-1111-1111-1111-111111111111",
            "attributes": {
                "content": "Hello, it seems you requested a code for deleting your account",
                "dropCap": false
            },
            "innerBlocks": []
        },
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "22222222-2222-2222-2222-222222222222",
            "attributes": {
                "content": "Use this verification code to delete your account:",
                "dropCap": false
            },
            "innerBlocks": []
        },
        {
            "name": "moocfi/email-one-time-code",
            "isValid": true,
            "clientId": "e3000000-0000-0000-0000-000000000001",
            "attributes": {
                "code": "{{CODE}}"
            },
            "innerBlocks": []
        },
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "33333333-3333-3333-3333-333333333333",
            "attributes": {
                "content": "If you did not request a code, please ignore this message.",
                "dropCap": false
            },
            "innerBlocks": []
        }
    ]);

    let delete_template = EmailTemplateNew {
        template_type: EmailTemplateType::DeleteUserEmail,
        language: Some("en".to_string()),
        content: Some(delete_body),
        subject: delete_subject.map(|s| s.to_string()),
    };

    insert_email_template(&mut conn, None, delete_template, delete_subject).await?;

    info!("inserting confirm email code email");

    let confirm_subject = Some("Email verification code");
    let confirm_body = json!([
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "44444444-4444-4444-4444-444444444444",
            "attributes": {
                "content": "Hello, please use this code to verify your email address",
                "dropCap": false
            },
            "innerBlocks": []
        },
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "55555555-5555-5555-5555-555555555555",
            "attributes": {
                "content": "Your verification code is:",
                "dropCap": false
            },
            "innerBlocks": []
        },
        {
            "name": "moocfi/email-one-time-code",
            "isValid": true,
            "clientId": "e3000000-0000-0000-0000-000000000002",
            "attributes": {
                "code": "{{CODE}}"
            },
            "innerBlocks": []
        },
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "66666666-6666-6666-6666-666666666666",
            "attributes": {
                "content": "If you did not request this code, please ignore this message.",
                "dropCap": false
            },
            "innerBlocks": []
        }
    ]);

    let confirm_template = EmailTemplateNew {
        template_type: EmailTemplateType::ConfirmEmailCode,
        language: Some("en".to_string()),
        content: Some(confirm_body),
        subject: confirm_subject.map(|s| s.to_string()),
    };

    insert_email_template(&mut conn, None, confirm_template, confirm_subject).await?;

    seed_email_ownership_verification_templates(&mut conn).await?;
    seed_network_verification_template(&mut conn).await?;
    seed_account_linking_templates(&mut conn).await?;
    seed_credit_registration_status_templates(&mut conn).await?;
    seed_credit_registration_hand_check_templates(&mut conn).await?;
    seed_teacher_newsletter_email(&mut conn).await?;
    seed_course_designer_weekly_digest_templates(&mut conn).await?;

    Ok(())
}

/// The mail that carries a student-number linking link. Every placeholder comes from the delivery
/// row because the recipient may have no account here, and the "you received this because" line has
/// to stay because the message is unsolicited. A migration cannot insert a row using an enum value
/// it adds itself, so in dev and tests these templates come only from here.
async fn seed_account_linking_templates(conn: &mut sqlx::PgConnection) -> anyhow::Result<()> {
    info!("inserting credit registration account linking emails");

    let english_subject =
        Some("Link your University of Helsinki student number to register your credits");
    let english_body = json!([
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "d1000000-0000-0000-0000-000000000001",
            "attributes": {
                "content": "Hello, we can see your enrolment on {{COURSE_NAME}}. To register your completion in Sisu, we need to link your University of Helsinki student number {{STUDENT_NUMBER}} to your account on courses.mooc.fi.",
                "dropCap": false
            },
            "innerBlocks": []
        },
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "d1000000-0000-0000-0000-000000000002",
            "attributes": {
                "content": "Log in to courses.mooc.fi with the account you use for the course, then press the button below.",
                "dropCap": false
            },
            "innerBlocks": []
        },
        {
            "name": "core/buttons",
            "isValid": true,
            "clientId": "e4000000-0000-0000-0000-000000000001",
            "attributes": {},
            "innerBlocks": [
                {
                    "name": "core/button",
                    "isValid": true,
                    "clientId": "e4000000-0000-0000-0000-000000000002",
                    "attributes": {
                        "text": "Link student number",
                        "url": "{{LINK}}"
                    },
                    "innerBlocks": []
                }
            ]
        },
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "d1000000-0000-0000-0000-000000000003",
            "attributes": {
                "content": "The link works once, for 14 days. It is fine if this email address is different from the one you use on courses.mooc.fi.",
                "dropCap": false
            },
            "innerBlocks": []
        },
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "d1000000-0000-0000-0000-000000000004",
            "attributes": {
                "content": "You got this email because you are enrolled on {{COURSE_NAME}} at the University of Helsinki. If that is not you, ignore this email.",
                "dropCap": false
            },
            "innerBlocks": []
        },
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "d1000000-0000-0000-0000-000000000005",
            "attributes": {
                "content": "Best regards,<br>MOOC.fi",
                "dropCap": false
            },
            "innerBlocks": []
        }
    ]);

    insert_email_template(
        conn,
        None,
        EmailTemplateNew {
            template_type: EmailTemplateType::CreditRegistrationAccountLinking,
            language: Some("en".to_string()),
            content: Some(english_body),
            subject: english_subject.map(|s| s.to_string()),
        },
        english_subject,
    )
    .await?;

    let finnish_subject =
        Some("Liitä Helsingin yliopiston opiskelijanumerosi, jotta voimme kirjata opintopisteesi");
    let finnish_body = json!([
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "d2000000-0000-0000-0000-000000000001",
            "attributes": {
                "content": "Hei, näemme ilmoittautumisesi kurssille {{COURSE_NAME}}. Jotta voimme kirjata suorituksesi Sisuun, meidän pitää liittää Helsingin yliopiston opiskelijanumerosi {{STUDENT_NUMBER}} courses.mooc.fi-tiliisi.",
                "dropCap": false
            },
            "innerBlocks": []
        },
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "d2000000-0000-0000-0000-000000000002",
            "attributes": {
                "content": "Kirjaudu courses.mooc.fi-palveluun sillä tilillä, jolla teet kurssia, ja paina sitten alla olevaa painiketta.",
                "dropCap": false
            },
            "innerBlocks": []
        },
        {
            "name": "core/buttons",
            "isValid": true,
            "clientId": "e5000000-0000-0000-0000-000000000001",
            "attributes": {},
            "innerBlocks": [
                {
                    "name": "core/button",
                    "isValid": true,
                    "clientId": "e5000000-0000-0000-0000-000000000002",
                    "attributes": {
                        "text": "Liitä opiskelijanumero",
                        "url": "{{LINK}}"
                    },
                    "innerBlocks": []
                }
            ]
        },
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "d2000000-0000-0000-0000-000000000003",
            "attributes": {
                "content": "Linkki toimii kerran, 14 päivän ajan. Ei haittaa, jos tämä sähköpostiosoite on eri kuin courses.mooc.fi:ssä käyttämäsi.",
                "dropCap": false
            },
            "innerBlocks": []
        },
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "d2000000-0000-0000-0000-000000000004",
            "attributes": {
                "content": "Sait tämän viestin, koska olet ilmoittautunut Helsingin yliopiston kurssille {{COURSE_NAME}}. Jos viesti ei ole sinulle, voit jättää sen huomiotta.",
                "dropCap": false
            },
            "innerBlocks": []
        },
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "d2000000-0000-0000-0000-000000000005",
            "attributes": {
                "content": "Terveisin,<br>MOOC.fi",
                "dropCap": false
            },
            "innerBlocks": []
        }
    ]);

    insert_email_template(
        conn,
        None,
        EmailTemplateNew {
            template_type: EmailTemplateType::CreditRegistrationAccountLinking,
            language: Some("fi".to_string()),
            content: Some(finnish_body),
            subject: finnish_subject.map(|s| s.to_string()),
        },
        finnish_subject,
    )
    .await?;

    Ok(())
}

/// The sender looks the account's pending code up at send time and substitutes `{{CODE}}`, as it does
/// for the login and account deletion codes.
///
/// A migration cannot insert a template row using an enum value it adds itself, so in dev and tests
/// the `verify_email_address` templates come only from here.
async fn seed_email_ownership_verification_templates(
    conn: &mut sqlx::PgConnection,
) -> anyhow::Result<()> {
    info!("inserting email address verification emails");

    let english_subject = Some("Confirm your email address");
    let english_body = json!([
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "77777777-7777-7777-7777-777777777777",
            "attributes": {
                "content": "Hello, please use this code to confirm the email address on your account.",
                "dropCap": false
            },
            "innerBlocks": []
        },
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "88888888-8888-8888-8888-888888888888",
            "attributes": {
                "content": "Your confirmation code is:",
                "dropCap": false
            },
            "innerBlocks": []
        },
        {
            "name": "moocfi/email-one-time-code",
            "isValid": true,
            "clientId": "e3000000-0000-0000-0000-000000000003",
            "attributes": {
                "code": "{{CODE}}"
            },
            "innerBlocks": []
        },
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "99999999-9999-9999-9999-999999999999",
            "attributes": {
                "content": "If you did not request this, you can ignore this message. Nothing changes until the code is entered.",
                "dropCap": false
            },
            "innerBlocks": []
        }
    ]);

    insert_email_template(
        conn,
        None,
        EmailTemplateNew {
            template_type: EmailTemplateType::VerifyEmailAddress,
            language: Some("en".to_string()),
            content: Some(english_body),
            subject: english_subject.map(|s| s.to_string()),
        },
        english_subject,
    )
    .await?;

    let finnish_subject = Some("Vahvista sähköpostiosoitteesi");
    let finnish_body = json!([
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "aaaaaaaa-7777-7777-7777-777777777777",
            "attributes": {
                "content": "Hei, vahvista tilisi sähköpostiosoite tällä koodilla.",
                "dropCap": false
            },
            "innerBlocks": []
        },
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "bbbbbbbb-8888-8888-8888-888888888888",
            "attributes": {
                "content": "Vahvistuskoodisi on:",
                "dropCap": false
            },
            "innerBlocks": []
        },
        {
            "name": "moocfi/email-one-time-code",
            "isValid": true,
            "clientId": "e3000000-0000-0000-0000-000000000004",
            "attributes": {
                "code": "{{CODE}}"
            },
            "innerBlocks": []
        },
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "cccccccc-9999-9999-9999-999999999999",
            "attributes": {
                "content": "Jos et pyytänyt tätä, voit jättää viestin huomiotta. Mikään ei muutu ennen kuin koodi syötetään.",
                "dropCap": false
            },
            "innerBlocks": []
        }
    ]);

    insert_email_template(
        conn,
        None,
        EmailTemplateNew {
            template_type: EmailTemplateType::VerifyEmailAddress,
            language: Some("fi".to_string()),
            content: Some(finnish_body),
            subject: finnish_subject.map(|s| s.to_string()),
        },
        finnish_subject,
    )
    .await?;

    Ok(())
}

/// The code a user with a role types to confirm a session from a browser or network we have not
/// seen on their account.
async fn seed_network_verification_template(conn: &mut sqlx::PgConnection) -> anyhow::Result<()> {
    info!("inserting network verification email");

    let subject = Some("New network");
    let body = json!([
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "f1000000-0000-0000-0000-000000000001",
            "attributes": {
                "content": "Hello, your account was used from a network we have not seen before. To continue, enter this code:",
                "dropCap": false
            },
            "innerBlocks": []
        },
        {
            "name": "moocfi/email-one-time-code",
            "isValid": true,
            "clientId": "f1000000-0000-0000-0000-000000000002",
            "attributes": {
                "code": "{{CODE}}"
            },
            "innerBlocks": []
        },
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "f1000000-0000-0000-0000-000000000003",
            "attributes": {
                "content": "If this was not you, do not enter the code. Change your password right away.",
                "dropCap": false
            },
            "innerBlocks": []
        }
    ]);

    insert_email_template(
        conn,
        None,
        EmailTemplateNew {
            template_type: EmailTemplateType::VerifyNetwork,
            language: Some("en".to_string()),
            content: Some(body),
            subject: subject.map(|s| s.to_string()),
        },
        subject,
    )
    .await?;

    let finnish_subject = Some("Uusi verkko");
    let finnish_body = json!([
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "f1000000-0000-0000-0000-000000000004",
            "attributes": {
                "content": "Hei, tiliäsi käytettiin verkosta, jota emme ole aiemmin nähneet. Jatka syöttämällä tämä koodi:",
                "dropCap": false
            },
            "innerBlocks": []
        },
        {
            "name": "moocfi/email-one-time-code",
            "isValid": true,
            "clientId": "f1000000-0000-0000-0000-000000000005",
            "attributes": {
                "code": "{{CODE}}"
            },
            "innerBlocks": []
        },
        {
            "name": "core/paragraph",
            "isValid": true,
            "clientId": "f1000000-0000-0000-0000-000000000006",
            "attributes": {
                "content": "Jos et itse käyttänyt tiliäsi, älä syötä koodia. Vaihda salasanasi heti.",
                "dropCap": false
            },
            "innerBlocks": []
        }
    ]);

    insert_email_template(
        conn,
        None,
        EmailTemplateNew {
            template_type: EmailTemplateType::VerifyNetwork,
            language: Some("fi".to_string()),
            content: Some(finnish_body),
            subject: finnish_subject.map(|s| s.to_string()),
        },
        finnish_subject,
    )
    .await?;

    Ok(())
}

/// The credit registration student mails. Their only link is the status page, since students enrol
/// in different ways.
async fn seed_credit_registration_status_templates(
    conn: &mut sqlx::PgConnection,
) -> anyhow::Result<()> {
    info!("inserting credit registration status emails");

    const BUTTON_AFTER_PARAGRAPH: usize = 2;

    let templates: [(EmailTemplateType, &str, &str, &str, &[&str]); 4] = [
        (
            EmailTemplateType::CreditRegistrationActionNeeded,
            "en",
            "One more step to get your credits registered",
            "See how to enrol",
            &[
                "Hello, congratulations on completing {{COURSE_NAME}}! You have earned {{CREDITS}} credits.",
                "To get your completion registered in Sisu, enrol on the course. The button below shows how. If you have already enrolled, you do not need to enrol again.",
                "After you enrol, we register your completion automatically. If your University of Helsinki student number is not linked yet, we first send a linking email to your email address in Sisu.",
                "Best regards,<br>MOOC.fi",
            ],
        ),
        (
            EmailTemplateType::CreditRegistrationActionNeeded,
            "fi",
            "Vielä yksi vaihe opintopisteiden kirjaamiseen",
            "Katso ilmoittautumisohjeet",
            &[
                "Hei, onnittelut kurssin {{COURSE_NAME}} suorittamisesta! Olet ansainnut {{CREDITS}} op.",
                "Jotta suorituksesi voidaan kirjata Sisuun, ilmoittaudu kurssille. Alla olevasta painikkeesta näet, miten. Jos olet jo ilmoittautunut, sinun ei tarvitse ilmoittautua uudelleen.",
                "Ilmoittautumisen jälkeen kirjaamme suorituksesi automaattisesti. Jos Helsingin yliopiston opiskelijanumeroasi ei ole vielä liitetty, lähetämme ensin liitosviestin Sisussa olevaan sähköpostiosoitteeseesi.",
                "Terveisin,<br>MOOC.fi",
            ],
        ),
        (
            EmailTemplateType::CreditRegistrationRegistered,
            "en",
            "Your credits have been registered",
            "See the details",
            &[
                "Hello, your completion of {{COURSE_NAME}} ({{CREDITS}} credits) is now registered in Sisu.",
                "You do not need to do anything else.",
                "Best regards,<br>MOOC.fi",
            ],
        ),
        (
            EmailTemplateType::CreditRegistrationRegistered,
            "fi",
            "Opintopisteesi on kirjattu",
            "Katso tiedot",
            &[
                "Hei, suorituksesi kurssilta {{COURSE_NAME}} ({{CREDITS}} op) on nyt kirjattu Sisuun.",
                "Sinun ei tarvitse tehdä muuta.",
                "Terveisin,<br>MOOC.fi",
            ],
        ),
    ];

    for (template_index, (template_type, language, subject, button_label, paragraphs)) in
        templates.into_iter().enumerate()
    {
        let mut blocks: Vec<_> = paragraphs
            .iter()
            .enumerate()
            .map(|(paragraph_index, content)| {
                json!({
                    "name": "core/paragraph",
                    "isValid": true,
                    "clientId": format!(
                        "d{}000000-0000-0000-0000-{:012}",
                        template_index + 3,
                        paragraph_index + 1
                    ),
                    "attributes": {
                        "content": content,
                        "dropCap": false
                    },
                    "innerBlocks": []
                })
            })
            .collect();
        blocks.insert(
            BUTTON_AFTER_PARAGRAPH,
            json!({
                "name": "core/buttons",
                "isValid": true,
                "clientId": format!("d{}000000-0000-0000-0000-{:012}", template_index + 3, 100),
                "attributes": {},
                "innerBlocks": [{
                    "name": "core/button",
                    "isValid": true,
                    "clientId": format!("d{}000000-0000-0000-0000-{:012}", template_index + 3, 101),
                    "attributes": { "text": button_label, "url": "{{STATUS_LINK}}" },
                    "innerBlocks": []
                }]
            }),
        );

        insert_email_template(
            conn,
            None,
            EmailTemplateNew {
                template_type,
                language: Some(language.to_string()),
                content: Some(json!(blocks)),
                subject: Some(subject.to_string()),
            },
            Some(subject),
        )
        .await?;
    }

    Ok(())
}

/// The emails support's hand checks send: the enrollment verdicts and the old-account instructions.
/// The same file is the source of the production insert, so the two cannot drift.
async fn seed_credit_registration_hand_check_templates(
    conn: &mut sqlx::PgConnection,
) -> anyhow::Result<()> {
    info!("inserting credit registration hand check emails");

    #[derive(serde::Deserialize)]
    struct SeedTemplate {
        template_type: EmailTemplateType,
        language: String,
        subject: String,
        content: serde_json::Value,
    }

    let templates: Vec<SeedTemplate> = serde_json::from_str(include_str!(
        "data/credit-registration-hand-check-emails.json"
    ))?;
    for template in templates {
        insert_email_template(
            conn,
            None,
            EmailTemplateNew {
                template_type: template.template_type,
                language: Some(template.language),
                content: Some(template.content),
                subject: Some(template.subject.clone()),
            },
            Some(&template.subject),
        )
        .await?;
    }
    Ok(())
}

pub async fn seed_teacher_newsletter_email(conn: &mut sqlx::PgConnection) -> anyhow::Result<()> {
    info!("inserting teacher newsletter email");

    let english_subject = Some("Weekly update on your courses");
    let english_body = json!([
        {
            "name": "moocfi/email-teacher-newsletter",
            "isValid": true,
            "clientId": "ac294325-1cb6-40b5-816e-4ac0e2e2b1f7",
            "attributes": {},
            "innerBlocks": []
        },
    ]);

    let english_template = EmailTemplateNew {
        template_type: EmailTemplateType::TeacherNewsletter,
        language: Some("en".to_string()),
        content: Some(english_body),
        subject: english_subject.map(|s| s.to_string()),
    };
    insert_email_template(conn, None, english_template, english_subject).await?;
    Ok(())
}

async fn seed_course_designer_weekly_digest_templates(
    conn: &mut sqlx::PgConnection,
) -> anyhow::Result<()> {
    let templates: [(&str, &str, &str, &[&str]); 2] = [
        (
            "en",
            "Weekly update: {{PLAN_NAME}}",
            "Open the plan",
            &[
                "Hello, here is this week's update on the course design plan {{PLAN_NAME}}.",
                "Current phase: {{ACTIVE_STAGE}}, planned to end on {{ACTIVE_STAGE_ENDS_ON}}. {{SCHEDULE_STATUS}}",
                "Tasks completed in the past week: {{COMPLETED_TASKS_LAST_WEEK}}",
                "Overall progress: {{COMPLETED_TASK_COUNT}} of {{TASK_COUNT}} tasks done.",
                "Course: {{COURSE_STATUS}}",
                "You get this email because you are a member of the plan. You can turn it off on the plan's members page.",
            ],
        ),
        (
            "fi",
            "Viikkokatsaus: {{PLAN_NAME}}",
            "Avaa suunnitelma",
            &[
                "Hei, tässä tämän viikon katsaus kurssisuunnitelmaan {{PLAN_NAME}}.",
                "Nykyinen vaihe: {{ACTIVE_STAGE}}, suunniteltu päättymään {{ACTIVE_STAGE_ENDS_ON}}. {{SCHEDULE_STATUS}}",
                "Viime viikolla tehdyt tehtävät: {{COMPLETED_TASKS_LAST_WEEK}}",
                "Kokonaistilanne: {{COMPLETED_TASK_COUNT}}/{{TASK_COUNT}} tehtävää tehty.",
                "Kurssi: {{COURSE_STATUS}}",
                "Saat tämän viestin, koska olet suunnitelman jäsen. Voit lopettaa viestit suunnitelman jäsensivulla.",
            ],
        ),
    ];
    for (template_index, (language, subject, button_label, paragraphs)) in
        templates.into_iter().enumerate()
    {
        let mut blocks: Vec<_> = paragraphs
            .iter()
            .enumerate()
            .map(|(paragraph_index, content)| {
                json!({
                    "name": "core/paragraph",
                    "isValid": true,
                    "clientId": format!(
                        "e{}000000-0000-0000-0000-{:012}",
                        template_index + 3,
                        paragraph_index + 1
                    ),
                    "attributes": { "content": content, "dropCap": false },
                    "innerBlocks": []
                })
            })
            .collect();
        blocks.insert(
            paragraphs.len() - 1,
            json!({
                "name": "core/buttons",
                "isValid": true,
                "clientId": format!("e{}000000-0000-0000-0000-{:012}", template_index + 3, 100),
                "attributes": {},
                "innerBlocks": [{
                    "name": "core/button",
                    "isValid": true,
                    "clientId": format!("e{}000000-0000-0000-0000-{:012}", template_index + 3, 101),
                    "attributes": { "text": button_label, "url": "{{PLAN_LINK}}" },
                    "innerBlocks": []
                }]
            }),
        );
        insert_email_template(
            conn,
            None,
            EmailTemplateNew {
                template_type: EmailTemplateType::CourseDesignerWeeklyDigest,
                language: Some(language.to_string()),
                content: Some(json!(blocks)),
                subject: Some(subject.to_string()),
            },
            Some(subject),
        )
        .await?;
    }
    Ok(())
}
