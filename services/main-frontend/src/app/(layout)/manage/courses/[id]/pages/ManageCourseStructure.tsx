"use client"

import { css, cx } from "@emotion/css"
import type {
  QueryObserverResult,
  RefetchOptions,
  RefetchQueryFilters,
} from "@tanstack/react-query"
import { BlockProhibited } from "@vectopus/atlas-icons-react"
import { max } from "lodash"
import React, { useEffect, useReducer, useState } from "react"
import { useTranslation } from "react-i18next"

import BottomPanel from "@/components/BottomPanel"
import { deleteChapterMutation as deleteChapterMutationOptions } from "@/generated/api/@tanstack/react-query.generated"
import {
  updateCourseChapterOrdering,
  updateCoursePageOrdering,
} from "@/generated/api/sdk.generated"
import type { Chapter, CourseStructure } from "@/generated/api/types.generated"
import managePageOrderReducer, {
  managePageOrderInitialState,
} from "@/reducers/managePageOrderReducer"
import BreakFromCentered from "@/shared-module/common/components/Centering/BreakFromCentered"
import Centered from "@/shared-module/common/components/Centering/Centered"
import DebugModal from "@/shared-module/common/components/DebugModal"
import useToastMutation from "@/shared-module/common/hooks/useToastMutation"
import useToastMutationOptions from "@/shared-module/common/hooks/useToastMutationOptions"
import { baseTheme, headingFont } from "@/shared-module/common/styles"
import { Button, Menu, useDialog } from "@/shared-module/components"

import ChapterFormDialog from "./ChapterFormDialog"
import ChapterImageDialog from "./ChapterImageDialog"
import FrontPage from "./PageList/FrontPage"
import PageList from "./PageList/PageList"
import {
  MOVING_ALLOWED,
  MOVING_ALLOWED_ONLY_DOWN,
  MOVING_ALLOWED_ONLY_UP,
  MOVING_NOT_ALLOWED,
} from "./PageList/PageRowActions"

const MENU_KEY_EDIT = "edit"
const MENU_KEY_EDIT_IMAGE = "edit-image"
const MENU_KEY_MOVE_UP = "move-up"
const MENU_KEY_MOVE_DOWN = "move-down"
const MENU_KEY_DELETE = "delete"

const headingDropdown = css`
  float: right;
  position: relative;
  font-size: 30px;
  top: 12px;
`

export interface ManageCourseStructureProps {
  courseStructure: CourseStructure
  refetch: (
    options?: (RefetchOptions & RefetchQueryFilters) | undefined,
  ) => Promise<QueryObserverResult<CourseStructure, Error>>
}

const ManageCourseStructure: React.FC<React.PropsWithChildren<ManageCourseStructureProps>> = ({
  courseStructure,
  refetch,
}) => {
  const { confirm } = useDialog()
  const deleteChapterMutation = useToastMutationOptions(
    deleteChapterMutationOptions(),
    { notify: true, method: "DELETE" },
    { onSuccess: () => refetch() },
  )
  const { t } = useTranslation()
  const [showEditChapterForm, setShowEditChapterForm] = useState<boolean>(false)
  const [showEditImageModal, setShowEditImageModal] = useState<boolean>(false)
  const [chapterBeingEdited, setChapterBeingEdited] = useState<Chapter | null>(null)
  const [pageOrderState, pageOrderDispatch] = useReducer(
    managePageOrderReducer,
    managePageOrderInitialState,
  )

  const postNewPageOrderingMutation = useToastMutation(
    () => {
      if (!pageOrderState.chapterIdToPages) {
        throw new Error("Page data not loaded")
      }
      const pages = Object.values(pageOrderState.chapterIdToPages).flat()
      return updateCoursePageOrdering({
        body: pages.map((page) => ({
          ...page,
          content: null,
        })),
        path: {
          course_id: courseStructure.course.id,
        },
      })
    },
    {
      notify: true,
      method: "POST",
    },
    { onSuccess: () => refetch() },
  )

  const postNewChapterOrderingMutation = useToastMutation(
    () => {
      if (!pageOrderState.chapters) {
        throw new Error("Chapter data not loaded")
      }
      const chapters = Object.values(pageOrderState.chapters).flat()
      return updateCourseChapterOrdering({
        body: chapters,
        path: {
          course_id: courseStructure.course.id,
        },
      })
    },
    {
      notify: true,
      method: "POST",
    },
    { onSuccess: () => refetch() },
  )

  useEffect(() => {
    pageOrderDispatch({ type: "setData", payload: courseStructure })
  }, [courseStructure])

  const handleCreateChapter = async () => {
    setShowEditChapterForm(false)
    setChapterBeingEdited(null)
    await refetch()
  }

  const maxPart = max(courseStructure.chapters.map((p) => p.chapter_number))

  const openEditor = () => {
    window.location.assign(`/cms/partners-block/${courseStructure.course.id}/edit`)
  }

  return (
    <>
      <h1
        className={css`
          font-size: clamp(2rem, 3.6vh, 36px);
          color: ${baseTheme.colors.gray[700]};
          font-family: ${headingFont};
          font-weight: bold;
        `}
      >
        {t("course-pages-for", { "course-name": courseStructure.course.name })}
      </h1>
      <h2
        className={css`
          font-size: var(--font-size-4);
          color: ${baseTheme.colors.gray[700]};
          font-family: ${headingFont};
          font-weight: bold;
        `}
      >
        {t("pages")}
      </h2>
      <FrontPage
        refetch={refetch}
        data={pageOrderState.chapterIdToFrontPage?.["null"]}
        pageOrderDispatch={pageOrderDispatch}
      />
      <PageList
        data={pageOrderState.chapterIdToPages?.["null"] ?? []}
        pageOrderDispatch={pageOrderDispatch}
        refetch={refetch}
        courseId={courseStructure.course.id}
      />
      <div>
        {pageOrderState.chapters &&
          pageOrderState.chapters
            .filter((chapter) => !chapter.deleted_at)
            .toSorted((a, b) => a.chapter_number - b.chapter_number)
            .map((chapter, n) => {
              let moving = MOVING_ALLOWED
              if (n === 0) {
                moving = MOVING_ALLOWED_ONLY_DOWN
              }
              if (n === courseStructure.chapters.length - 1) {
                moving = MOVING_ALLOWED_ONLY_UP
              }
              if (courseStructure.chapters.length - 1 === 0) {
                moving = MOVING_NOT_ALLOWED
              }

              return (
                <BreakFromCentered key={chapter.id} sidebar={false}>
                  <div
                    className={css`
                      padding-top: 3rem;
                      background-color: ${n % 2 === 0 ? baseTheme.colors.clear[100] : "white"};
                    `}
                  >
                    <Centered variant="default">
                      <h2
                        className={css`
                          font-size: 1.875rem;
                          color: ${baseTheme.colors.gray[500]};
                          text-align: center;
                          margin-bottom: 2rem;
                          font-weight: bold;
                        `}
                      >
                        {t("title-chapter", {
                          "chapter-number": chapter.chapter_number,
                          "chapter-name": chapter.name,
                        })}
                        <div className={cx(headingDropdown)}>
                          <Menu
                            aria-label={t("dropdown-menu")}
                            items={[
                              {
                                key: MENU_KEY_EDIT,
                                label: t("edit"),
                                onAction: () => {
                                  setChapterBeingEdited(chapter)
                                  setShowEditChapterForm(true)
                                },
                              },
                              {
                                key: MENU_KEY_EDIT_IMAGE,
                                label: t("button-text-edit-image"),
                                onAction: () => {
                                  setChapterBeingEdited(chapter)
                                  setShowEditImageModal(true)
                                },
                              },
                              ...(moving === "allowed" || moving === "only-up"
                                ? [
                                    {
                                      key: MENU_KEY_MOVE_UP,
                                      label: t("button-text-move-up"),
                                      onAction: () => {
                                        pageOrderDispatch({
                                          type: "move",
                                          payload: {
                                            pageId: null,
                                            chapterId: chapter.id,
                                            direction: "up",
                                          },
                                        })
                                      },
                                    },
                                  ]
                                : []),
                              ...(moving === "allowed" || moving === "only-down"
                                ? [
                                    {
                                      key: MENU_KEY_MOVE_DOWN,
                                      label: t("button-text-move-down"),
                                      onAction: () => {
                                        pageOrderDispatch({
                                          type: "move",
                                          payload: {
                                            pageId: null,
                                            chapterId: chapter.id,
                                            direction: "down",
                                          },
                                        })
                                      },
                                    },
                                  ]
                                : []),
                              {
                                key: MENU_KEY_DELETE,
                                label: t("button-text-delete"),
                                onAction: () => {
                                  void (async () => {
                                    if (
                                      !(await confirm({
                                        message: t(
                                          "message-are-you-sure-you-want-to-delete-this-chapter",
                                        ),
                                        isDestructive: true,
                                      }))
                                    ) {
                                      return
                                    }
                                    deleteChapterMutation.mutate({
                                      path: {
                                        chapter_id: chapter.id,
                                      },
                                    })
                                  })()
                                },
                              },
                            ]}
                          />
                        </div>
                      </h2>
                      <FrontPage
                        data={pageOrderState.chapterIdToFrontPage?.[chapter.id]}
                        pageOrderDispatch={pageOrderDispatch}
                        chapter={chapter}
                        refetch={refetch}
                      />
                      <PageList
                        data={pageOrderState.chapterIdToPages?.[chapter.id] ?? []}
                        pageOrderDispatch={pageOrderDispatch}
                        refetch={refetch}
                        courseId={courseStructure.course.id}
                        chapter={chapter}
                      />
                    </Centered>
                  </div>
                </BreakFromCentered>
              )
            })}

        <Button
          variant="primary"
          size="medium"
          onClick={() => setShowEditChapterForm(!showEditChapterForm)}
        >
          {t("button-text-new-chapter")}
        </Button>

        <ChapterFormDialog
          open={showEditChapterForm}
          onClose={() => {
            setChapterBeingEdited(null)
            setShowEditChapterForm(false)
          }}
          courseId={courseStructure.course.id}
          onSubmitForm={handleCreateChapter}
          chapterNumber={chapterBeingEdited?.chapter_number ?? (maxPart ?? 0) + 1}
          initialData={chapterBeingEdited}
          newRecord={!chapterBeingEdited}
          courseModule={courseStructure.modules.find((m) =>
            chapterBeingEdited
              ? m.id === chapterBeingEdited.course_module_id
              : m.name === null || m.name === undefined,
          )}
          chapterUnlockRule={
            courseStructure.course.chapter_locking_enabled
              ? courseStructure.course.chapter_unlock_rule
              : null
          }
        />

        {chapterBeingEdited && (
          <ChapterImageDialog
            open={showEditImageModal}
            onClose={() => {
              setChapterBeingEdited(null)
              setShowEditImageModal(false)
            }}
            chapter={chapterBeingEdited}
            onChapterUpdated={() => refetch()}
          />
        )}
      </div>
      <DebugModal data={courseStructure} />

      <div
        className={css`
          background: #f7f8f9;
          width: 100%;
          padding: 1rem;
          color: #4c5868;
          margin-top: 3rem;

          .header {
            margin-bottom: 0.5rem;
            font-weight: 500;
            font-size: 1.25rem;

            svg {
              margin-right: 0.4rem;
            }
          }

          p {
            margin-bottom: 1rem;
          }
        `}
      >
        <span className="header">
          <BlockProhibited size={18} weight="bold" color="#4C5868" />
          {t("partners-section-heading")}
        </span>
        <p>{t("partners-section-text")}</p>
        <button
          className={css`
            background: ${baseTheme.colors.gray[100]};
            padding: 8px 20px;
            color: ${baseTheme.colors.gray[700]};
            cursor: pointer;
            width: auto;
            border: none;
          `}
          onClick={openEditor}
        >
          {t("partners-section-button-text")}
        </button>
      </div>

      <BottomPanel
        title={t("message-do-you-want-to-save-the-changes-to-the-page-ordering")}
        show={pageOrderState.unsavedChanges}
        leftButtonText={t("button-text-save")}
        onClickLeft={() => {
          postNewPageOrderingMutation.mutate()
        }}
        rightButtonText={t("button-reset")}
        onClickRight={() => {
          pageOrderDispatch({ type: "setData", payload: courseStructure })
        }}
      />
      <BottomPanel
        title={t("message-do-you-want-to-save-the-changes-to-the-chapter-ordering")}
        show={pageOrderState.unsavedChapterChanges}
        leftButtonText={t("button-text-save")}
        onClickLeft={() => {
          postNewChapterOrderingMutation.mutate()
        }}
        rightButtonText={t("button-reset")}
        onClickRight={() => {
          pageOrderDispatch({ type: "setData", payload: courseStructure })
        }}
      />
    </>
  )
}

export default ManageCourseStructure
