"use client"

import { css, cx } from "@emotion/css"
import styled from "@emotion/styled"
import { PencilBox, Trash, XmarkCircle } from "@vectopus/atlas-icons-react"
import { useBlockProps } from "@wordpress/block-editor"
import { useMergeRefs } from "@wordpress/compose"
import React, { useContext, useState } from "react"

import ExerciseServiceBadges from "@/components/ExerciseServiceBadges"
import { useLtiEnabled } from "@/components/lti/useLtiEnabled"
import { useLtiTranslation } from "@/components/lti/useLtiTranslation"
import BreakFromCentered from "@/shared-module/common/components/Centering/BreakFromCentered"
import Centered from "@/shared-module/common/components/Centering/Centered"
import DebugModal from "@/shared-module/common/components/DebugModal"
import { baseTheme, primaryFont, typography } from "@/shared-module/common/styles"
import { LTI_TOOL_EXERCISE_TYPE } from "@/shared-module/common/utils/ltiExercise"
import { includeIf } from "@/shared-module/common/utils/nullability"
import { ErrorNotice } from "@/shared-module/components"
import { QueryResult } from "@/shared-module/components/components/queryResult/QueryResult"
import RegisteredInnerBlocks from "@/utils/Gutenberg/RegisteredInnerBlocks"
import type { BlockEditProps } from "@/utils/Gutenberg/types"
import { useTranslation } from "@/utils/useCmsTranslation"

import { EditorContentDispatch } from "../../../contexts/EditorContentContext"
import useAllExerciseServices from "../../../hooks/useAllExerciseServices"
import { gutenbergControlsVisible } from "../../../styles/EditorStyles"
import breakFromCenteredProps from "../../../utils/breakfromCenteredProps"
import ChooseExerciseTaskType from "./ChooseExerciseTaskType"
import ExerciseTaskIFrameEditor from "./IFrameEditor"
import LtiToolChoice from "./LtiToolChoice"
import LtiToolTaskEditor from "./LtiToolTaskEditor"
import { useTabKeyContainment } from "./useTabKeyContainment"

const ExerciseTaskEditorCard = styled.div`
  padding: 2rem 0;
  margin-bottom: 2rem;
`

const svgSquare = css`
  align-items: center;
  display: flex;
  flex: 0 0 4rem;
  height: 4rem;
  justify-content: center;
`

const iconButton = css`
  border: 0;
  padding: 0;
  cursor: pointer;
  font: inherit;
`

const gray400WithHover = css`
  background-color: ${baseTheme.colors.gray[200]};

  :hover {
    filter: brightness(92%) contrast(110%);
  }
`

const gray500WithHover = css`
  background-color: ${baseTheme.colors.gray[300]};

  :hover {
    filter: brightness(92%) contrast(110%);
  }
`

const assignmentBox = css`
  padding: 1rem;
  border: 1px solid ${baseTheme.colors.gray[200]};
  border-radius: 2px;
  margin-bottom: 2rem;
  /* Gutenberg pins the inner block appender to the bottom right of the nearest positioned
   * ancestor. Without this it anchors to the whole exercise task block instead of this box. */
  position: relative;

  /* The label is editor chrome, but it renders inside the canvas, so it otherwise picks up the
   * course material heading metrics and opens a 1.5rem gap above itself. Direct child only, or it
   * would restyle core/heading blocks the teacher adds to the assignment. */
  > h3 {
    margin: 0 0 0.75rem;
    font-size: ${typography.h6};
  }

  .block-editor-block-list__layout > *:first-child {
    margin-top: 0;
  }

  /* An appender flush against bottom: 0 sits on the border. Not applied to the empty state, where
   * upstream puts the appender back in flow next to its placeholder. */
  .block-list-appender:not(:only-child) {
    bottom: 0.5rem;
    right: 0.5rem;
  }
`

export interface ExerciseTaskAttributes {
  id: string
  exercise_type: string
  private_spec: string | null
  /**
   * Host file ids the private spec references, as the exercise service declared them. Round-tripped
   * so a save keeps them: they are what stops the files being reclaimed as abandoned uploads.
   */
  private_spec_files: string[]
  /** The repository exercise the exercise service reported the spec is built on. */
  repository_exercise_id: string | null
  show_editor: boolean
  order_number: number
}

const ExerciseTaskEditor: React.FC<
  React.PropsWithChildren<BlockEditProps<ExerciseTaskAttributes>>
> = ({ attributes, clientId, setAttributes }) => {
  const dispatch = useContext(EditorContentDispatch)

  const exerciseServicesQuery = useAllExerciseServices()
  const blockProps = useBlockProps()
  const tabContainmentRef = useTabKeyContainment()
  const mergedRef = useMergeRefs([blockProps.ref, tabContainmentRef])

  // Updated on the first render or when we collapse the editor. We use this to prevent posting the existing state back to the iframe when the iframe's internal state is updated. (The iframe input and output types are the same in this case.)
  const [privateSpecToPostToIframe, setPrivateSpecToPostToIframe] = useState(
    attributes.private_spec,
  )
  const { t } = useTranslation()
  const lti = useLtiTranslation()
  const isLtiTool = attributes.exercise_type === LTI_TOOL_EXERCISE_TYPE
  const { isEnabled: isLtiEnabled, isLoading: isLtiLoading } = useLtiEnabled()
  const title = isLtiTool && isLtiEnabled ? lti.t("exercise-external-tool") : t("task")

  const handleDeleteTask = () => {
    dispatch({ type: "deleteExerciseTask", payload: { clientId } })
  }

  const toggleEditor = () => {
    setAttributes({ show_editor: !attributes.show_editor })
    setPrivateSpecToPostToIframe(attributes.private_spec)
  }

  const renderEditor = (exerciseServices: NonNullable<typeof exerciseServicesQuery.data>) => {
    const exerciseType = attributes.exercise_type
    const exerciseService = exerciseServices.find((o) => o.slug === exerciseType)
    const url = exerciseService?.public_iframe_url

    if (exerciseType && !url && !isLtiTool) {
      return (
        <>
          <ErrorNotice
            error={t("error-cannot-render-editor-for-exercise-service-x", {
              slug: exerciseType,
            })}
          />
          <DebugModal data={exerciseServices} />
        </>
      )
    }

    return (
      <div id={attributes.id}>
        <div>
          <div
            className={css`
              align-items: stretch;
              display: flex;
              flex-direction: row;
            `}
          >
            <div
              className={css`
                align-items: center;
                background-color: ${baseTheme.colors.gray[100]};
                display: flex;
                flex: 1;
                font-family: ${primaryFont};
                font-size: ${typography.paragraph};
                padding: 0 1rem;
                border-radius: 2px;
              `}
            >
              {title}
              {exerciseService && <ExerciseServiceBadges exerciseService={exerciseService} />}
            </div>
            <button
              type="button"
              data-exercise-task-edit=""
              className={cx(svgSquare, iconButton, gray500WithHover)}
              onClick={toggleEditor}
              aria-label={t("edit-task")}
              aria-expanded={attributes.show_editor}
            >
              {attributes.show_editor ? (
                <XmarkCircle
                  size={16}
                  className={css`
                    color: ${baseTheme.colors.gray[700]};
                    margin: 1.5rem;
                  `}
                />
              ) : (
                <PencilBox
                  size={16}
                  className={css`
                    color: ${baseTheme.colors.gray[700]};
                    margin: 1.5rem;
                  `}
                />
              )}
            </button>
            {!isLtiTool && (
              <button
                type="button"
                className={cx(svgSquare, iconButton, gray400WithHover)}
                onClick={handleDeleteTask}
                aria-label={t("delete-task")}
              >
                <Trash
                  size={16}
                  className={css`
                    color: ${baseTheme.colors.gray[700]};
                    margin: 1.5rem;
                  `}
                />
              </button>
            )}
          </div>
        </div>
        {attributes.show_editor ? (
          <BreakFromCentered {...breakFromCenteredProps}>
            <div
              className={css`
                background-color: white;
              `}
            >
              <Centered variant="narrow">
                <ExerciseTaskEditorCard>
                  <div
                    // Compose with cx, never by interpolating these class names into a css
                    // template: emotion inlines the class's raw registered string, label marker
                    // included, which can corrupt the surrounding CSS and silently drop the rules.
                    className={cx(assignmentBox, gutenbergControlsVisible)}
                  >
                    <h3>{t("title-assignment")}</h3>
                    <RegisteredInnerBlocks />
                  </div>
                  {isLtiTool && !isLtiEnabled ? (
                    !isLtiLoading && <p>{t("unsupported-block-placeholder-explanation")}</p>
                  ) : isLtiTool ? (
                    <LtiToolTaskEditor
                      privateSpec={attributes.private_spec}
                      onPrivateSpecChange={(privateSpec) =>
                        setAttributes({ private_spec: privateSpec })
                      }
                    />
                  ) : !exerciseType ? (
                    <>
                      <ChooseExerciseTaskType
                        onChooseItem={(x) => setAttributes({ exercise_type: x.slug })}
                      />
                      <LtiToolChoice
                        taskClientId={clientId}
                        onChoose={() => setAttributes({ exercise_type: LTI_TOOL_EXERCISE_TYPE })}
                      />
                    </>
                  ) : (
                    <ExerciseTaskIFrameEditor
                      exerciseServiceSlug={exerciseType}
                      exerciseTaskId={attributes.id}
                      onPrivateSpecChange={(privateSpec, specFiles, repositoryExerciseId) =>
                        setAttributes({
                          private_spec: privateSpec,
                          ...includeIf(specFiles !== undefined, { private_spec_files: specFiles }),
                          ...includeIf(repositoryExerciseId !== undefined, {
                            repository_exercise_id: repositoryExerciseId,
                          }),
                        })
                      }
                      privateSpec={privateSpecToPostToIframe}
                      url={url}
                    />
                  )}
                </ExerciseTaskEditorCard>
              </Centered>
            </div>
          </BreakFromCentered>
        ) : null}
      </div>
    )
  }

  return (
    <div {...blockProps} ref={mergedRef}>
      <QueryResult query={exerciseServicesQuery} treatEmptyAsData>
        {(exerciseServices) => renderEditor(exerciseServices)}
      </QueryResult>
    </div>
  )
}

export default ExerciseTaskEditor
