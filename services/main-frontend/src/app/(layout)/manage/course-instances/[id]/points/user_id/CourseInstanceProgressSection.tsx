"use client"

import { css } from "@emotion/css"
import styled from "@emotion/styled"
import { useTranslation } from "react-i18next"

import { useCourseInstanceProgress } from "@/hooks/useCourseInstanceProgress"
import { useCourseStructure } from "@/hooks/useCourseStructure"
import DebugModal from "@/shared-module/common/components/DebugModal"
import { baseTheme } from "@/shared-module/common/styles"
import {
  ErrorNotice,
  formatFraction,
  formatSharePercent,
  Meter,
  METER_KIND,
  QueryResults,
  TONE,
} from "@/shared-module/components"

const Section = styled.section`
  margin: 2rem 0;
`

const ModuleCard = styled.div`
  background: white;
  border: 1px solid ${baseTheme.colors.clear[200]};
  border-radius: 0.75rem;
  padding: 1.5rem;
  margin-bottom: 1.5rem;
  box-shadow: 0 0.125rem 0.25rem rgba(0, 0, 0, 0.05);
`

const ModuleHeader = styled.div`
  display: flex;
  justify-content: space-between;
  align-items: center;
  margin-bottom: 1.5rem;
  padding-bottom: 1rem;
  border-bottom: 1px solid ${baseTheme.colors.clear[200]};
`

const ModuleTitle = styled.h3`
  margin: 0;
  color: ${baseTheme.colors.gray[700]};
  font-size: 1.25rem;
  font-weight: 600;
`

const InfoGrid = styled.div`
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(15.625rem, 1fr));
  gap: 1.5rem;
`

const InfoItem = styled.div`
  display: flex;
  flex-direction: column;
  gap: 0.5rem;
  padding: 1rem;
  background: ${baseTheme.colors.clear[100]};
  border-radius: 0.5rem;
  border: 1px solid ${baseTheme.colors.clear[200]};
`

const Label = styled.span`
  color: ${baseTheme.colors.gray[500]};
  font-size: 0.875rem;
  font-weight: 500;
`

const Value = styled.span`
  color: ${baseTheme.colors.gray[700]};
  font-size: 1.125rem;
  font-weight: 600;
`

const ProgressValue = styled.span`
  color: ${baseTheme.colors.gray[700]};
  font-size: 0.875rem;
  font-weight: 500;
`

interface CourseInstanceProgressSectionProps {
  userId: string
  courseId: string
}

const CourseInstanceProgressSection: React.FC<CourseInstanceProgressSectionProps> = ({
  userId,
  courseId,
}) => {
  const { t, i18n } = useTranslation()
  const courseStructure = useCourseStructure(courseId)
  const courseInstanceProgresses = useCourseInstanceProgress(courseId, userId)

  const heading = (
    <h2
      className={css`
        margin-bottom: 1.5rem;
        color: ${baseTheme.colors.gray[700]};
        font-size: 1.75rem;
        font-weight: 600;
      `}
    >
      {t("label-progressing")}
    </h2>
  )

  return (
    <QueryResults
      queries={[courseInstanceProgresses, courseStructure] as const}
      emptyFallback={
        <Section>
          {heading}
          <p
            className={css`
              color: ${baseTheme.colors.gray[500]};
              font-size: 1rem;
              padding: 1.5rem;
              background: ${baseTheme.colors.clear[100]};
              border: 1px solid ${baseTheme.colors.clear[200]};
              border-radius: 0.5rem;
              text-align: center;
            `}
          >
            {t("no-data")}
          </p>
        </Section>
      }
      renderData={([courseInstanceProgressesData, courseStructureData]) => {
        if (!courseStructureData) {
          return <ErrorNotice error={new Error("Course structure not found")} />
        }

        const isSingleModule = courseInstanceProgressesData.length === 1

        return (
          <Section>
            {heading}
            {courseInstanceProgressesData.map((courseInstanceProgress) => {
              const courseModule = courseStructureData.modules.find(
                (cm) => cm.id === courseInstanceProgress.course_module_id,
              )
              const measures = [
                {
                  label: t("label-points"),
                  given: courseInstanceProgress.score_given,
                  max: courseInstanceProgress.score_maximum ?? 0,
                  required: courseInstanceProgress.score_required ?? null,
                },
                {
                  label: t("label-attempted-exercises"),
                  given: courseInstanceProgress.attempted_exercises ?? 0,
                  max: courseInstanceProgress.total_exercises ?? 0,
                  required: courseInstanceProgress.attempted_exercises_required ?? null,
                },
              ]

              return (
                <ModuleCard key={courseInstanceProgress.course_module_id}>
                  <ModuleHeader>
                    {!isSingleModule && (
                      <ModuleTitle>{courseModule?.name ?? t("default-module")}</ModuleTitle>
                    )}
                    <DebugModal data={courseInstanceProgress} variant="minimal" />
                  </ModuleHeader>
                  <InfoGrid>
                    {courseInstanceProgress.attempted_exercises_required !== null && (
                      <InfoItem>
                        <Label>{t("label-attempted-exercises-required")}</Label>
                        <Value>{courseInstanceProgress.attempted_exercises_required}</Value>
                      </InfoItem>
                    )}
                    {courseInstanceProgress.score_required !== null && (
                      <InfoItem>
                        <Label>{t("label-points-required")}</Label>
                        <Value>{courseInstanceProgress.score_required}</Value>
                      </InfoItem>
                    )}
                    {measures.map((measure) => (
                      <InfoItem key={measure.label}>
                        <Meter
                          kind={METER_KIND.PROGRESS}
                          tone={TONE.SUCCESS}
                          label={measure.label}
                          value={measure.given}
                          // A module without exercises still needs a range for the role.
                          maxValue={Math.max(measure.max, 1)}
                          threshold={measure.required}
                          valueLabel={formatFraction(measure.given, measure.max, i18n.language)}
                        />
                        <ProgressValue>
                          {formatSharePercent(
                            measure.given,
                            Math.max(measure.max, 1),
                            i18n.language,
                          )}
                        </ProgressValue>
                      </InfoItem>
                    ))}
                  </InfoGrid>
                </ModuleCard>
              )
            })}
          </Section>
        )
      }}
    />
  )
}

export default CourseInstanceProgressSection
