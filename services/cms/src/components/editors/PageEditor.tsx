"use client"

import { css } from "@emotion/css"
import type { UseMutationResult } from "@tanstack/react-query"
import { useQuery } from "@tanstack/react-query"
import { isEqual } from "lodash"
import { useRouter } from "next/router"
import React, { useMemo, useReducer, useState } from "react"

import type { CmsPageUpdate, ContentManagementPage, Page } from "@/generated/api"
import {
  getCmsCourseOptions,
  getCmsLtiAvailableToolsOptions,
  getCmsPageNavigationOptions,
} from "@/generated/api/@tanstack/react-query.generated"
import { getExercisesWithSubmissions } from "@/generated/api/sdk.generated"
import BreakFromCentered from "@/shared-module/common/components/Centering/BreakFromCentered"
import DebugModal from "@/shared-module/common/components/DebugModal"
import useToastMutation from "@/shared-module/common/hooks/useToastMutation"
import dynamicImport from "@/shared-module/common/utils/dynamicImport"
/* oxlint-disable i18next/no-literal-string */
import { omitUndefined } from "@/shared-module/common/utils/nullability"
import { joinTitleSegments } from "@/shared-module/common/utils/pageTitle"
import { pageRoute } from "@/shared-module/common/utils/routes"
import { Button, Link, useDialog, ErrorNotice } from "@/shared-module/components"
import { isGutenbergBlockArray } from "@/utils/Gutenberg/gutenbergBlocks"
import type { BlockInstance } from "@/utils/Gutenberg/types"
import { optionalGeneratedQueryOptions } from "@/utils/optionalGeneratedQueryOptions"
import { useTranslation } from "@/utils/useCmsTranslation"

import { customBlocksForPageType, insertableBlockNames } from "../../blocks/pageTypeBlocks"
import { ALL_COURSE_FEATURES, pageTypeOfPage } from "../../blocks/pageTypes"
import { allowedBlockVariants, supportedCoreBlocks } from "../../blocks/supportedGutenbergBlocks"
import CourseContext from "../../contexts/CourseContext"
import { EditorContentDispatch, editorContentReducer } from "../../contexts/EditorContentContext"
import usePageInfo from "../../hooks/usePageInfo"
import { mediaUploadBuilder } from "../../services/mediaUpload"
import { denormalizeDocument, normalizeDocument } from "../../utils/documentSchemaProcessor"
import { modifyBlocks, removeUncommonSpacesFromBlocks } from "../../utils/Gutenberg/modifyBlocks"
import { removeUnsupportedBlockType } from "../../utils/Gutenberg/removeUnsupportedBlockType"
import { makeSurePeerOrSelfReviewConfigAdditionalInstructionsAreNullInsteadOfEmptyLookingArray } from "../../utils/peerOrSelfReviewConfig"
import { coursePageRoute } from "../../utils/routing"
import { isStaleVersionError } from "../../utils/staleSave"
import CmsPageTitle from "../CmsPageTitle"
import UpdatePageDetailsForm from "../forms/UpdatePageDetailsForm"
import HeadingHierarchyButton from "./HeadingHierarchyButton"
import LanguageVersionsSidebarView from "./LanguageVersionsSidebarView"
import PendingAgentChangesNotice from "./PendingAgentChangesNotice"

const LTI_TOOL_BLOCK = "moocfi/lti-tool"

/** `overwrite` saves over a newer version made by someone else instead of refusing. */
export interface PageSaveVariables {
  page: CmsPageUpdate
  overwrite: boolean
}

interface PageEditorProps {
  data: Page
  courseCanAddChatbot: boolean
  saveMutation: UseMutationResult<ContentManagementPage, unknown, PageSaveVariables, unknown>
  /** Loads the latest saved page and drops the editor's unsaved changes. */
  onDiscardChanges: () => void
  needToRunMigrationsAndValidations: boolean
  setNeedToRunMigrationsAndValidations: React.Dispatch<boolean>
}

const GutenbergEditor = dynamicImport(() => import("./GutenbergEditor"))

const PageEditor: React.FC<React.PropsWithChildren<PageEditorProps>> = ({
  data,
  courseCanAddChatbot,
  saveMutation,
  onDiscardChanges,
  needToRunMigrationsAndValidations,
  setNeedToRunMigrationsAndValidations,
}) => {
  const { alert, confirm } = useDialog()
  const { t } = useTranslation()
  const router = useRouter()
  const prefix = router.asPath ? (router.asPath.split("/")[1] ?? "") : ""
  const pageInfo = usePageInfo(data.id, prefix)
  const [title, setTitle] = useState(data.title)
  const savedTitle = data.title
  const pageType = pageTypeOfPage(data.chapter_id ?? null, data.exam_id ?? null, data.url_path)
  // Existing course front pages may hold top-level page blocks.
  // Turning a course feature off mustn't turn its blocks already on a page into placeholders.
  const knownBlocks = useMemo(
    () =>
      pageType === "course-front-page"
        ? [
            ...insertableBlockNames(pageType, ALL_COURSE_FEATURES),
            ...insertableBlockNames("top-level-page", ALL_COURSE_FEATURES),
          ]
        : insertableBlockNames(pageType, ALL_COURSE_FEATURES),
    [pageType],
  )
  const savedContent = useMemo(
    () => modifyBlocks(data.content as BlockInstance[], knownBlocks),
    [data.content, knownBlocks],
  )
  const [content, contentDispatch] = useReducer(editorContentReducer, savedContent)
  const currentContentStateSaved = isEqual(savedContent, content) && savedTitle === title
  const [currentlySaving, setCurrentlySaving] = useState(false)
  const checkExercisesWithSubmissions = useToastMutation(
    (exerciseIds: string[]) =>
      getExercisesWithSubmissions({
        path: { page_id: data.id },
        body: exerciseIds,
      }),
    { notify: false },
  )
  const handleOnSave = async () => {
    setCurrentlySaving(true)
    const dataToSave = normalizeDocument({
      chapterId: data.chapter_id ?? null,
      content: removeUncommonSpacesFromBlocks(removeUnsupportedBlockType(content)),
      title,
      urlPath: data.url_path,
      hidden: data.hidden,
    })
    // Make sure peer review configs are valid
    for (const exercise of dataToSave.exercises) {
      if (exercise.peer_or_self_review_config) {
        exercise.peer_or_self_review_config =
          makeSurePeerOrSelfReviewConfigAdditionalInstructionsAreNullInsteadOfEmptyLookingArray(
            exercise.peer_or_self_review_config,
          )
      }
    }

    const savedExerciseIds = new Set(dataToSave.exercises.map((exercise) => exercise.id))
    const removedExerciseIds = savedContent
      .filter((block) => block.name === "moocfi/exercise")
      .map((block) => (block as BlockInstance<{ id: string }>).attributes.id)
      .filter((id) => !savedExerciseIds.has(id))

    if (removedExerciseIds.length > 0) {
      let exerciseIdsWithSubmissions: string[] = []
      try {
        exerciseIdsWithSubmissions =
          await checkExercisesWithSubmissions.mutateAsync(removedExerciseIds)
      } catch (_error) {
        // Fail closed: this check is the only safeguard against silently deleting submissions
        // (the backend deletes unconditionally either way), so a failed check must block the
        // save rather than let it through unconfirmed.
        setCurrentlySaving(false)
        await alert(t("error-could-not-check-exercise-submissions"))
        return
      }
      if (exerciseIdsWithSubmissions.length > 0) {
        const confirmed = await confirm({
          message: t("confirm-remove-exercise-with-submissions", {
            count: exerciseIdsWithSubmissions.length,
          }),
          isDestructive: true,
        })
        if (!confirmed) {
          setCurrentlySaving(false)
          return
        }
      }
    }

    savePage(dataToSave, false)
  }

  const savePage = (page: CmsPageUpdate, overwrite: boolean) => {
    setCurrentlySaving(true)
    saveMutation.mutate(
      { page, overwrite },
      {
        onSuccess: (saveResult) => {
          if (!isGutenbergBlockArray(saveResult.page.content)) {
            throw new Error("Content is not a GutenbergBlock array")
          }
          contentDispatch({
            type: "setContent",
            // The save unwraps unsupported blocks; rewrap them to match savedContent, as the editor
            // has no type for their real names.
            payload: modifyBlocks(
              denormalizeDocument({
                content: saveResult.page.content,
                exercises: saveResult.exercises,
                exercise_slides: saveResult.exercise_slides,
                exercise_tasks: saveResult.exercise_tasks,
                url_path: saveResult.page.url_path,
                title: saveResult.page.title,
                ...omitUndefined({ chapter_id: saveResult.page.chapter_id }),
                hidden: saveResult.page.hidden,
              }).content,
              knownBlocks,
            ),
          })
          setNeedToRunMigrationsAndValidations(true)
        },
        onError: async (error) => {
          if (!isStaleVersionError(error)) {
            return
          }
          const shouldOverwrite = await confirm({
            title: t("stale-save-title"),
            message: t("stale-save-page-message"),
            confirmLabel: t("stale-save-replace-their-changes"),
            cancelLabel: t("stale-save-discard-my-changes"),
            isKeyboardDismissDisabled: true,
          })
          if (shouldOverwrite) {
            savePage(page, true)
          } else {
            onDiscardChanges()
          }
        },
        onSettled: () => {
          setCurrentlySaving(false)
        },
      },
    )
  }

  let mediaUpload
  if (data.course_id) {
    mediaUpload = mediaUploadBuilder({ courseId: data.course_id })
  } else if (data.exam_id) {
    mediaUpload = mediaUploadBuilder({ examId: data.exam_id })
  } else {
    throw new Error(
      "The backend should ensure that a page is associated with either a course or an exam",
    )
  }

  const getNextPageRoutingData = useQuery(
    getCmsPageNavigationOptions({
      path: {
        page_id: data.id,
      },
    }),
  )

  const courseQuery = useQuery(
    optionalGeneratedQueryOptions({
      value: data.course_id,
      isReady: (courseId): courseId is string => Boolean(courseId),
      build: (courseId) =>
        getCmsCourseOptions({
          path: {
            course_id: courseId,
          },
        }),
    }),
  )

  // Chapters that open by points have nothing to lock, so the lock block is not offered there;
  // existing ones show students their progress instead.
  const offersLockChapterBlock =
    (courseQuery.data?.chapter_locking_enabled ?? false) &&
    courseQuery.data?.chapter_unlock_rule !== "points_in_previous"

  const pageRoutingData = getNextPageRoutingData.data
  const nextPageUrl =
    pageRoutingData && pageRoutingData.next_page
      ? coursePageRoute(pageRoutingData.next_page.page_id)
      : coursePageRoute(data.id)
  const saveAndReset = (
    <div>
      {pageInfo.data && pageInfo.data.organization_slug && pageInfo.data.course_slug && (
        <Link
          className={css`
            margin-bottom: 1rem;
            width: 100%;
          `}
          href={pageRoute(pageInfo.data, data.url_path)}
          target="_blank"
          rel="noopener noreferrer"
          isCrossService
          styledAsButton
          variant="secondary"
          size="medium"
        >
          {t("open-saved-page-in-new-tab")}
        </Link>
      )}
      <div
        className={css`
          display: flex;
          flex-wrap: wrap;
          justify-content: center;
          gap: var(--space-3);
          background: #f5f6f7;
          padding: 1rem;
          /* Gutenberg's own stylesheet loads last and can disable pointer events on the inspector. */
          pointer-events: auto;
        `}
      >
        <Button
          variant="primary"
          size="medium"
          onClick={handleOnSave}
          disabled={currentContentStateSaved || currentlySaving}
        >
          {t("save")}
        </Button>
        <Button
          variant="secondary"
          size="medium"
          onClick={async () => {
            const res = await confirm({
              message: t("are-you-sure-you-want-to-discard-changes"),
              isDestructive: true,
            })
            if (res) {
              contentDispatch({ type: "setContent", payload: savedContent })
            }
          }}
          disabled={currentContentStateSaved || currentlySaving}
        >
          {t("reset")}
        </Button>
        <Link href={nextPageUrl} isCrossService styledAsButton size="medium" variant="tertiary">
          {t("next-page")}
        </Link>
      </div>
    </div>
  )
  const inspectorButtons = (
    <>
      <HeadingHierarchyButton content={content} />
      {saveAndReset}
    </>
  )
  const ltiTools = useQuery(
    optionalGeneratedQueryOptions({
      value: data.course_id,
      build: (id) => getCmsLtiAvailableToolsOptions({ path: { course_id: id } }),
    }),
  )
  const offersLtiTools = Boolean(ltiTools.data?.length)
  const memoizedCustomBlocks = useMemo(
    () =>
      customBlocksForPageType(pageType, {
        can_add_chatbot: courseCanAddChatbot,
        chapter_locking_enabled: offersLockChapterBlock,
      }).filter(([blockName]) => offersLtiTools || blockName !== LTI_TOOL_BLOCK),
    [pageType, courseCanAddChatbot, offersLockChapterBlock, offersLtiTools],
  )
  const extraSidebarViews = useMemo(
    () =>
      data.course_id
        ? [
            {
              value: "extra-language-versions" as const,
              label: t("language-versions"),
              render: () => <LanguageVersionsSidebarView pageId={data.id} />,
            },
          ]
        : undefined,
    [data.course_id, data.id, t],
  )
  return (
    <EditorContentDispatch.Provider value={contentDispatch}>
      <CmsPageTitle
        title={joinTitleSegments([
          title.trim() ? t("editing-page", { title }) : t("edit"),
          pageInfo.data?.course_name,
        ])}
      />
      <BreakFromCentered sidebar={false}>
        <div className="editor__top-button-wrapper">{saveAndReset}</div>
      </BreakFromCentered>
      <div className="editor__component">
        <div>
          {data.course_id && <PendingAgentChangesNotice pageId={data.id} />}
          {saveMutation.isError && !isStaleVersionError(saveMutation.error) && (
            <ErrorNotice error={saveMutation.error} />
          )}
          <UpdatePageDetailsForm title={title} setTitle={setTitle} />
        </div>
      </div>
      <div>
        {/* Only course pages expose a courseId; exam/other pages stay null, as before. */}
        <CourseContext.Provider value={data.course_id ? { courseId: data.course_id } : null}>
          <GutenbergEditor
            content={content}
            onContentChange={(value) => contentDispatch({ type: "setContent", payload: value })}
            customBlocks={memoizedCustomBlocks}
            allowedBlocks={supportedCoreBlocks}
            allowedBlockVariations={allowedBlockVariants}
            mediaUpload={mediaUpload}
            inspectorButtons={inspectorButtons}
            extraSidebarViews={extraSidebarViews}
            needToRunMigrationsAndValidations={needToRunMigrationsAndValidations}
            setNeedToRunMigrationsAndValidations={setNeedToRunMigrationsAndValidations}
          />
        </CourseContext.Provider>
      </div>
      <div className="editor__component">
        <div
          className={css`
            margin-top: 1rem;
            margin-bottom: 1rem;
          `}
        >
          <DebugModal
            data={content}
            readOnly={false}
            updateDataOnClose={(updatedContent) =>
              contentDispatch({ type: "setContent", payload: updatedContent })
            }
          />
        </div>
      </div>
    </EditorContentDispatch.Provider>
  )
}
export default PageEditor
