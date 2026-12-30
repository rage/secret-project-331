"use client"

import { css } from "@emotion/css"
import React, { useEffect, useReducer, useState } from "react"
import { useForm } from "react-hook-form"
import { useTranslation } from "react-i18next"

import { adminLookIntoCreditRegistration } from "@/generated/api/sdk.generated"
import type {
  AdminAccountSearchResult,
  AdminLookIntoEmail,
  AdminLookIntoOutcome,
  AdminLookIntoResult,
  AdminSamePersonCheck,
  CreditRegistrationAttentionItem,
} from "@/generated/api/types.generated"
import { formatUserName } from "@/hooks/useUserDetails"
import type { DescriptionListItem, DialogAction } from "@/shared-module/components"
import {
  Button,
  DescriptionList,
  Dialog,
  ErrorNotice,
  FormSection,
  Infobox,
  Link,
  Notice,
  Radio,
  RadioGroup,
  Stepper,
  TextField,
  questionLegendCss,
  metaCss,
} from "@/shared-module/components"

import {
  BUTTON_DANGER,
  BUTTON_PRIMARY,
  BUTTON_SECONDARY,
  CREDIT_REGISTRATION_NS,
  DENSITY_COMPACT,
  LINK_QUIET,
  REASON_BESIDE,
  TONE,
  VALIDATE_ON_CHANGE,
} from "../constants"
import { EmailAddress } from "../EmailAddress"
import SisuLinks from "../sisu/SisuLinks"
import {
  EXTERNAL_REL,
  EXTERNAL_TARGET,
  sisuStudentSearchUrl,
  sisuStudentStaffUrl,
} from "../sisu/sisuUrls"
import { validateStudentNumber } from "../studentNumber"
import { controlCss, controlsCss, fieldActionCss, stepsCss } from "../styles"
import { useActionResult } from "../useActionResult"
import AccountPicker, { NONE_PICK } from "./AccountPicker"
import { resendOutcomeLabel } from "./adminCreditRegistrationCopy"
import { useInvalidateAttentionItems, useLinkingCandidates } from "./adminCreditRegistrationHooks"
import AttentionContextFacts, { useCourseSisuUrls } from "./AttentionContextFacts"
import { AUDIT_ACTION } from "./auditActions"
import EmailRecipientsTable from "./EmailRecipientsTable"
import EnrollmentListPicker from "./EnrollmentListPicker"
import { candidateFullName, candidateName } from "./linkingCandidate"
import LinkingEmailHistoryTable from "./LinkingEmailHistoryTable"
import {
  blockerLabel,
  confidenceLabel,
  likelyIgnoringMailKindLabel,
  lookIntoRefusalSentence,
  matchEvidenceSentence,
  matchLikelihoodLabel,
  samePersonReasonSentence,
  stepAnswerLabel,
} from "./lookIntoCopy"
import type { LookIntoAnswers, LookIntoFormFields, PersonAnswer, Step } from "./lookIntoFlow"
import {
  accountAnswer,
  actionBlocker,
  canPreview,
  chosenSummaryKind,
  likelyIgnoringCandidate,
  isTypedChoice,
  NOBODY,
  isBlockedByOtherCompletion,
  isCancelKind,
  lookIntoOutcome,
  nextBlocker,
  nextStep,
  offeredSummaryKind,
  previousStep,
  settledAccount,
  settledStudentNumber,
  isSkippedForNoteOnly,
  STEP,
  stepAnswer,
  TYPED_NUMBER_FIELD,
  stepStates,
} from "./lookIntoFlow"
import { useLookIntoAccountSearch, useLookIntoPreview, useSamePersonCheck } from "./lookIntoHooks"
import { fieldWithActionsCss, lookIntoProseCss, lookIntoStepCss } from "./lookIntoStyles"
import PickFromEnrollmentsButton from "./PickFromEnrollmentsButton"
import { ReasonField } from "./ReasonConfirmDialog"
import SamePersonCheck from "./SamePersonCheck"
import { withdrawalReasonSentence, withdrawalToCancel } from "./subjectWithdrawal"
import { VerdictMessageFields, WrongCourseField } from "./VerdictMessageFields"

const introCss = css`
  display: grid;
  gap: var(--space-5);
  padding-bottom: var(--space-5);
`

const dialogWidthCss = css`
  --dialog-width-cap: 1440px;
`

const howToItemCss = css`
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-1) var(--space-3);
  align-items: baseline;
`

const DEFAULT_FIELDS: LookIntoFormFields = {
  typedNumber: "",
  enrollment: "",
  searchQuery: "",
  isJudgedSamePerson: false,
  linkingAction: "send_linking_email",
  emailStudent: true,
  message: "",
  wrongCourse: "",
  reason: "",
}

interface FlowState {
  step: Step
  person: PersonAnswer | null
  /** The typed number "Check in Sisu" last ran for. */
  checkedNumber: string | null
  /** The search step 3 last ran, and the term it was seeded with on the way in. */
  searchedQuery: string
  searchSeed: string
  /** The picked account's user id, `NONE_PICK`, or `null`. */
  accountPick: string | null
  /** See `LookIntoAnswers.noteOnlyFrom`. */
  noteOnlyFrom: Step | null
}

type FlowEvent =
  | { type: "go"; step: Step }
  | { type: "noteOnly" }
  | { type: "pickPerson"; person: PersonAnswer }
  | { type: "checkNumber"; number: string }
  | { type: "search"; query: string; seed?: string }
  | { type: "pickAccount"; pick: string }
  | { type: "clearAccountPick" }
  | { type: "reset"; state: FlowState }
  | { type: "withdrawalChanged"; isSubjectWithdrawn: boolean }

const INITIAL_FLOW: FlowState = {
  step: STEP.findPerson,
  person: null,
  checkedNumber: null,
  searchedQuery: "",
  searchSeed: "",
  accountPick: null,
  noteOnlyFrom: null,
}

/** A row whose completion is withdrawn has nothing to find out: it opens on cancelling. */
const initialFlow = (isSubjectWithdrawn: boolean): FlowState =>
  isSubjectWithdrawn ? { ...INITIAL_FLOW, step: STEP.summary } : INITIAL_FLOW

const flowReducer = (state: FlowState, event: FlowEvent): FlowState => {
  switch (event.type) {
    case "go":
      return { ...state, step: event.step, noteOnlyFrom: null }
    case "noteOnly":
      return { ...state, step: STEP.summary, noteOnlyFrom: state.step }
    case "pickPerson":
      return { ...state, person: event.person, accountPick: null }
    case "checkNumber":
      return { ...state, checkedNumber: event.number }
    case "search":
      return {
        ...state,
        searchedQuery: event.query,
        searchSeed: event.seed ?? state.searchSeed,
        accountPick: null,
      }
    case "pickAccount":
      return { ...state, accountPick: event.pick }
    case "clearAccountPick":
      return { ...state, accountPick: null }
    case "reset":
      return event.state
    case "withdrawalChanged": {
      const restarted = initialFlow(event.isSubjectWithdrawn)
      if (state.noteOnlyFrom === null) {
        return restarted
      }
      // A withdrawn row has no earlier steps for Back to return to.
      const noteOnlyFrom = event.isSubjectWithdrawn
        ? STEP.summary
        : state.noteOnlyFrom === STEP.summary
          ? STEP.findPerson
          : state.noteOnlyFrom
      return { ...restarted, step: STEP.summary, noteOnlyFrom }
    }
  }
}

const isPickableAccount = (result: AdminAccountSearchResult) => !result.account.is_this_account

/** A Sisu person's name and number, as the summary and the typed lookup name them. */
const personLine = (name: string, studentNumber: string) =>
  name ? `${name}, ${studentNumber}` : studentNumber

/** Another account holding the number, named by its address. */
const HolderAccount: React.FC<{ email: string }> = ({ email }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  return (
    <>
      {t("credit-registration-look-into-another-account")} <EmailAddress address={email} />
    </>
  )
}

/** What a typed number turned out to be: the Sisu person and the account holding it, if any. */
const TypedNumberResult: React.FC<{ check: AdminSamePersonCheck }> = ({ check }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const person = check.sisu_person
  const name = person ? candidateFullName(person) : ""
  const holder = check.holder?.account
  return (
    <DescriptionList
      items={[
        {
          label: t("credit-registration-look-into-in-sisu"),
          value: person
            ? personLine(name, check.student_number)
            : check.study_registry_unavailable
              ? t("credit-registration-admin-linking-candidates-unavailable")
              : t("credit-registration-look-into-not-in-sisu"),
          aside: person ? (
            <SisuLinks
              staffUrl={sisuStudentStaffUrl(person.sisu_person_id)}
              subject={name || check.student_number}
            />
          ) : undefined,
        },
        {
          label: t("credit-registration-look-into-linked-to"),
          value: holder ? (
            holder.is_this_account ? (
              t("credit-registration-look-into-linked-to-this-account")
            ) : (
              <HolderAccount email={holder.email} />
            )
          ) : (
            t("credit-registration-look-into-no-account")
          ),
        },
      ]}
    />
  )
}

interface Props {
  item: CreditRegistrationAttentionItem
  isOpen: boolean
  onClose: () => void
  /** Called after the action succeeds, with a line naming what was done. */
  onDone: (message: string) => void
}

/**
 * Walks an admin through a row stuck on a student number or an "I have enrolled" press: find the
 * person on the enrollment list, check Sisu when they aren't there, look for another account holding
 * their number, and end on the one fitting action. Nothing is saved until then. A row whose
 * completion is withdrawn skips the steps and goes straight to cancelling it.
 */
const LookIntoDialog: React.FC<Props> = ({ item, isOpen, onClose, onDone }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const registrationId = item.credit_registration_id
  const courseCode = item.uh_course_code ?? ""
  const studentName = formatUserName(item)
  const urls = useCourseSisuUrls(item)
  const invalidate = useInvalidateAttentionItems({ registrationId })

  const withdrawal = withdrawalToCancel(item)
  const isSubjectWithdrawn = withdrawal !== null
  const [flow, dispatch] = useReducer(flowReducer, isSubjectWithdrawn, initialFlow)
  const [submitRefusal, setSubmitRefusal] = useState<AdminLookIntoResult["refusal"]>(null)
  const { control, watch, setValue, getValues, reset, trigger } = useForm<LookIntoFormFields>({
    defaultValues: DEFAULT_FIELDS,
    mode: VALIDATE_ON_CHANGE,
  })
  const fields = watch()
  const enrollment = fields.enrollment

  // A poll can withdraw the completion, or bring it back, while the dialog is open.
  useEffect(() => {
    dispatch({ type: "withdrawalChanged", isSubjectWithdrawn })
    setSubmitRefusal(null)
  }, [isSubjectWithdrawn])

  // A pick made under another step 2 answer was judged for a path the admin has left.
  useEffect(() => {
    dispatch({ type: "clearAccountPick" })
    setValue("isJudgedSamePerson", false)
  }, [enrollment, setValue])

  // A withdrawn row skips the enrollment list, which a row without a course code does not have.
  const candidatesQuery = useLinkingCandidates(registrationId, isOpen && !isSubjectWithdrawn)
  const candidates = candidatesQuery.data?.candidates ?? []
  const typedLookupQuery = useSamePersonCheck(
    registrationId,
    flow.checkedNumber === null ? null : { student_number: flow.checkedNumber, is_typed: true },
  )
  const searchQuery = useLookIntoAccountSearch(registrationId, flow.searchedQuery)
  const accounts = (searchQuery.data?.results ?? []).filter((result) => isPickableAccount(result))
  const pickedAccount =
    flow.accountPick !== null && flow.accountPick !== NONE_PICK
      ? accounts.find((result) => result.account.user_id === flow.accountPick)
      : undefined
  const typedNumber = fields.typedNumber.trim()
  const pickedNumber = pickedAccount?.student_number ?? null
  const accountCheckQuery = useSamePersonCheck(
    registrationId,
    pickedNumber === null
      ? null
      : {
          student_number: pickedNumber,
          is_typed: isTypedChoice(flow, pickedNumber, typedNumber),
        },
  )

  const account = accountAnswer(
    flow.accountPick === NONE_PICK,
    pickedAccount,
    accountCheckQuery.data ?? null,
  )
  const answers: LookIntoAnswers = {
    person: flow.person,
    typedNumber: flow.person === NOBODY ? typedNumber : "",
    typedLookup: typedLookupQuery.data ?? null,
    enrollment: fields.enrollment === "" ? null : fields.enrollment,
    account,
    isJudgedSamePerson: fields.isJudgedSamePerson,
    isSubjectWithdrawn,
    noteOnlyFrom: flow.noteOnlyFrom,
  }

  const likelyCandidate = likelyIgnoringCandidate(answers)
  const maxLinkingEmails = candidatesQuery.data?.max_mails_per_person_and_course ?? 0
  const isSendUnavailable = likelyCandidate !== null && !likelyCandidate.can_send_linking_email

  // The linking email is no option once the course's limit is reached.
  useEffect(() => {
    if (isSendUnavailable) {
      setValue("linkingAction", "likely_ignoring_linking_emails")
    }
  }, [isSendUnavailable, setValue])

  const kind = chosenSummaryKind(answers, fields)
  const isOnSummary = flow.step === STEP.summary
  const previewOutcome =
    isOnSummary && canPreview(kind, fields) ? lookIntoOutcome(answers, fields, kind) : null
  const previewQuery = useLookIntoPreview(registrationId, previewOutcome)
  const refusal = previewQuery.data?.refusal ?? submitRefusal ?? null
  const effectiveKind = offeredSummaryKind(kind, refusal !== null)

  const { mutation } = useActionResult(
    (outcome: AdminLookIntoOutcome) =>
      adminLookIntoCreditRegistration({
        path: { credit_registration_id: registrationId },
        body: { outcome },
      }),
    (result, outcome) => {
      if (result.refusal) {
        setSubmitRefusal(result.refusal)
        return
      }
      onDone(doneMessage(outcome, result))
      close()
      void invalidate()
    },
  )

  const doneMessage = (outcome: AdminLookIntoOutcome, result: AdminLookIntoResult): string => {
    switch (outcome.kind) {
      case "send_linking_email":
        return result.linking_email
          ? resendOutcomeLabel(t, result.linking_email.outcome)
          : t("credit-registration-look-into-done-linking-email")
      case "likely_ignoring_linking_emails":
        return t("credit-registration-look-into-done-likely-ignoring", {
          count: result.emails.length,
        })
      case "old_account_instructions":
        return t("credit-registration-look-into-done-instructions", {
          count: result.emails.length,
        })
      case "not_enrolled":
        return t("credit-registration-look-into-done-not-enrolled")
      case "wrong_course":
        return t("credit-registration-look-into-done-wrong-course")
      case "handled_another_way":
        return t("credit-registration-look-into-done-handled-another-way")
      case "cancel":
        return t("credit-registration-look-into-done-cancel")
      case "note":
        return t("credit-registration-look-into-done-note")
    }
  }

  const close = () => {
    onClose()
    dispatch({ type: "reset", state: initialFlow(isSubjectWithdrawn) })
    reset(DEFAULT_FIELDS)
    setSubmitRefusal(null)
  }

  /** What step 3's search starts from: the number in question, else the student's name. */
  const searchSeed = (): string => {
    if (flow.person?.kind === "candidate") {
      return flow.person.candidate.student_number
    }
    return typedNumber || studentName
  }

  const goNext = () => {
    const next = nextStep(answers, flow.step)
    if (next === STEP.checkAccount) {
      const seed = searchSeed()
      if (seed !== flow.searchSeed) {
        setValue("searchQuery", seed)
        setValue("isJudgedSamePerson", false)
        dispatch({ type: "search", query: seed, seed })
      }
    }
    setSubmitRefusal(null)
    dispatch({ type: "go", step: next })
  }

  const goNoteOnly = () => {
    setSubmitRefusal(null)
    dispatch({ type: "noteOnly" })
  }

  const goBack = () => {
    setSubmitRefusal(null)
    dispatch({ type: "go", step: previousStep(answers, flow.step) })
  }

  const checkTypedNumber = async () => {
    if (typedNumber !== "" && (await trigger(TYPED_NUMBER_FIELD))) {
      dispatch({ type: "checkNumber", number: typedNumber })
    }
  }

  const fillTypedNumber = (studentNumber: string) => {
    setValue("typedNumber", studentNumber, { shouldValidate: true })
    dispatch({ type: "checkNumber", number: studentNumber })
  }

  const runSearch = (query: string) => {
    setValue("isJudgedSamePerson", false)
    dispatch({ type: "search", query: query.trim() })
  }

  const submit = () => {
    setSubmitRefusal(null)
    mutation.mutate(lookIntoOutcome(answers, fields, effectiveKind))
  }

  const typedNumberControls = (
    <div className={lookIntoProseCss}>
      <div className={controlsCss}>
        <div className={controlCss}>
          <TextField
            name="typedNumber"
            control={control}
            label={t("credit-registration-look-into-student-number-optional")}
            description={t("credit-registration-look-into-student-number-description")}
            inputMode="numeric"
            rules={{ validate: validateStudentNumber(t) }}
          />
        </div>
        <span className={fieldWithActionsCss}>
          <Button
            variant={BUTTON_SECONDARY}
            size="medium"
            className={fieldActionCss}
            isLoading={typedLookupQuery.isFetching}
            onPress={() => void checkTypedNumber()}
          >
            {t("credit-registration-look-into-check-in-sisu")}
          </Button>
          <PickFromEnrollmentsButton
            courseOrTargetId={item.course_or_target_id}
            courseName={item.course_name}
            onPick={fillTypedNumber}
          />
        </span>
      </div>
      {typedLookupQuery.isError && (
        <ErrorNotice error={typedLookupQuery.error} density={DENSITY_COMPACT} />
      )}
      {answers.typedLookup && answers.typedLookup.student_number === typedNumber && (
        <TypedNumberResult check={answers.typedLookup} />
      )}
    </div>
  )

  const enrollmentsCaption = t("credit-registration-look-into-people-on-the-list", {
    code: courseCode,
  })
  const enrollmentsLink = <SisuLinks enrollmentsUrl={urls.enrollments} subject={courseCode} />

  const findPersonStep = (
    <FormSection
      title={enrollmentsCaption}
      aside={enrollmentsLink}
      description={
        candidates.some((candidate) => candidate.similarities.length > 0)
          ? t("credit-registration-look-into-people-description", { count: candidates.length })
          : undefined
      }
    >
      <div className={lookIntoStepCss}>
        {candidatesQuery.isPending && (
          <p className={metaCss}>{t("credit-registration-admin-linking-candidates-loading")}</p>
        )}
        {candidatesQuery.isError && (
          <ErrorNotice error={candidatesQuery.error} density={DENSITY_COMPACT} />
        )}
        {candidatesQuery.data?.study_registry_unavailable && (
          <Infobox tone={TONE.WARNING}>
            {t("credit-registration-admin-linking-candidates-unavailable")}
          </Infobox>
        )}
        {!candidatesQuery.isPending && (
          <EnrollmentListPicker
            candidates={candidates}
            value={flow.person}
            onChange={(person) => dispatch({ type: "pickPerson", person })}
            caption={enrollmentsCaption}
            nobodyContent={typedNumberControls}
          />
        )}
      </div>
    </FormSection>
  )

  const checkEnrollmentStep = (
    <>
      <FormSection title={t("credit-registration-look-into-check-enrollment-title")}>
        <ol className={stepsCss}>
          <li>
            <span className={howToItemCss}>
              <span>{t("credit-registration-look-into-how-to-enrollments")}</span>
              {enrollmentsLink}
            </span>
          </li>
          <li>
            <span className={howToItemCss}>
              <span>{t("credit-registration-look-into-how-to-search")}</span>
              <Link
                href={sisuStudentSearchUrl()}
                target={EXTERNAL_TARGET}
                rel={EXTERNAL_REL}
                appearance={LINK_QUIET}
              >
                {t("credit-registration-look-into-student-search")}
              </Link>
            </span>
          </li>
        </ol>
      </FormSection>
      <FormSection>
        <RadioGroup<LookIntoFormFields>
          name="enrollment"
          control={control}
          label={
            <span className={questionLegendCss}>
              {t("credit-registration-look-into-enrollment-question")}
            </span>
          }
        >
          <Radio
            value="enrolled"
            label={t("credit-registration-look-into-option-enrolled")}
            description={t("credit-registration-look-into-option-enrolled-description")}
            nestedContent={typedNumberControls}
            nestedContentVariant="indent"
          />
          <Radio
            value="not_enrolled"
            label={t("credit-registration-look-into-option-not-enrolled")}
            description={t("credit-registration-look-into-option-not-enrolled-description")}
          />
          <Radio
            value="wrong_course"
            label={t("credit-registration-look-into-option-wrong-course")}
            description={t("credit-registration-look-into-option-wrong-course-description")}
          />
          <Radio
            value="handled_another_way"
            label={t("credit-registration-look-into-option-handled-another-way")}
            description={t("credit-registration-look-into-option-handled-another-way-description")}
          />
          <Radio
            value="unsure"
            label={t("credit-registration-look-into-option-unsure")}
            description={t("credit-registration-look-into-option-unsure-description")}
          />
        </RadioGroup>
      </FormSection>
    </>
  )

  const resultsTitle = t("credit-registration-look-into-accounts-for", {
    query: searchQuery.data?.query ?? flow.searchedQuery,
  })
  const checkAccountStep = (
    <>
      <FormSection title={t("credit-registration-look-into-find-another-account")}>
        <form
          className={controlsCss}
          onSubmit={(event) => {
            event.preventDefault()
            runSearch(getValues("searchQuery"))
          }}
        >
          <div className={controlCss}>
            <TextField
              name="searchQuery"
              control={control}
              label={t("credit-registration-look-into-search-label")}
            />
          </div>
          <span className={fieldWithActionsCss}>
            <Button
              type="submit"
              variant={BUTTON_SECONDARY}
              size="medium"
              className={fieldActionCss}
              isLoading={searchQuery.isFetching}
            >
              {t("credit-registration-look-into-search")}
            </Button>
            <PickFromEnrollmentsButton
              courseOrTargetId={item.course_or_target_id}
              courseName={item.course_name}
              onPick={(studentNumber) => {
                setValue("searchQuery", studentNumber)
                runSearch(studentNumber)
              }}
            />
          </span>
        </form>
      </FormSection>
      {flow.searchedQuery !== "" && (
        <FormSection
          title={resultsTitle}
          description={
            searchQuery.data
              ? t("credit-registration-look-into-accounts-description", {
                  count: accounts.length,
                })
              : undefined
          }
        >
          {searchQuery.isError && (
            <ErrorNotice error={searchQuery.error} density={DENSITY_COMPACT} />
          )}
          <AccountPicker
            accounts={accounts}
            value={flow.accountPick}
            caption={resultsTitle}
            onPick={(result) => {
              setValue("isJudgedSamePerson", false)
              dispatch({ type: "pickAccount", pick: result.account.user_id })
            }}
            onPickNone={() => dispatch({ type: "pickAccount", pick: NONE_PICK })}
            renderDetail={() =>
              accountCheckQuery.data ? (
                <SamePersonCheck
                  check={accountCheckQuery.data}
                  courseCode={courseCode}
                  control={control}
                />
              ) : accountCheckQuery.isError ? (
                <ErrorNotice error={accountCheckQuery.error} density={DENSITY_COMPACT} />
              ) : (
                <p className={metaCss}>{t("credit-registration-look-into-checking")}</p>
              )
            }
            noneDescription={
              flow.person?.kind === "candidate"
                ? t("credit-registration-look-into-none-then-linking-email")
                : t("credit-registration-look-into-none-then-note")
            }
          />
        </FormSection>
      )}
    </>
  )

  const summaryFacts = (): DescriptionListItem[] => {
    const facts: DescriptionListItem[] = []
    const person = flow.person
    const settled = settledAccount(answers)
    const sisuPerson =
      settled?.kind === "account"
        ? (settled.check?.sisu_person ?? null)
        : (answers.typedLookup?.sisu_person ?? null)
    const studentNumber = settledStudentNumber(answers)
    const found = (() => {
      if (person?.kind === "candidate") {
        const name = candidateName(t, person.candidate)
        return {
          name,
          studentNumber: person.candidate.student_number,
          sisuPersonId: person.candidate.sisu_person_id,
          subject: name,
        }
      }
      if (sisuPerson && studentNumber && kind !== "note") {
        const name = candidateFullName(sisuPerson)
        return {
          name,
          studentNumber,
          sisuPersonId: sisuPerson.sisu_person_id,
          subject: name || studentNumber,
        }
      }
      return null
    })()
    facts.push(
      found
        ? {
            label: t("credit-registration-look-into-person"),
            value: personLine(found.name, found.studentNumber),
            aside: (
              <SisuLinks
                staffUrl={sisuStudentStaffUrl(found.sisuPersonId)}
                subject={found.subject}
              />
            ),
          }
        : {
            label: t("credit-registration-look-into-person"),
            value: t("credit-registration-look-into-not-on-the-list", { code: courseCode }),
          },
      {
        label: t("credit-registration-look-into-enrollment"),
        value:
          person?.kind === "candidate"
            ? t("credit-registration-look-into-on-the-list-of", { code: courseCode })
            : enrollmentFact(),
      },
    )
    if (kind === "send_linking_email" || kind === "likely_ignoring_linking_emails") {
      const sisuEmail =
        person?.kind === "candidate"
          ? person.candidate.email
          : (sisuPerson?.primary_email ?? sisuPerson?.secondary_email)
      if (sisuEmail) {
        facts.push({
          label: t("credit-registration-look-into-email-in-sisu"),
          value: <EmailAddress address={sisuEmail} />,
        })
      }
      facts.push({
        label: t("credit-registration-look-into-number-linked-to"),
        value: t("credit-registration-look-into-no-account"),
      })
      if (likelyCandidate) {
        const confidence = likelyCandidate.match_confidence
        if (confidence) {
          facts.push({
            label: t("credit-registration-look-into-same-person"),
            value: matchLikelihoodLabel(t, confidence),
            secondary: matchEvidenceSentence(t, confidence),
          })
        }
        facts.push({
          label: t("credit-registration-look-into-linking-emails-so-far"),
          value: t("credit-registration-look-into-linking-emails-so-far-value", {
            count: likelyCandidate.linking_emails_for_course,
            max: maxLinkingEmails,
          }),
        })
      }
    }
    if (settled?.kind === "account" && settled.check) {
      const check = settled.check
      const holder = check.holder?.account
      if (holder) {
        facts.push({
          label: t("credit-registration-look-into-number-linked-to"),
          value: <HolderAccount email={holder.email} />,
        })
      }
      if (check.confidence) {
        facts.push({
          label: t("credit-registration-look-into-same-person"),
          value: confidenceLabel(t, check.confidence),
          secondary: check.reason ? samePersonReasonSentence(t, check.reason) : undefined,
        })
      }
      if (isBlockedByOtherCompletion(answers)) {
        facts.push({
          label: t("credit-registration-look-into-send-instructions"),
          value: t("credit-registration-look-into-not-offered", { code: courseCode }),
        })
      }
    }
    if (settled?.kind === "none") {
      facts.push({
        label: t("credit-registration-look-into-other-account"),
        value: t("credit-registration-look-into-answer-none-found"),
      })
    }
    if (kind === "handled_another_way") {
      facts.push(
        {
          label: t("credit-registration-look-into-student-sees"),
          value: t("credit-registration-look-into-handled-another-way-line"),
        },
        {
          label: t("label-email"),
          value: t("credit-registration-look-into-none"),
        },
      )
    }
    return facts
  }

  const enrollmentFact = (): string => {
    switch (answers.enrollment) {
      case "enrolled":
        return t("credit-registration-look-into-fact-enrolled")
      case "not_enrolled":
        return t("credit-registration-look-into-fact-not-enrolled")
      case "wrong_course":
        return t("credit-registration-look-into-fact-wrong-course")
      case "handled_another_way":
        return t("credit-registration-look-into-fact-handled-another-way")
      case "unsure":
      case null:
        return t("credit-registration-look-into-answer-unsure")
    }
  }

  const previewEmails =
    previewQuery.data && !previewQuery.data.refusal ? previewQuery.data.emails : null
  const linkingAddresses = [
    ...new Set(
      (previewEmails ?? [])
        .filter((email) => email.kind === "linking_email" || email.kind === "likely_ignoring_link")
        .map((email) => email.to),
    ),
  ]
  const mailKind = previewQuery.data?.likely_ignoring_mail_kind
  const likelyIgnoringTable = (emails: readonly AdminLookIntoEmail[]) => (
    <EmailRecipientsTable
      emails={emails}
      note={t("credit-registration-look-into-likely-ignoring-note")}
      kindNote={() => (mailKind ? likelyIgnoringMailKindLabel(t, mailKind) : null)}
    />
  )
  const linkingActionChoice = likelyCandidate && (
    <RadioGroup<LookIntoFormFields>
      name="linkingAction"
      control={control}
      label={
        <span className={questionLegendCss}>
          {t("credit-registration-look-into-action-question")}
        </span>
      }
    >
      <Radio
        value="send_linking_email"
        isDisabled={isSendUnavailable}
        label={t("credit-registration-look-into-option-send-linking-email")}
        description={
          isSendUnavailable
            ? t("credit-registration-look-into-option-send-linking-email-unavailable", {
                count: likelyCandidate.linking_emails_for_course,
                max: maxLinkingEmails,
              })
            : t("credit-registration-look-into-option-send-linking-email-description")
        }
      />
      <Radio
        value="likely_ignoring_linking_emails"
        label={t("credit-registration-look-into-option-likely-ignoring")}
        description={t("credit-registration-look-into-option-likely-ignoring-description")}
      />
    </RadioGroup>
  )
  const recipients = (note?: React.ReactNode) =>
    previewEmails ? (
      <>
        <EmailRecipientsTable emails={previewEmails} note={note} />
        {linkingAddresses.map((address) => (
          <LinkingEmailHistoryTable key={address} of={{ address }} />
        ))}
      </>
    ) : previewQuery.isFetching ? (
      <p className={metaCss}>{t("credit-registration-look-into-checking")}</p>
    ) : previewQuery.isError ? (
      <ErrorNotice error={previewQuery.error} density={DENSITY_COMPACT} />
    ) : null

  const summaryAction = () => {
    switch (effectiveKind) {
      case "send_linking_email":
        return (
          <div className={lookIntoStepCss}>
            {linkingActionChoice}
            {recipients(t("credit-registration-look-into-linking-email-note"))}
          </div>
        )
      case "likely_ignoring_linking_emails":
        return (
          <div className={lookIntoStepCss}>
            {linkingActionChoice}
            {previewQuery.data?.shares_live_link ? (
              <p className={metaCss}>
                {t("credit-registration-look-into-likely-ignoring-shares-link")}
              </p>
            ) : previewEmails ? (
              <>
                {likelyIgnoringTable(previewEmails)}
                {linkingAddresses.map((address) => (
                  <LinkingEmailHistoryTable key={address} of={{ address }} />
                ))}
              </>
            ) : (
              recipients()
            )}
          </div>
        )
      case "old_account_instructions":
        return recipients()
      case "not_enrolled":
        return (
          <div className={lookIntoStepCss}>
            <div className={lookIntoProseCss}>
              <VerdictMessageFields control={control} />
            </div>
            {recipients()}
          </div>
        )
      case "wrong_course":
        return (
          <div className={lookIntoStepCss}>
            <div className={lookIntoProseCss}>
              <WrongCourseField control={control} />
              <VerdictMessageFields control={control} />
            </div>
            {recipients()}
          </div>
        )
      case "handled_another_way":
        return (
          <div className={lookIntoProseCss}>
            <ReasonField control={control} auditAction={AUDIT_ACTION.CANCEL_HANDLED_ANOTHER_WAY} />
          </div>
        )
      case "cancel":
        return (
          <div className={lookIntoProseCss}>
            <Notice
              tone={TONE.WARNING}
              title={
                withdrawal
                  ? withdrawalReasonSentence(t, withdrawal)
                  : t("credit-registration-look-into-registered-on-other-account", {
                      code: courseCode,
                    })
              }
            >
              <p>{t("credit-registration-look-into-cancel-body")}</p>
            </Notice>
            <ReasonField control={control} auditAction={AUDIT_ACTION.TRANSITION_ITEM} />
          </div>
        )
      case "note_only":
        return (
          <div className={lookIntoProseCss}>
            <ReasonField
              control={control}
              auditAction={AUDIT_ACTION.ADD_NOTE}
              description={t("credit-registration-look-into-note-description")}
            />
          </div>
        )
      case "note":
        return (
          <div className={lookIntoProseCss}>
            {refusal && (
              <Notice tone={TONE.WARNING} title={lookIntoRefusalSentence(t, refusal, courseCode)}>
                <p>{t("credit-registration-look-into-refusal-then-note")}</p>
              </Notice>
            )}
            <ReasonField
              control={control}
              auditAction={AUDIT_ACTION.ADD_NOTE}
              description={t("credit-registration-look-into-note-description")}
            />
          </div>
        )
    }
  }

  const summaryStep = (
    <>
      {effectiveKind !== "note_only" && !isSubjectWithdrawn && (
        <FormSection title={t("credit-registration-look-into-what-was-found")}>
          <DescriptionList items={summaryFacts()} />
        </FormSection>
      )}
      <FormSection title={t("credit-registration-look-into-action")}>
        <div className={lookIntoStepCss}>
          {mutation.isError && <ErrorNotice error={mutation.error} density={DENSITY_COMPACT} />}
          {summaryAction()}
        </div>
      </FormSection>
    </>
  )

  const actionLabel = (): string => {
    if (isCancelKind(effectiveKind)) {
      return t("credit-registration-look-into-cancel-registration")
    }
    switch (effectiveKind) {
      case "send_linking_email":
        return t("button-text-send-linking-email")
      case "likely_ignoring_linking_emails":
        return t("credit-registration-look-into-option-likely-ignoring")
      case "old_account_instructions":
        return t("credit-registration-look-into-send-instructions")
      case "not_enrolled":
        return t("credit-registration-look-into-mark-not-enrolled")
      case "wrong_course":
        return t("credit-registration-look-into-mark-wrong-course")
      case "note":
      case "note_only":
        return t("credit-registration-look-into-save-note")
    }
  }

  const blocker = isOnSummary
    ? actionBlocker(effectiveKind, fields)
    : nextBlocker(answers, flow.step)
  const primary: DialogAction = isOnSummary
    ? {
        label: actionLabel(),
        variant: isCancelKind(effectiveKind) ? BUTTON_DANGER : BUTTON_PRIMARY,
        isLoading: mutation.isPending,
        disabledReason: blocker ? blockerLabel(t, blocker) : undefined,
        disabledReasonDisplay: REASON_BESIDE,
        onPress: submit,
      }
    : {
        label: t("credit-registration-look-into-next"),
        variant: BUTTON_PRIMARY,
        disabledReason: blocker ? blockerLabel(t, blocker) : undefined,
        disabledReasonDisplay: REASON_BESIDE,
        onPress: goNext,
      }
  // A withdrawn row has no steps behind it: Back only returns from a note to the cancel.
  const isFirstStep = isSubjectWithdrawn
    ? flow.noteOnlyFrom === null
    : flow.step === STEP.findPerson
  const actions: readonly [DialogAction, ...DialogAction[]] = isFirstStep
    ? [primary]
    : [
        {
          label: t("credit-registration-look-into-back"),
          variant: BUTTON_SECONDARY,
          disabled: mutation.isPending,
          onPress: goBack,
        },
        primary,
      ]

  const stepLabels: Record<Step, string> = {
    [STEP.findPerson]: t("credit-registration-look-into-step-find-person"),
    [STEP.checkEnrollment]: t("credit-registration-look-into-step-check-enrollment"),
    [STEP.checkAccount]: t("credit-registration-look-into-step-check-account"),
    [STEP.summary]: t("credit-registration-look-into-step-summary"),
  }
  const steps = stepStates(answers, flow.step).map(({ step, state }) => {
    const answer = stepAnswer(answers, step)
    return {
      label: stepLabels[step],
      state,
      answer:
        state === "skipped"
          ? isSkippedForNoteOnly(answers, step)
            ? t("credit-registration-look-into-answer-skipped")
            : t("credit-registration-look-into-answer-not-needed")
          : answer
            ? stepAnswerLabel(t, answer)
            : undefined,
    }
  })

  return (
    <Dialog
      open={isOpen}
      onClose={close}
      size="wide"
      placement="top"
      className={dialogWidthCss}
      title={t("credit-registration-look-into-title", { name: studentName || item.email })}
      footerStart={
        !(isOnSummary && (effectiveKind === "note" || effectiveKind === "note_only")) && (
          <Button
            variant={BUTTON_SECONDARY}
            size="medium"
            disabled={mutation.isPending}
            onPress={goNoteOnly}
          >
            {t("credit-registration-look-into-note-only")}
          </Button>
        )
      }
      actions={actions}
    >
      <div className={introCss}>
        <AttentionContextFacts item={item} urls={urls} />
        {!isSubjectWithdrawn && (
          <Stepper
            aria-label={t("credit-registration-look-into-steps")}
            currentStep={flow.step}
            steps={steps}
          />
        )}
      </div>
      {flow.step === STEP.findPerson && findPersonStep}
      {flow.step === STEP.checkEnrollment && checkEnrollmentStep}
      {flow.step === STEP.checkAccount && checkAccountStep}
      {flow.step === STEP.summary && summaryStep}
    </Dialog>
  )
}

export default LookIntoDialog
