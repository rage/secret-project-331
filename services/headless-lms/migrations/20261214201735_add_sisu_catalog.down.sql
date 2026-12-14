DELETE FROM credit_registration_phase_state
WHERE phase = 'sisu-catalog';
DELETE FROM credit_registration_admin_actions
WHERE target_kind::text = 'sisu_catalog_finding'
  OR action::text IN (
    'mark_sisu_finding_reported',
    'clear_sisu_finding_reported'
  );
DROP TABLE sisu_catalog_findings;
DROP TYPE sisu_catalog_check;
DROP TABLE sisu_api_calls;
DROP TYPE sisu_caller;
DROP TYPE sisu_endpoint;
DROP TABLE sisu_catalog_documents;
DROP TYPE sisu_document_kind;
DROP TABLE sisu_catalog_codes;
DROP TYPE sisu_catalog_check_outcome;
DROP TABLE sisu_tracked_realisations;
