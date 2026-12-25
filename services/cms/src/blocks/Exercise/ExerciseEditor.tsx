"use client"

import { css } from "@emotion/css"
import styled from "@emotion/styled"
import { useQuery } from "@tanstack/react-query"
import { useBlockProps } from "@wordpress/block-editor"
import { useContext } from "react"

import { getCmsCourseExerciseNumbersOptions } from "@/generated/api/@tanstack/react-query.generated"
import BreakFromCentered from "@/shared-module/common/components/Centering/BreakFromCentered"
import Centered from "@/shared-module/common/components/Centering/Centered"
import { baseTheme, primaryFont, typography } from "@/shared-module/common/styles"
import { exerciseNumberLabel } from "@/shared-module/common/utils/exerciseNumbers"
import { Button } from "@/shared-module/components"
import RegisteredInnerBlocks from "@/utils/Gutenberg/RegisteredInnerBlocks"
import type { BlockEditProps } from "@/utils/Gutenberg/types"
import { useTranslation } from "@/utils/useCmsTranslation"

import type { ExerciseAttributes } from "."
import CourseContext from "../../contexts/CourseContext"
import { EditorContentDispatch } from "../../contexts/EditorContentContext"
import ExerciseBlockContext from "../../contexts/ExerciseBlockContext"
import breakFromCenteredProps from "../../utils/breakfromCenteredProps"

const ExerciseEditorCard = styled.div`
  padding: 2rem 1rem;
  margin-top: 3rem;
  margin-bottom: 3rem;
  margin-left: 0;
  margin-right: 0;
`

const ExerciseEditor: React.FC<React.PropsWithChildren<BlockEditProps<ExerciseAttributes>>> = ({
  attributes,
  clientId,
  setAttributes,
}) => {
  const dispatch = useContext(EditorContentDispatch)
  const courseId = useContext(CourseContext)?.courseId
  const numbersQuery = useQuery({
    ...getCmsCourseExerciseNumbersOptions({ path: { course_id: courseId ?? "" } }),
    enabled: Boolean(courseId),
  })
  // Numbers come from the saved material, so a new or moved exercise shows its number after saving.
  const exerciseNumber = exerciseNumberLabel(numbersQuery.data, attributes.id)

  const { t } = useTranslation()
  const blockProps = useBlockProps()

  const handleAddNewSlide = () => {
    dispatch({ type: "addExerciseSlide", payload: { clientId } })
  }

  return (
    <ExerciseBlockContext.Provider value={{ attributes, setAttributes }}>
      <div {...blockProps}>
        <BreakFromCentered {...breakFromCenteredProps}>
          <div
            className={css`
              background-color: ${baseTheme.colors.clear[100]};
            `}
          >
            <Centered variant="narrow">
              <ExerciseEditorCard id={attributes.id}>
                <div
                  className={css`
                    font-family: ${primaryFont};
                    font-size: ${typography.h4};
                    color: ${baseTheme.colors.gray[500]};
                    font-weight: bold;
                    margin-bottom: 1.5rem;
                  `}
                >
                  {exerciseNumber
                    ? t("exercise-title-with-number", { number: exerciseNumber })
                    : t("exercise-title")}
                </div>

                <RegisteredInnerBlocks />

                {!attributes.uses_lti_tool && (
                  <div>
                    <Button variant="secondary" size="medium" onClick={handleAddNewSlide}>
                      {t("add-slide")}
                    </Button>
                  </div>
                )}
                <div
                  className={css`
                    margin-top: 1rem;
                  `}
                ></div>
              </ExerciseEditorCard>
            </Centered>
          </div>
        </BreakFromCentered>
      </div>
    </ExerciseBlockContext.Provider>
  )
}

export default ExerciseEditor
