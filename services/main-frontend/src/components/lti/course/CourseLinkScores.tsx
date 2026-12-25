"use client"

import { css } from "@emotion/css"
import { useQuery, useQueryClient } from "@tanstack/react-query"
import React from "react"
import { useTranslation } from "react-i18next"

import { ZonedTimestamp } from "@/components/credit-registration/ZonedTimestamp"
import { LTI_NS } from "@/components/lti/constants"
import distinctNames from "@/components/lti/distinctNames"
import ScoreLinkActions from "@/components/lti/scores/ScoreLinkActions"
import { failureText, lineItemText } from "@/components/lti/scores/scoreTexts"
import {
  getCourseLtiLinkScoresOptions,
  getCourseLtiPublicationsOptions,
} from "@/generated/api/@tanstack/react-query.generated"
import type {
  CourseLinkScores as LinkScores,
  CoursePublicationPlatform,
} from "@/generated/api/types.generated"
import { isAppApiError } from "@/shared-module/common/errors/AppApiError"
import useLanguageName from "@/shared-module/common/hooks/useLanguageName"
import { Notice, QueryResult, SectionCard, Table } from "@/shared-module/components"

const FORBIDDEN = 403
const COLUMN = {
  content: "content",
  platform: "platform",
  waiting: "waiting",
  failed: "failed",
  state: "state",
} as const

const stateCss = css`
  display: block;
`

const contextCss = css`
  display: block;
  color: var(--color-gray-600);
  overflow-wrap: anywhere;
`

interface CourseLinkScoresProps {
  courseId: string
}

/** What the link opens, named as in the content picker. */
const useContentName = () => {
  const { t } = useTranslation(LTI_NS)
  const languageName = useLanguageName()
  return ({ kind, title, chapter_number, language_code }: LinkScores): string => {
    const names = {
      course: () => t("picker-whole-course", { course: title }),
      chapter: () => t("picker-chapter", { number: chapter_number, title }),
      page: () => t("course-score-page", { title }),
      exercise: () => t("picker-exercise", { title }),
    }
    const name = names[kind]()
    return language_code
      ? t("course-score-in-language", { name, language: languageName(language_code) })
      : name
  }
}

/** Why scores of the link are not sent, if they are not. */
const LinkState: React.FC<{ link: LinkScores }> = ({ link }) => {
  const { t } = useTranslation(LTI_NS)
  if (link.scores_stopped_at) {
    return (
      <span className={stateCss}>
        {t("score-stop-stopped")}: <ZonedTimestamp at={link.scores_stopped_at} />
      </span>
    )
  }
  const problem = lineItemText(link)
  const failure = failureText(link, true)
  return (
    <>
      {problem && <span className={stateCss}>{t(problem)}</span>}
      {failure && (
        <span className={stateCss}>
          {t("course-score-latest-failure", { reason: t(failure), detail: link.last_error })}
        </span>
      )}
    </>
  )
}

interface LinkTableProps {
  links: LinkScores[]
  onChange: () => Promise<unknown>
}

const LinkTable: React.FC<LinkTableProps> = ({ links, onChange }) => {
  const { t } = useTranslation(LTI_NS)
  const contentName = useContentName()
  // Several activities of a platform can link to the same content.
  const rows = distinctNames(
    links,
    (link) =>
      [contentName(link), link.platform_name, link.context_title, link.link_title]
        .filter(Boolean)
        .join(", "),
    (name, number) => t("numbered-name", { name, number }),
  )

  return (
    <Table
      caption={t("grade-sync-title")}
      responsive="stack"
      rowKey={(row) => row.item.resource_link_id}
      rows={rows}
      emptyState={t("course-score-no-links")}
      columns={[
        {
          id: COLUMN.content,
          header: t("course-score-content"),
          meta: { minWidth: "12rem", grow: true },
          cell: ({ row: { original: row } }) => contentName(row.item),
        },
        {
          id: COLUMN.platform,
          header: t("common-platform"),
          meta: { minWidth: "10rem" },
          cell: ({ row: { original: row } }) => (
            <span>
              {row.item.platform_name}
              {row.item.context_title && (
                <span className={contextCss}>{row.item.context_title}</span>
              )}
              {row.item.link_title && <span className={contextCss}>{row.item.link_title}</span>}
            </span>
          ),
        },
        {
          id: COLUMN.waiting,
          header: t("grade-sync-state-waiting"),
          cell: ({ row: { original: row } }) => row.item.waiting_learners,
        },
        {
          id: COLUMN.failed,
          header: t("grade-sync-state-failed"),
          cell: ({ row: { original: row } }) => row.item.failed_learners,
        },
        {
          id: COLUMN.state,
          header: t("common-state"),
          meta: { minWidth: "12rem" },
          cell: ({ row: { original: row } }) => (
            <>
              <LinkState link={row.item} />
              <ScoreLinkActions link={row.item} name={row.name} onChange={onChange} />
            </>
          ),
        },
      ]}
    />
  )
}

const Links: React.FC<CourseLinkScoresProps> = ({ courseId }) => {
  const { t } = useTranslation(LTI_NS)
  const queryClient = useQueryClient()
  const links = useQuery(getCourseLtiLinkScoresOptions({ path: { course_id: courseId } }))

  if (isAppApiError(links.error) && links.error.status === FORBIDDEN) {
    return <Notice tone="info" title={t("course-score-forbidden")} />
  }
  const onChange = () =>
    Promise.all([
      links.refetch(),
      // Counts the links that lack a column, without the stopped ones.
      queryClient.invalidateQueries({
        queryKey: getCourseLtiPublicationsOptions({ path: { course_id: courseId } }).queryKey,
      }),
    ])
  return (
    <QueryResult query={links} treatEmptyAsData>
      {(data) => <LinkTable links={data} onChange={onChange} />}
    </QueryResult>
  )
}

/** Scores waiting or given up on the links to the course, for sending them again. Shows nothing for a
 * course whose scores go to no platform. */
const CourseLinkScores: React.FC<
  CourseLinkScoresProps & { platforms: CoursePublicationPlatform[] }
> = ({ courseId, platforms }) => {
  const { t } = useTranslation(LTI_NS)
  const sending = platforms
    .filter((platform) => platform.grade_sync)
    .map((platform) => platform.registration_id)
  if (sending.length === 0) {
    return null
  }

  return (
    <SectionCard title={t("grade-sync-title")}>
      <p>{t("course-score-description")}</p>
      {/* Mounted again, and so fetched again, when sending is turned on or off for a platform. */}
      <Links key={sending.join()} courseId={courseId} />
    </SectionCard>
  )
}

export default CourseLinkScores
