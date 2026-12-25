"use client"

import { useQuery } from "@tanstack/react-query"
import React from "react"
import { useTranslation } from "react-i18next"

import { ZonedTimestamp } from "@/components/credit-registration/ZonedTimestamp"
import { LTI_NS } from "@/components/lti/constants"
import distinctNames from "@/components/lti/distinctNames"
import ScoreLinkActions from "@/components/lti/scores/ScoreLinkActions"
import { lineItemText } from "@/components/lti/scores/scoreTexts"
import {
  getExamLtiPublicationsOptions,
  getExamLtiScoresOptions,
  getExamOptions,
} from "@/generated/api/@tanstack/react-query.generated"
import type { ExamLink, ExamLtiScore } from "@/generated/api/types.generated"
import { ErrorNotice, Notice, SectionCard } from "@/shared-module/components"

import ExamScoreTable from "./ExamScoreTable"

interface ExamLtiGradesSectionProps {
  examId: string
}

interface LinkScoresProps {
  link: ExamLink
  name: string
  scores: ExamLtiScore[]
  onChange: () => Promise<unknown>
}

const LinkScores: React.FC<LinkScoresProps> = ({ link, name, scores, onChange }) => {
  const { t } = useTranslation(LTI_NS)
  const isStopped = Boolean(link.scores_stopped_at)
  const problem = lineItemText(link)
  return (
    <SectionCard title={name} headingLevel={3}>
      <p>{link.is_sending ? t("grade-sync-on") : t("grade-sync-off")}</p>
      {link.is_sending && (
        <>
          {link.scores_stopped_at ? (
            <p>
              {t("score-stop-stopped")}: <ZonedTimestamp at={link.scores_stopped_at} />
            </p>
          ) : (
            problem && <p>{t(problem)}</p>
          )}
          <ScoreLinkActions link={link} name={name} onChange={onChange} />
        </>
      )}
      <ExamScoreTable
        scores={scores}
        isStopped={isStopped}
        caption={t("grade-sync-table-caption", { platform: name })}
        canResend={link.is_sending && !isStopped}
        onResent={onChange}
      />
    </SectionCard>
  )
}

/** Shows nothing for an exam that is on no platform. */
const ExamLtiGradesSection: React.FC<ExamLtiGradesSectionProps> = ({ examId }) => {
  const { t } = useTranslation(LTI_NS)
  const exam = useQuery(getExamOptions({ path: { id: examId } }))
  const publications = useQuery(getExamLtiPublicationsOptions({ path: { exam_id: examId } }))
  const scores = useQuery(getExamLtiScoresOptions({ path: { exam_id: examId } }))

  const error = publications.error ?? scores.error ?? exam.error
  if (error) {
    return <ErrorNotice error={error} />
  }
  if (!exam.data || !publications.data || !scores.data) {
    return null
  }

  const { links, scores: learnerScores } = scores.data
  // The backend leaves out `grade_sync` when the exam is not published to the platform.
  const published = publications.data.platforms.filter(
    ({ grade_sync }) => grade_sync !== null && grade_sync !== undefined,
  )
  if (published.length === 0 && links.length === 0) {
    return null
  }
  const unopened = published.filter(
    ({ registration_id }) => !links.some((link) => link.registration_id === registration_id),
  )

  return (
    <SectionCard title={t("grade-sync-title")}>
      <p>
        {exam.data.grade_manually
          ? t("grade-sync-description-manual")
          : t("grade-sync-description-automatic")}
      </p>
      {!exam.data.ends_at && published.some((platform) => platform.grade_sync) && (
        <Notice tone="warning" title={t("grade-sync-no-end-title")}>
          {t("grade-sync-no-end-body")}
        </Notice>
      )}
      {/* Several activities of a platform can link to the exam. */}
      {distinctNames(
        links,
        (link) =>
          [link.platform_name, link.context_title, link.link_title].filter(Boolean).join(", "),
        (name, number) => t("numbered-name", { name, number }),
      ).map(({ item: link, name }) => (
        <LinkScores
          key={link.resource_link_id}
          link={link}
          name={name}
          scores={learnerScores.filter((score) => score.resource_link_id === link.resource_link_id)}
          onChange={() => scores.refetch()}
        />
      ))}
      {distinctNames(
        unopened,
        (platform) => platform.name,
        (name, number) => t("numbered-name", { name, number }),
      ).map(({ item: platform, name }) => (
        <SectionCard key={platform.registration_id} title={name} headingLevel={3}>
          <p>{platform.grade_sync ? t("grade-sync-on") : t("grade-sync-off")}</p>
          <p>{t("grade-sync-no-learners")}</p>
        </SectionCard>
      ))}
    </SectionCard>
  )
}

export default ExamLtiGradesSection
