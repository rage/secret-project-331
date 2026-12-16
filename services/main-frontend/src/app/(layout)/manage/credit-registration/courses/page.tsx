"use client"

import { css, cx } from "@emotion/css"
import { useSearchParams } from "next/navigation"
import React, { useId, useState } from "react"
import { useForm } from "react-hook-form"
import { useTranslation } from "react-i18next"

import AbsentValue from "@/components/credit-registration/AbsentValue"
import AdminCourseModulePauseButton from "@/components/credit-registration/admin/AdminCourseModulePauseButton"
import { useCreditRegistrationCourseStats } from "@/components/credit-registration/admin/adminCreditRegistrationHooks"
import type {
  ConfigFailureReason,
  CourseModuleStatus,
} from "@/components/credit-registration/admin/courseModuleStatus"
import {
  backfillGap,
  configFailureReason,
  configFailureReasonLabel,
  configFailureReasonOrOther,
  courseModuleStatus,
  courseModuleStatusIcon,
  courseModuleStatusLabel,
  courseModuleStatusTone,
  dominantConfigFailureReason,
  failureRatePercent,
  HIGH_FAILURE_RATE_PERCENT,
} from "@/components/credit-registration/admin/courseModuleStatus"
import ExternalCreditTargetActions from "@/components/credit-registration/admin/ExternalCreditTargetActions"
import ExternalCreditTargetDialog from "@/components/credit-registration/admin/ExternalCreditTargetDialog"
import { moduleSubtitleParts } from "@/components/credit-registration/admin/moduleSubtitle"
import { registrationsListHref } from "@/components/credit-registration/admin/registrationsListUrl"
import {
  FAILED_STEPS,
  FINISHED_STEPS,
  TIMELINE_STEPS,
} from "@/components/credit-registration/admin/timelineSteps"
import WhereRegistrationsStandList from "@/components/credit-registration/admin/WhereRegistrationsStandList"
import { COLUMN_ID } from "@/components/credit-registration/columnIds"
import type { CreditRegistrationTFunction } from "@/components/credit-registration/constants"
import {
  ALIGN_END,
  BUTTON_SECONDARY,
  CREDIT_REGISTRATION_NS,
  LINK_INHERIT,
  LINK_QUIET,
  QUIET_REFRESH,
  TABLE_STACK,
  TONE,
} from "@/components/credit-registration/constants"
import InlineParts from "@/components/credit-registration/InlineParts"
import CourseSisuProblems from "@/components/credit-registration/sisu/CourseSisuProblems"
import { sisuSetupState } from "@/components/credit-registration/sisu/sisuCopy"
import SisuSetupStatus from "@/components/credit-registration/sisu/SisuSetupStatus"
import {
  courseSisuSetupHref,
  SISU_PROBLEMS_PARAM,
  SISU_PROBLEMS_PARAM_VALUE,
} from "@/components/credit-registration/sisu/sisuUrls"
import {
  breakAnywhereCss,
  codeValueCss,
  controlCss,
  controlsCss,
  noteCss,
  rowCss,
  sectionCardsCss,
  sectionCss,
  stackedCellCss,
  statusTriggerCss,
  subheadingCss,
  subsectionCss,
} from "@/components/credit-registration/styles"
import { ZonedTimestamp } from "@/components/credit-registration/ZonedTimestamp"
import type { CreditRegistrationCourseStats, TimelineStep } from "@/generated/api/types.generated"
import { creditRegistrationCourseRoute } from "@/shared-module/common/utils/routes"
import {
  Badge,
  Button,
  Checkbox,
  Dialog,
  FilterChip,
  Infobox,
  Link,
  MeterInline,
  QueryResult,
  SectionCard,
  Select,
  StatTile,
  StatTileList,
  Table,
} from "@/shared-module/components"
import { formatPercent } from "@/utils/percent"

/** Steps still on their way: neither finished nor counted under Failed. */
const IN_PROGRESS_STEPS: readonly TimelineStep[] = TIMELINE_STEPS.filter(
  (step) => !FINISHED_STEPS.has(step) && !FAILED_STEPS.includes(step),
)

const inProgressCount = (module: CreditRegistrationCourseStats): number =>
  module.where_registrations_stand
    .filter((row) => IN_PROGRESS_STEPS.includes(row.step))
    .reduce((sum, row) => sum + row.count, 0)

const heldForCourseSetupCount = (module: CreditRegistrationCourseStats): number =>
  module.where_registrations_stand
    .filter((row) => row.step === "held_for_course_code")
    .reduce((sum, row) => sum + row.count, 0)
const UNCHECKED: CourseModuleStatus = "unchecked"

const SORT_NAME = "name"
const SORT_FAILURES = "failures"
const SORT_BACKFILL = "backfill"

/** How many modules the same structured check has to fail before it earns its own banner. */
const MANY_MODULES_THRESHOLD = 3

type CourseComparator = (
  a: CreditRegistrationCourseStats,
  b: CreditRegistrationCourseStats,
) => number

const byCourseName: CourseComparator = (a, b) => a.course_name.localeCompare(b.course_name)

type CourseSortKey = typeof SORT_NAME | typeof SORT_FAILURES | typeof SORT_BACKFILL

const SORT_COMPARATORS = {
  [SORT_NAME]: byCourseName,
  [SORT_FAILURES]: (a, b) => (failureRatePercent(b) ?? -1) - (failureRatePercent(a) ?? -1),
  [SORT_BACKFILL]: (a, b) => backfillGap(b) - backfillGap(a),
} satisfies Record<CourseSortKey, CourseComparator>

interface ViewFields {
  sort: CourseSortKey
  problemsOnly: boolean
  sisuProblemsOnly: boolean
}

/** Centers an inline checkbox against the taller floating-label select beside it in the toolbar. */
const checkboxAlignCss = css`
  align-self: center;
`

const STATUS_ICON_SIZE = 16

const statusMarkCss = css`
  display: inline-flex;
  align-items: center;
  gap: var(--space-2);
`

const statusIconCss = css`
  flex: none;
  color: var(--color-gray-700);
`

/** Crimson only for a status that needs fixing now; a warning or unchecked module keeps the row's
 *  own ink, matching Badge's own choice not to trust yellow as foreground colour. */
const statusIconDangerCss = css`
  color: var(--color-crimson-700);
`

/** The row's one status mark; "ok" is muted text with no glyph, as most rows are fine. */
const ModuleStatusMark: React.FC<{
  module: CreditRegistrationCourseStats
  isUncheckedSaidAbove: boolean
}> = ({ module, isUncheckedSaidAbove }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const status = courseModuleStatus(module)
  if (status === UNCHECKED && isUncheckedSaidAbove) {
    return module.paused_at === null ? <AbsentValue /> : null
  }
  const label = courseModuleStatusLabel(t, status)
  const StatusIcon = courseModuleStatusIcon(status)
  if (StatusIcon === null) {
    return <span className={noteCss}>{label}</span>
  }
  return (
    <span className={statusMarkCss}>
      <StatusIcon
        size={STATUS_ICON_SIZE}
        className={cx(
          statusIconCss,
          courseModuleStatusTone(status) === TONE.DANGER && statusIconDangerCss,
        )}
      />
      {label}
    </span>
  )
}

const CONFIG_FAILURE_BANNER_KEYS = {
  course_code: "credit-registration-admin-config-failure-banner-course-code",
  enrolment_link: "credit-registration-admin-config-failure-banner-enrolment-link",
} as const

/** Which of the configuration checks passed, in a dialog so the row stays one line high. */
const ConfigDetail: React.FC<{ module: CreditRegistrationCourseStats }> = ({ module }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const [open, setOpen] = useState(false)
  const checks: { label: string; value: boolean | null }[] = [
    {
      label: t("credit-registration-admin-check-course-code"),
      value: module.check.course_code_allowed ?? null,
    },
    {
      label: t("credit-registration-admin-check-ects"),
      value: module.ects_credits !== null,
    },
    {
      label: t("credit-registration-admin-check-enrolment-link"),
      value: Boolean(module.enrolment_link),
    },
  ]
  return (
    <>
      <button type="button" className={statusTriggerCss} onClick={() => setOpen(true)}>
        <span>{t("credit-registration-admin-which-checks")}</span>
      </button>
      <Dialog
        open={open}
        onClose={() => setOpen(false)}
        title={t("credit-registration-admin-column-configuration")}
      >
        <div className={sectionCss}>
          <div className={rowCss}>
            {checks.map((check) => (
              <Badge
                key={check.label}
                // Never checked is not checked and failed, so it stays neutral rather than red.
                tone={
                  check.value === null ? TONE.NEUTRAL : check.value ? TONE.SUCCESS : TONE.DANGER
                }
              >
                {check.value === null
                  ? `${check.label}: ${t("credit-registration-admin-check-not-checked")}`
                  : check.label}
              </Badge>
            ))}
          </div>
          {module.check.message && (
            <p className={cx(noteCss, codeValueCss)}>{module.check.message}</p>
          )}
          <p className={noteCss}>
            {module.config_checked_at === null ? (
              t("credit-registration-admin-never-config-checked")
            ) : (
              <>
                {t("credit-registration-admin-config-checked-at")}{" "}
                <ZonedTimestamp at={module.config_checked_at} />
              </>
            )}
          </p>
          <CourseSisuProblems module={module} />
        </div>
      </Dialog>
    </>
  )
}

/** Failed share of the module's finished rows, linking to the rows that stopped. Only the tone
 * marks a rate worth acting on. */
const FailureRateCell: React.FC<{ module: CreditRegistrationCourseStats }> = ({ module }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  if (module.failed_count === 0) {
    return 0
  }
  const rate = failureRatePercent(module)
  const terminal = module.success_count + module.failed_count
  const failedHref = registrationsListHref({
    courseModuleId: module.credit_unit_id,
    steps: FAILED_STEPS,
  })
  if (rate === null) {
    return (
      <Link href={failedHref} appearance={LINK_QUIET}>
        {t("credit-registration-admin-failure-count-value", {
          failed: module.failed_count,
          terminal,
        })}
      </Link>
    )
  }
  return (
    <MeterInline
      value={module.failed_count}
      maxValue={terminal}
      threshold={(terminal * HIGH_FAILURE_RATE_PERCENT) / 100}
      tone={rate > HIGH_FAILURE_RATE_PERCENT ? TONE.DANGER : TONE.NEUTRAL}
      label={t("credit-registration-admin-failure-rate-label", {
        failed: module.failed_count,
        terminal,
        percent: formatPercent(rate),
      })}
      valueText={
        <Link href={failedHref} appearance={LINK_QUIET}>
          {t("credit-registration-admin-failure-count-percent-value", {
            failed: module.failed_count,
            terminal,
            percent: formatPercent(rate),
          })}
        </Link>
      }
    />
  )
}

/** Eligible completions with no registration, the bar filling as more go missing. */
const BackfillCell: React.FC<{ module: CreditRegistrationCourseStats }> = ({ module }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const gap = backfillGap(module)
  if (gap <= 0) {
    return 0
  }
  const counts = { missing: gap, eligible: module.eligible_completion_count }
  return (
    <MeterInline
      value={gap}
      maxValue={module.eligible_completion_count}
      tone={TONE.WARNING}
      label={t("credit-registration-admin-missing-registrations-label", counts)}
      valueText={t("credit-registration-admin-missing-registrations-value", counts)}
    />
  )
}

/** The module's own "Where registrations stand", opened from its row. */
const ModuleStepCounts: React.FC<{ module: CreditRegistrationCourseStats }> = ({ module }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()
  return (
    <div className={subsectionCss}>
      <h3 id={headingId} className={subheadingCss}>
        {t("credit-registration-heading-states")}
      </h3>
      <WhereRegistrationsStandList
        counts={module.where_registrations_stand}
        labelledBy={headingId}
        courseModuleId={module.credit_unit_id}
      />
    </div>
  )
}

/** "From tier 3, requires TKT210281" under a mooc.fi code; `null` for a module or a code with neither. */
const tierLabel = (
  t: CreditRegistrationTFunction,
  unit: CreditRegistrationCourseStats,
  units: readonly CreditRegistrationCourseStats[],
): string | null => {
  const code = unit.external_credit_target_code
  if (!code) {
    return null
  }
  const tier = code.minimum_tier ?? null
  const prerequisiteCode = code.prerequisite_code_id
    ? units.find((other) => other.credit_unit_id === code.prerequisite_code_id)?.uh_course_code
    : null
  if (tier !== null && prerequisiteCode) {
    return t("credit-registration-admin-moocfi-from-tier-requires", {
      tier,
      code: prerequisiteCode,
    })
  }
  if (tier !== null) {
    return t("credit-registration-admin-moocfi-from-tier", { tier })
  }
  return prerequisiteCode
    ? t("credit-registration-admin-moocfi-requires", { code: prerequisiteCode })
    : null
}

/** Which course modules and mooc.fi courses register credits, how well each does it, and what is
 *  wrong with the rest. */
const CoursesPage: React.FC = () => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const statsQuery = useCreditRegistrationCourseStats()
  const [isAddOpen, setAddOpen] = useState(false)
  const searchParams = useSearchParams()
  const { control, watch } = useForm<ViewFields>({
    defaultValues: {
      sort: SORT_NAME,
      problemsOnly: false,
      sisuProblemsOnly: searchParams.get(SISU_PROBLEMS_PARAM) === SISU_PROBLEMS_PARAM_VALUE,
    },
  })
  const sort = watch("sort")
  const problemsOnly = watch("problemsOnly")
  const sisuProblemsOnly = watch("sisuProblemsOnly")
  const [reasonFilter, setReasonFilter] = useState<ConfigFailureReason | null>(null)

  return (
    <div className={sectionCardsCss}>
      <SectionCard
        title={t("credit-registration-heading-courses")}
        actions={
          <Button variant={BUTTON_SECONDARY} size="medium" onClick={() => setAddOpen(true)}>
            {t("button-text-add-moocfi-course")}
          </Button>
        }
      >
        {isAddOpen && (
          <ExternalCreditTargetDialog
            isOpen
            onClose={() => setAddOpen(false)}
            target={null}
            hasRegistrations={false}
          />
        )}
        <QueryResult
          query={statsQuery}
          refreshIndicator={QUIET_REFRESH}
          contentClassName={sectionCss}
        >
          {(stats) => {
            const units = stats.credit_units
            const moduleCount = units.filter((unit) => unit.course_module_id !== null).length
            const moocfiCount = units.length - moduleCount
            const pausedCount = units.filter((unit) => unit.paused_at !== null).length
            const dominantFailure = dominantConfigFailureReason(units)
            const bannerFailure =
              dominantFailure && dominantFailure.count >= MANY_MODULES_THRESHOLD
                ? dominantFailure
                : null
            // The banner's chip is the only control for this, so a banner that stops rendering —
            // an admin fixed enough modules, say — must not leave the table narrowed for good.
            const activeReason = bannerFailure?.reason === reasonFilter ? reasonFilter : null
            const shown = units.filter((unit) => {
              const isProblem = courseModuleStatus(unit) !== "ok" || unit.paused_at !== null
              if (problemsOnly && !isProblem) {
                return false
              }
              if (sisuProblemsOnly && unit.sisu_setup_problems.length === 0) {
                return false
              }
              return activeReason === null || configFailureReason(unit) === activeReason
            })
            const registeredTargetIds = new Set(
              units
                .filter((unit) => unit.external_credit_target && unit.registration_count > 0)
                .map((unit) => unit.course_or_target_id),
            )
            const sortedUnits = shown.toSorted(SORT_COMPARATORS[sort])
            const isNothingChecked =
              units.length > 0 && units.every((module) => courseModuleStatus(module) === UNCHECKED)

            return (
              <>
                <StatTileList ariaLabel={t("credit-registration-heading-courses")} maxColumns={2}>
                  <StatTile
                    label={t("credit-registration-admin-modules-enabled")}
                    value={moduleCount}
                  />
                  {moocfiCount > 0 && (
                    <StatTile
                      label={t("credit-registration-admin-moocfi-courses")}
                      value={moocfiCount}
                    />
                  )}
                  {pausedCount > 0 && (
                    <StatTile
                      label={t("credit-registration-admin-modules-paused")}
                      value={pausedCount}
                    />
                  )}
                </StatTileList>
                <div className={controlsCss}>
                  <div className={controlCss}>
                    <Select
                      name="sort"
                      control={control}
                      label={t("credit-registration-admin-sort")}
                      options={[
                        {
                          value: SORT_NAME,
                          label: t("credit-registration-admin-sort-course-name"),
                        },
                        {
                          value: SORT_FAILURES,
                          label: t("credit-registration-admin-sort-failure-rate"),
                        },
                        {
                          value: SORT_BACKFILL,
                          label: t("credit-registration-admin-sort-backfill-gap"),
                        },
                      ]}
                    />
                  </div>
                  <div className={checkboxAlignCss}>
                    <Checkbox
                      name="problemsOnly"
                      control={control}
                      isInline
                      label={t("credit-registration-admin-only-problems")}
                    />
                  </div>
                  <div className={checkboxAlignCss}>
                    <Checkbox
                      name="sisuProblemsOnly"
                      control={control}
                      isInline
                      label={t("credit-registration-sisu-only-setup-problems")}
                    />
                  </div>
                </div>
                {bannerFailure && (
                  <Infobox tone={TONE.NEUTRAL}>
                    <span className={rowCss}>
                      <span>
                        {t(CONFIG_FAILURE_BANNER_KEYS[bannerFailure.reason], {
                          count: bannerFailure.count,
                        })}
                      </span>
                      <FilterChip
                        label={t("credit-registration-admin-filter-to-these-modules")}
                        count={bannerFailure.count}
                        isSelected={activeReason === bannerFailure.reason}
                        onChange={(isSelected) =>
                          setReasonFilter(isSelected ? bannerFailure.reason : null)
                        }
                      />
                    </span>
                  </Infobox>
                )}
                {isNothingChecked && (
                  <p className={noteCss}>{t("credit-registration-admin-no-course-code-checked")}</p>
                )}
                <Table
                  caption={t("credit-registration-heading-courses")}
                  responsive={TABLE_STACK}
                  rowKey={(row) => row.credit_unit_id}
                  rows={sortedUnits}
                  emptyState={t("credit-registration-admin-no-enabled-modules")}
                  expandableRow={(row) =>
                    row.where_registrations_stand.some((count) => count.count > 0) ? (
                      <ModuleStepCounts module={row} />
                    ) : null
                  }
                  columns={[
                    {
                      id: COLUMN_ID.course,
                      header: t("label-course"),
                      meta: { grow: true, minWidth: "13rem" },
                      cell: ({ row: { original: row } }) => (
                        <span className={stackedCellCss}>
                          <span className={breakAnywhereCss}>{row.course_name}</span>
                          <InlineParts
                            className={cx(noteCss, codeValueCss)}
                            parts={moduleSubtitleParts(
                              row.external_credit_target ? null : row.course_module_name,
                              row.uh_course_code,
                              tierLabel(t, row, units),
                            )}
                          />
                          {row.external_credit_target && !row.external_credit_target_code && (
                            <span className={noteCss}>
                              {t("credit-registration-admin-moocfi-no-codes")}
                            </span>
                          )}
                          <span className={rowCss}>
                            <Link
                              href={creditRegistrationCourseRoute(row.course_or_target_id)}
                              appearance={LINK_QUIET}
                            >
                              {t("credit-registration-admin-course-page-link")}
                            </Link>
                            {(!row.external_credit_target || row.external_credit_target_code) && (
                              <Link
                                href={registrationsListHref({
                                  courseModuleId: row.credit_unit_id,
                                })}
                                appearance={LINK_QUIET}
                              >
                                {t("credit-registration-tab-registrations")}
                              </Link>
                            )}
                          </span>
                        </span>
                      ),
                    },
                    {
                      id: COLUMN_ID.status,
                      header: t("label-status"),
                      meta: { minWidth: "14rem" },
                      cell: ({ row: { original: row } }) => {
                        const isPaused = row.paused_at !== null
                        const target = row.external_credit_target
                        const isOff = Boolean(target) && !target?.enabled_at
                        const heldCount = heldForCourseSetupCount(row)
                        return (
                          <span className={stackedCellCss}>
                            <span className={rowCss}>
                              {isOff && (
                                <Badge tone={TONE.NEUTRAL} size="compact">
                                  {t("credit-registration-admin-moocfi-off")}
                                </Badge>
                              )}
                              {isPaused && (
                                <Badge tone={TONE.NEUTRAL} size="compact">
                                  {t("credit-registration-admin-module-paused")}
                                </Badge>
                              )}
                              <ModuleStatusMark
                                module={row}
                                isUncheckedSaidAbove={isNothingChecked}
                              />
                            </span>
                            {row.paused_at && (
                              <span className={noteCss}>
                                {t("credit-registration-module-paused-since")}{" "}
                                <ZonedTimestamp at={row.paused_at} />
                              </span>
                            )}
                            {isPaused && row.pause_reason && (
                              <span className={noteCss}>{row.pause_reason}</span>
                            )}
                            {row.completes_as_partial_attainment && (
                              <span className={noteCss}>
                                {t("credit-registration-admin-partial-attainment-expected")}
                              </span>
                            )}
                            {row.check.message && (
                              <span className={noteCss}>
                                {configFailureReasonLabel(t, configFailureReasonOrOther(row))}{" "}
                                <ConfigDetail module={row} />
                              </span>
                            )}
                            {heldCount > 0 && (
                              <Link
                                href={registrationsListHref({
                                  steps: ["held_for_course_code"],
                                  courseModuleId: row.credit_unit_id,
                                })}
                                appearance={LINK_QUIET}
                              >
                                {t("credit-registration-admin-waiting-for-setup-fix", {
                                  count: heldCount,
                                })}
                              </Link>
                            )}
                          </span>
                        )
                      },
                    },
                    {
                      id: COLUMN_ID.sisuSetup,
                      header: t("credit-registration-sisu-column-sisu-setup"),
                      meta: { minWidth: "8rem", nowrap: true },
                      cell: ({ row: { original: row } }) => {
                        const state = sisuSetupState(
                          row.sisu_check_outcome,
                          row.sisu_setup_problems.length,
                        )
                        return state.kind === "problems" && row.uh_course_code ? (
                          <Link
                            href={courseSisuSetupHref(row.course_or_target_id, row.uh_course_code)}
                            appearance={LINK_INHERIT}
                          >
                            <SisuSetupStatus state={state} />
                          </Link>
                        ) : (
                          <SisuSetupStatus state={state} />
                        )
                      },
                    },
                    {
                      id: COLUMN_ID.backfillGap,
                      header: t("credit-registration-admin-column-backfill-gap"),
                      meta: { align: ALIGN_END, minWidth: "8rem" },
                      cell: ({ row: { original: row } }) => <BackfillCell module={row} />,
                    },
                    {
                      id: COLUMN_ID.inProgress,
                      header: t("credit-registration-admin-column-in-progress"),
                      meta: { align: ALIGN_END, minWidth: "6rem", nowrap: true },
                      cell: ({ row: { original: row } }) => {
                        const count = inProgressCount(row)
                        return count === 0 ? (
                          0
                        ) : (
                          <Link
                            href={registrationsListHref({
                              courseModuleId: row.credit_unit_id,
                              steps: IN_PROGRESS_STEPS,
                            })}
                          >
                            {count}
                          </Link>
                        )
                      },
                    },
                    {
                      id: COLUMN_ID.registered,
                      header: t("credit-registration-admin-column-registered"),
                      meta: { align: ALIGN_END, minWidth: "7rem" },
                      cell: ({ row: { original: row } }) => (
                        <span className={stackedCellCss}>
                          <span>{row.registered_count}</span>
                          {row.already_in_sisu_count > 0 && (
                            <span className={noteCss}>
                              {t("credit-registration-admin-already-in-sisu-count", {
                                count: row.already_in_sisu_count,
                              })}
                            </span>
                          )}
                        </span>
                      ),
                    },
                    {
                      id: COLUMN_ID.failed,
                      header: t("credit-registration-admin-column-failed"),
                      meta: { align: ALIGN_END, minWidth: "8rem" },
                      cell: ({ row: { original: row } }) => <FailureRateCell module={row} />,
                    },
                    {
                      id: COLUMN_ID.needsAttention,
                      header: t("credit-registration-admin-column-needs-attention"),
                      meta: { align: ALIGN_END, minWidth: "6rem", nowrap: true },
                      cell: ({ row: { original: row } }) =>
                        row.needs_attention_count === 0 ? (
                          0
                        ) : (
                          <Link
                            href={registrationsListHref({
                              courseModuleId: row.credit_unit_id,
                              needsAttention: true,
                              includeNotStarted: true,
                            })}
                          >
                            {row.needs_attention_count}
                          </Link>
                        ),
                    },
                    {
                      id: COLUMN_ID.actions,
                      header: t("label-actions"),
                      meta: { minWidth: "4rem" },
                      cell: ({ row: { original: row } }) => {
                        if (row.external_credit_target) {
                          return (
                            <ExternalCreditTargetActions
                              target={row.external_credit_target}
                              hasRegistrations={registeredTargetIds.has(row.course_or_target_id)}
                            />
                          )
                        }
                        return row.course_id && row.course_module_id ? (
                          <AdminCourseModulePauseButton
                            courseId={row.course_id}
                            courseModuleId={row.course_module_id}
                            courseModuleName={row.course_module_name ?? row.course_name}
                            paused={row.paused_at !== null}
                            completesAsPartialAttainment={row.completes_as_partial_attainment}
                          />
                        ) : null
                      },
                    },
                  ]}
                />
              </>
            )
          }}
        </QueryResult>
      </SectionCard>
    </div>
  )
}

export default CoursesPage
