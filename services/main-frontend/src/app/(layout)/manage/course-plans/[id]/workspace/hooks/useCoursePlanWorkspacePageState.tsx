"use client"

import type { TFunction } from "i18next"
import { usePathname, useRouter, useSearchParams } from "next/navigation"
import type { ReactNode } from "react"
import { useCallback, useEffect, useEffectEvent, useRef, useState } from "react"

import type { CourseDesignerStage } from "@/generated/api/types.generated"

import { PENDING_SAVE_RESULT, usePendingSaves } from "../../components/PendingSavesContext"
import { MOOC_DESIGN_TAB, type WorkspaceTab } from "../components/stageTimelineShared"

type StageBriefTranslationKey =
  | "course-plans-phase-brief-analysis"
  | "course-plans-phase-brief-design"
  | "course-plans-phase-brief-development"
  | "course-plans-phase-brief-implementation"
  | "course-plans-phase-brief-evaluation"

const STAGE_BRIEF_KEYS = {
  Analysis: "course-plans-phase-brief-analysis",
  Design: "course-plans-phase-brief-design",
  Development: "course-plans-phase-brief-development",
  Implementation: "course-plans-phase-brief-implementation",
  Evaluation: "course-plans-phase-brief-evaluation",
} satisfies Record<CourseDesignerStage, StageBriefTranslationKey>

const STAGE_SEARCH_PARAM = "stage"
const MOOC_DESIGN_TAB_SLUG = "mooc-design"

/** The tab's value for the `stage` URL parameter. */
function tabSlug(tab: WorkspaceTab): string {
  return tab === MOOC_DESIGN_TAB ? MOOC_DESIGN_TAB_SLUG : tab.toLowerCase()
}

interface PlanQueryData {
  plan: { active_stage?: CourseDesignerStage | null }
  stages: { stage: CourseDesignerStage }[]
}

interface UseCoursePlanWorkspacePageStateOptions {
  planData: PlanQueryData | undefined
  t: TFunction
  stageLabel: (stage: CourseDesignerStage) => string
  buildStageDescriptionItems: (stage: CourseDesignerStage | null, t: TFunction) => string[]
  welcomeDialogBodyStyles: string
  welcomeDialogIntroStyles: string
  welcomeDialogBriefStyles: string
  welcomeDialogGoalsHeadingStyles: string
  welcomeDialogGoalsListStyles: string
  welcomeDialogGoalItemStyles: string
  welcomeDialogHintStyles: string
  showDialogAlert: (request: { message: ReactNode; title: string }) => Promise<void>
  confirmDiscardUnsavedChanges: (message: string) => Promise<boolean>
  advanceStage: () => Promise<{ plan: { active_stage?: CourseDesignerStage | null } }>
}

/**
 * Workspace chrome state: overview panel, viewed tab, and unsaved-form tracking. The viewed tab is
 * kept in the `stage` search parameter, so back and forward move between tabs.
 */
export function useCoursePlanWorkspacePageState({
  planData,
  t,
  stageLabel,
  buildStageDescriptionItems,
  welcomeDialogBodyStyles,
  welcomeDialogIntroStyles,
  welcomeDialogBriefStyles,
  welcomeDialogGoalsHeadingStyles,
  welcomeDialogGoalsListStyles,
  welcomeDialogGoalItemStyles,
  welcomeDialogHintStyles,
  showDialogAlert,
  confirmDiscardUnsavedChanges,
  advanceStage,
}: UseCoursePlanWorkspacePageStateOptions) {
  const [isOverviewOpen, setIsOverviewOpen] = useState(false)
  const [viewedTab, setViewedTab] = useState<WorkspaceTab | null>(null)
  const [workspaceDirty, setWorkspaceDirty] = useState(false)
  // Covers the save before the advance too, which the advance mutation's pending state misses.
  const [isAdvancing, setIsAdvancing] = useState(false)
  const isAdvancingRef = useRef(false)
  const viewedStage = viewedTab === MOOC_DESIGN_TAB ? null : viewedTab
  const previousActiveStageRef = useRef<CourseDesignerStage | null>(null)
  const welcomedStageRef = useRef<string | null>(null)
  const pendingSaves = usePendingSaves()
  const router = useRouter()
  const pathname = usePathname()
  const searchParams = useSearchParams()
  const requestedStageSlug = searchParams.get(STAGE_SEARCH_PARAM)

  const writeTabToUrl = useCallback(
    (tab: WorkspaceTab, { replace }: { replace: boolean }) => {
      const params = new URLSearchParams(searchParams.toString())
      params.set(STAGE_SEARCH_PARAM, tabSlug(tab))
      const url = `${pathname}?${params.toString()}`
      if (replace) {
        router.replace(url, { scroll: false })
      } else {
        router.push(url, { scroll: false })
      }
    },
    [pathname, router, searchParams],
  )

  /** Saves the open form before leaving its tab; resolves `false` when the member stays. */
  const canLeaveViewedTab = useCallback(async (): Promise<boolean> => {
    const saveResult = workspaceDirty
      ? ((await pendingSaves?.saveAll()) ?? PENDING_SAVE_RESULT.SAVED)
      : PENDING_SAVE_RESULT.SAVED
    if (saveResult === PENDING_SAVE_RESULT.SAVED) {
      return true
    }
    return confirmDiscardUnsavedChanges(
      saveResult === PENDING_SAVE_RESULT.INVALID
        ? t("course-plans-analysis-invalid-field-confirm")
        : t("course-plans-analysis-unsaved-confirm"),
    )
  }, [workspaceDirty, pendingSaves, confirmDiscardUnsavedChanges, t])

  const handleSelectedTabChange = useCallback(
    async (tab: WorkspaceTab) => {
      if (tab === viewedTab || !(await canLeaveViewedTab())) {
        return
      }
      setWorkspaceDirty(false)
      setViewedTab(tab)
      writeTabToUrl(tab, { replace: false })
    },
    [viewedTab, canLeaveViewedTab, writeTabToUrl],
  )

  /** The tab the URL asks for; without a valid `stage` parameter, the active stage. */
  const tabFromUrl = useCallback(
    (data: PlanQueryData): WorkspaceTab => {
      if (requestedStageSlug === MOOC_DESIGN_TAB_SLUG) {
        return MOOC_DESIGN_TAB
      }
      return (
        data.stages.find((stage) => stage.stage.toLowerCase() === requestedStageSlug)?.stage ??
        data.plan.active_stage ??
        data.stages[0]?.stage ??
        MOOC_DESIGN_TAB
      )
    },
    [requestedStageSlug],
  )

  // Back then forward during the save would otherwise apply the older navigation last.
  const urlNavigationCountRef = useRef(0)
  const followUrlTab = useEffectEvent(async () => {
    urlNavigationCountRef.current += 1
    const navigation = urlNavigationCountRef.current
    if (!planData || viewedTab === null) {
      return
    }
    const urlTab = tabFromUrl(planData)
    if (urlTab === viewedTab) {
      return
    }
    const canLeave = await canLeaveViewedTab()
    if (navigation !== urlNavigationCountRef.current) {
      return
    }
    if (canLeave) {
      setWorkspaceDirty(false)
      setViewedTab(urlTab)
    } else {
      writeTabToUrl(viewedTab, { replace: true })
    }
  })

  // Only URL changes, i.e. back and forward: a tab click updates the tab before the URL.
  useEffect(() => {
    void followUrlTab()
  }, [requestedStageSlug])

  /** Saves pending edits and completes the stage; resolves to null when either step fails. */
  const saveAndAdvance = useCallback(async () => {
    const saveResult = (await pendingSaves?.saveAll()) ?? PENDING_SAVE_RESULT.SAVED
    if (saveResult !== PENDING_SAVE_RESULT.SAVED) {
      await showDialogAlert({
        title: t("course-plans-complete-stage-not-completed-title"),
        message: {
          [PENDING_SAVE_RESULT.INVALID]: t("course-plans-complete-stage-invalid-field"),
          [PENDING_SAVE_RESULT.FAILED]: t("course-plans-complete-stage-unsaved-edits"),
          [PENDING_SAVE_RESULT.CONFLICT]: t("course-plans-complete-stage-conflict"),
        }[saveResult],
      })
      return null
    }
    try {
      return await advanceStage()
    } catch {
      return null
    }
  }, [advanceStage, pendingSaves, showDialogAlert, t])

  const handleAdvanceStage = useCallback(async () => {
    // A second confirmed click during the save would complete the next stage too.
    if (isAdvancingRef.current) {
      return
    }
    isAdvancingRef.current = true
    setIsAdvancing(true)
    const previousStage = planData?.plan.active_stage ?? null
    let result
    try {
      result = await saveAndAdvance()
    } finally {
      isAdvancingRef.current = false
      setIsAdvancing(false)
    }
    if (result === null) {
      return
    }

    setIsOverviewOpen(false)

    const nextStage = result.plan.active_stage ?? null
    // oxlint-disable-next-line i18next/no-literal-string -- internal sentinel value, not user-facing copy
    const transitionKey = nextStage ?? "completed"
    if (welcomedStageRef.current === transitionKey) {
      return
    }
    welcomedStageRef.current = transitionKey

    if (nextStage) {
      const goalItems = buildStageDescriptionItems(nextStage, t)
      const stageName = stageLabel(nextStage)
      const previousStageName = previousStage ? stageLabel(previousStage) : null
      const briefKey = STAGE_BRIEF_KEYS[nextStage]
      const dialogBody = (
        <div className={welcomeDialogBodyStyles}>
          <p className={welcomeDialogIntroStyles}>
            {previousStageName
              ? t("course-plans-welcome-dialog-intro", {
                  stage: stageName,
                  previousStage: previousStageName,
                })
              : t("course-plans-welcome-dialog-intro-no-previous", { stage: stageName })}
          </p>
          <p className={welcomeDialogBriefStyles}>{t(briefKey)}</p>
          {goalItems.length > 0 && (
            <>
              <p className={welcomeDialogGoalsHeadingStyles}>
                {t("course-plans-welcome-dialog-goals-heading")}
              </p>
              <ul className={welcomeDialogGoalsListStyles}>
                {goalItems.map((item, index) => (
                  <li key={`${nextStage}-goal-${index}`} className={welcomeDialogGoalItemStyles}>
                    {item}
                  </li>
                ))}
              </ul>
            </>
          )}
          <p className={welcomeDialogHintStyles}>
            {t("course-plans-welcome-dialog-timeline-hint")}
          </p>
        </div>
      )
      await showDialogAlert({
        message: dialogBody,
        title: t("course-plans-welcome-dialog-title", { stage: stageName }),
      })
      return
    }

    const dialogBody = (
      <div className={welcomeDialogBodyStyles}>
        <p className={welcomeDialogIntroStyles}>{t("course-plans-welcome-dialog-final-intro")}</p>
        <p className={welcomeDialogBriefStyles}>{t("course-plans-welcome-dialog-final-body")}</p>
      </div>
    )
    await showDialogAlert({
      message: dialogBody,
      title: t("course-plans-welcome-dialog-final-title"),
    })
  }, [
    buildStageDescriptionItems,
    planData?.plan.active_stage,
    saveAndAdvance,
    showDialogAlert,
    stageLabel,
    t,
    welcomeDialogBodyStyles,
    welcomeDialogBriefStyles,
    welcomeDialogGoalItemStyles,
    welcomeDialogGoalsHeadingStyles,
    welcomeDialogGoalsListStyles,
    welcomeDialogHintStyles,
    welcomeDialogIntroStyles,
  ])

  useEffect(() => {
    if (!planData) {
      return
    }

    const nextActiveStage = planData.plan.active_stage ?? null
    const hasViewedTab =
      viewedTab === MOOC_DESIGN_TAB ||
      (viewedTab !== null && planData.stages.some((stage) => stage.stage === viewedTab))

    if (!hasViewedTab) {
      setViewedTab(tabFromUrl(planData))
      previousActiveStageRef.current = nextActiveStage
      return
    }

    if (
      previousActiveStageRef.current &&
      nextActiveStage &&
      nextActiveStage !== previousActiveStageRef.current &&
      viewedTab === previousActiveStageRef.current
    ) {
      setViewedTab(nextActiveStage)
      if (requestedStageSlug !== null) {
        writeTabToUrl(nextActiveStage, { replace: true })
      }
    }

    previousActiveStageRef.current = nextActiveStage
  }, [planData, requestedStageSlug, tabFromUrl, viewedTab, writeTabToUrl])

  return {
    isOverviewOpen,
    setIsOverviewOpen,
    viewedTab,
    viewedStage,
    setWorkspaceDirty,
    handleSelectedTabChange,
    handleAdvanceStage,
    isAdvancing,
  }
}
