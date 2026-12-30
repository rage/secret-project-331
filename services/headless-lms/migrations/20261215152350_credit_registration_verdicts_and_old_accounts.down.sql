-- The enum values the up migration added cannot be dropped, so they stay.
DROP TABLE credit_registration_old_account_cases;
DROP TYPE credit_registration_same_person_confidence;
DROP VIEW credit_registration_standing_verdicts;
DROP TABLE credit_registration_verdicts;
DROP TYPE credit_registration_verdict_kind;
