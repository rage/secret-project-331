"use client"

import { css } from "@emotion/css"
import React from "react"
import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"
import type {
  PickerChapter,
  PickerCourseContent,
  PickerExercise,
  PickerPage,
} from "@/generated/api/types.generated"
import { Button, Disclosure, Notice } from "@/shared-module/components"

import { type CourseNode, hasOverlap, targetsIn } from "./courseTree"
import { Choice, ChoiceGroup, type PickerMode } from "./PickerChoice"

const listCss = css`
  display: grid;
  gap: var(--space-3);
`

const nestedCss = css`
  ${listCss}
  padding-inline-start: var(--space-6);
`

const noteCss = css`
  margin: 0;
`

interface CourseChoicesProps extends PickerMode {
  title: string
  content: PickerCourseContent
  tree: CourseNode
  isPicked: (target: string) => boolean
  onPickAll: (targets: string[]) => void
}

/** Everything that can be picked in one language version of a course. */
export const CourseChoices: React.FC<CourseChoicesProps> = ({
  control,
  acceptsMultiple,
  title,
  content,
  tree,
  isPicked,
  onPickAll,
}) => {
  const { t } = useTranslation(LTI_NS)
  const mode = { control, acceptsMultiple }
  const chapterTargets = content.chapters.flatMap(({ target }) => target ?? [])
  const overlaps = acceptsMultiple && hasOverlap(tree, isPicked)

  return (
    <>
      <ChoiceGroup {...mode} label={t("picker-course-content", { course: title })}>
        {tree.target !== null && (
          <Choice
            {...mode}
            target={tree.target}
            label={t("picker-whole-course", { course: title })}
          />
        )}
        {acceptsMultiple && chapterTargets.length > 1 && (
          <div>
            <Button
              type="button"
              variant="secondary"
              size="small"
              onPress={() => onPickAll(chapterTargets)}
            >
              {t("picker-every-chapter")}
            </Button>
          </div>
        )}
        {content.chapters.map((chapter, index) => (
          <ChapterChoices
            key={chapter.chapter_number}
            {...mode}
            chapter={chapter}
            chosen={
              targetsIn(tree.children[index]?.children ?? []).filter((target) => isPicked(target))
                .length
            }
          />
        ))}
        {content.pages.length > 0 && (
          <Disclosure title={t("picker-other-pages")}>
            <PageChoices {...mode} pages={content.pages} />
          </Disclosure>
        )}
      </ChoiceGroup>
      <div role="status">
        {overlaps && (
          <Notice tone="warning" title={t("picker-overlap-title")}>
            {t("picker-overlap-body")}
          </Notice>
        )}
      </div>
    </>
  )
}

const ChapterChoices: React.FC<PickerMode & { chapter: PickerChapter; chosen: number }> = ({
  chapter,
  chosen,
  ...mode
}) => {
  const { t } = useTranslation(LTI_NS)
  const number = chapter.chapter_number
  const label = t("picker-chapter", { number, title: chapter.title })
  return (
    <div className={listCss}>
      {chapter.target ? (
        <Choice {...mode} target={chapter.target} label={label} />
      ) : (
        <div>
          <p className={noteCss}>{label}</p>
          <p className={noteCss}>{t("picker-no-front-page")}</p>
        </div>
      )}
      {chapter.exercises.length + chapter.pages.length > 0 && (
        <Disclosure
          title={t("picker-chapter-content", { number })}
          summary={
            mode.acceptsMultiple && chosen > 0 ? t("picker-chosen", { number: chosen }) : undefined
          }
        >
          <div className={listCss}>
            <ExerciseChoices {...mode} exercises={chapter.exercises} />
            <PageChoices {...mode} pages={chapter.pages} />
          </div>
        </Disclosure>
      )}
    </div>
  )
}

const PageChoices: React.FC<PickerMode & { pages: PickerPage[] }> = ({ pages, ...mode }) => (
  <div className={listCss}>
    {pages.map((page) => (
      <div key={page.target} className={listCss}>
        <Choice {...mode} target={page.target} label={page.title} />
        {page.exercises.length > 0 && (
          <div className={nestedCss}>
            <ExerciseChoices {...mode} exercises={page.exercises} />
          </div>
        )}
      </div>
    ))}
  </div>
)

const ExerciseChoices: React.FC<PickerMode & { exercises: PickerExercise[] }> = ({
  exercises,
  ...mode
}) => {
  const { t } = useTranslation(LTI_NS)
  return exercises.map(({ target, title }) => (
    <Choice key={target} {...mode} target={target} label={t("picker-exercise", { title })} />
  ))
}
