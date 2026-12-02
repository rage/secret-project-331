import { css, cx } from "@emotion/css"
import React, { useEffect, useId, useMemo } from "react"
import { useForm } from "react-hook-form"
import { Trans, useTranslation } from "react-i18next"

import { Button } from "@/shared-module/components/components/Button"
import { DescriptionList } from "@/shared-module/components/components/DescriptionList"
import { LoadingRegion } from "@/shared-module/components/components/LoadingRegion"
import { Radio } from "@/shared-module/components/components/Radio"
import { RadioGroup } from "@/shared-module/components/components/RadioGroup"
import { TextField } from "@/shared-module/components/components/TextField"
import type { RepositoryExercise } from "@/util/exerciseServiceApi"
import type { ExerciseEditorState, ExerciseIframeState, PrivateSpec } from "@/util/stateInterfaces"

import { linkCss, sectionHeadingCss } from "./sectionStyles"

const EDITOR_ANSWER = "editor"
const BROWSER_ANSWER = "browser"

/** Only Python exercises can be solved in the browser, whose tests run in Pyodide. */
const BROWSER_PLUGIN = "python3"

const leadCss = css`
  margin: 0 0 var(--space-4);
`

const mutedCss = css`
  font-size: var(--font-size-1);
  color: var(--color-gray-600);
  overflow-wrap: anywhere;
`

const filterCss = css`
  margin-bottom: var(--space-4-5);
`

const partCss = css`
  & + & {
    margin-top: var(--space-4-5);
  }
`

const partHeadingCss = css`
  margin: 0 0 var(--space-2);
  font-size: var(--font-size-2);
  font-weight: 600;
  color: var(--color-gray-700);
`

const exerciseListCss = css`
  margin: 0;
  padding: 0;
  list-style: none;
  border-top: 1px solid var(--color-clear-300);
`

const exerciseRowCss = css`
  display: flex;
  align-items: center;
  gap: var(--space-3);
  padding: var(--space-3) 0;
  border-bottom: 1px solid var(--color-clear-300);
`

const exerciseNameCss = css`
  display: grid;
  gap: var(--space-1);
  flex: 1 1 auto;
  min-width: 0;
  overflow-wrap: anywhere;
`

const selectedDetailsCss = css`
  margin: var(--space-3) 0 var(--space-4-5);
`

const saveNoteCss = css`
  margin: var(--space-3-5) 0 var(--space-4-5);
`

interface Props {
  state: ExerciseEditorState
  setState: (updater: (state: ExerciseIframeState | null) => ExerciseIframeState | null) => void
  requestRepositoryExercises: () => void
}

/** Exercises matching `filter` in their part, name or repository, grouped by part in part order. */
export function groupByPart(
  exercises: RepositoryExercise[],
  filter: string,
): [part: string, exercises: RepositoryExercise[]][] {
  const needle = filter.trim().toLowerCase()
  const parts = new Map<string, RepositoryExercise[]>()
  for (const exercise of exercises) {
    const haystack = `${exercise.part} ${exercise.name} ${exercise.repository_url}`.toLowerCase()
    if (needle === "" || haystack.includes(needle)) {
      parts.set(exercise.part, [...(parts.get(exercise.part) ?? []), exercise])
    }
  }
  return [...parts.entries()]
    .toSorted(([a], [b]) => a.localeCompare(b, undefined, { numeric: true }))
    .map(([part, inPart]) => [
      part,
      inPart.toSorted((a, b) => a.name.localeCompare(b.name, undefined, { numeric: true })),
    ])
}

/**
 * The tmc-langs plugin the exercise service found the exercise to use, or null when the repository
 * has not been synced since the service started reporting it.
 */
export function exercisePlugin(exercise: RepositoryExercise): string | null {
  const details = exercise.details
  return typeof details === "object" &&
    details !== null &&
    "plugin" in details &&
    typeof details.plugin === "string"
    ? details.plugin
    : null
}

/**
 * Where a newly picked exercise is solved: in the browser when it can be, since that needs nothing
 * installed. An exercise whose plugin is not known yet stays in Visual Studio Code.
 */
export function defaultAnswerType(exercise: RepositoryExercise): PrivateSpec["type"] {
  return exercisePlugin(exercise) === BROWSER_PLUGIN ? BROWSER_ANSWER : EDITOR_ANSWER
}

const RepositoryLink: React.FC<{ url: string; children?: React.ReactNode }> = ({
  url,
  children,
}) => (
  <a className={linkCss} href={url} target="_blank" rel="noopener noreferrer">
    {children ?? url}
  </a>
)

const ExerciseRow: React.FC<{
  exercise: RepositoryExercise
  onSelect: (exercise: RepositoryExercise) => void
}> = ({ exercise, onSelect }) => {
  const { t } = useTranslation()
  const nameId = useId()
  const plugin = exercisePlugin(exercise)
  return (
    <li className={exerciseRowCss}>
      <span className={exerciseNameCss}>
        <span id={nameId}>{exercise.name}</span>
        {/* Only the exception is marked: in a Python course every row would say the same. */}
        {plugin !== null && plugin !== BROWSER_PLUGIN && (
          <span className={mutedCss}>{t("vscode-only")}</span>
        )}
      </span>
      <Button
        variant="tertiary"
        size="medium"
        onPress={() => onSelect(exercise)}
        aria-describedby={nameId}
      >
        {t("select")}
      </Button>
    </li>
  )
}

interface PickerProps {
  repositoryExercises: RepositoryExercise[]
  onSelect: (exercise: RepositoryExercise) => void
}

const RepositoryExercisePicker: React.FC<PickerProps> = ({ repositoryExercises, onSelect }) => {
  const { t } = useTranslation()
  const { control, watch } = useForm<{ filter: string }>({ defaultValues: { filter: "" } })
  const filter = watch("filter")
  const groups = useMemo(
    () => groupByPart(repositoryExercises, filter),
    [repositoryExercises, filter],
  )
  const repositoryUrls = useMemo(
    () => [...new Set(repositoryExercises.map((exercise) => exercise.repository_url))],
    [repositoryExercises],
  )
  if (repositoryExercises.length === 0) {
    return <p className={leadCss}>{t("no-repository-exercises-found")}</p>
  }
  return (
    <>
      <h3 className={sectionHeadingCss}>{t("select-repository-exercise")}</h3>
      {repositoryUrls.map((url) => (
        <p key={url} className={cx(leadCss, mutedCss)}>
          <Trans
            i18nKey="repository-with-link"
            values={{ url }}
            components={{ link: <RepositoryLink url={url} /> }}
          />
        </p>
      ))}
      <TextField
        className={filterCss}
        name="filter"
        control={control}
        label={t("filter-repository-exercises")}
      />
      {groups.length === 0 && <p className={mutedCss}>{t("no-matching-repository-exercises")}</p>}
      {groups.map(([part, exercises]) => (
        <section key={part} className={partCss}>
          <h4 className={partHeadingCss}>{part}</h4>
          <ul className={exerciseListCss}>
            {exercises.map((exercise) => (
              <ExerciseRow key={exercise.id} exercise={exercise} onSelect={onSelect} />
            ))}
          </ul>
        </section>
      ))}
    </>
  )
}

interface SelectedExerciseProps {
  privateSpec: PrivateSpec
  /** The host's listing, which carries the current details; the spec's copy may predate them. */
  repositoryExercises: RepositoryExercise[] | null
  onAnswerTypeChange: (type: PrivateSpec["type"]) => void
  onSelectAnother: () => void
}

const SelectedExercise: React.FC<SelectedExerciseProps> = ({
  privateSpec,
  repositoryExercises,
  onAnswerTypeChange,
  onSelectAnother,
}) => {
  const { t } = useTranslation()
  const repositoryExercise = privateSpec.repository_exercise
  const { control, watch, setValue } = useForm<{ answerType: PrivateSpec["type"] }>({
    defaultValues: { answerType: privateSpec.type },
  })
  // Only the student's own choice is written back; a spec change from outside updates the radio.
  useEffect(() => {
    const subscription = watch((values, { name, type }) => {
      if (name === "answerType" && type === "change" && values.answerType !== undefined) {
        onAnswerTypeChange(values.answerType)
      }
    })
    return () => subscription.unsubscribe()
  }, [watch, onAnswerTypeChange])
  useEffect(() => {
    setValue("answerType", privateSpec.type)
  }, [privateSpec.type, setValue])

  const plugin = exercisePlugin(
    repositoryExercises?.find((exercise) => exercise.id === repositoryExercise.id) ??
      repositoryExercise,
  )
  const browserUnavailable = plugin !== null && plugin !== BROWSER_PLUGIN
  return (
    <>
      <h3 className={sectionHeadingCss}>{t("selected-repository-exercise")}</h3>
      <DescriptionList
        className={selectedDetailsCss}
        items={[
          { label: t("exercise"), value: repositoryExercise.name },
          {
            label: t("repository"),
            value: <RepositoryLink url={repositoryExercise.repository_url} />,
          },
        ]}
      />
      <RadioGroup name="answerType" control={control} label={t("where-students-solve")}>
        <Radio
          value={BROWSER_ANSWER}
          label={t("solve-in-browser")}
          description={
            browserUnavailable
              ? t("browser-unavailable-not-python")
              : t("solve-in-browser-description")
          }
          isDisabled={browserUnavailable && privateSpec.type !== BROWSER_ANSWER}
        />
        <Radio
          value={EDITOR_ANSWER}
          label={t("solve-in-vscode")}
          description={t("solve-in-vscode-description")}
        />
      </RadioGroup>
      <p className={cx(saveNoteCss, mutedCss)}>{t("choice-saved-with-page")}</p>
      <Button variant="secondary" size="medium" onPress={onSelectAnother}>
        {t("select-another-repository-exercise")}
      </Button>
    </>
  )
}

const ExerciseEditor: React.FC<React.PropsWithChildren<Props>> = ({
  state,
  setState,
  requestRepositoryExercises,
}) => {
  const { t } = useTranslation()

  // oxlint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => requestRepositoryExercises(), [])

  const setAnswerType = React.useCallback(
    (type: PrivateSpec["type"]) =>
      setState((old) =>
        old?.view_type === "exercise-editor" && old.private_spec
          ? { ...old, private_spec: { ...old.private_spec, type } }
          : old,
      ),
    [setState],
  )
  const pickExercise = (repositoryExercise: RepositoryExercise) =>
    setState((old) =>
      old
        ? {
            ...old,
            private_spec: {
              type: defaultAnswerType(repositoryExercise),
              repository_exercise: repositoryExercise,
            },
            picked_repository_exercise_id: repositoryExercise.id,
          }
        : null,
    )

  if (state.private_spec === null) {
    // null or undefined is still loading; [] is an empty listing
    if (state.repository_exercises === null || state.repository_exercises === undefined) {
      return <LoadingRegion label={t("loading-repository-exercises")} showLabel />
    }
    return (
      <RepositoryExercisePicker
        repositoryExercises={state.repository_exercises}
        onSelect={pickExercise}
      />
    )
  }
  return (
    <SelectedExercise
      key={state.private_spec.repository_exercise.id}
      privateSpec={state.private_spec}
      repositoryExercises={state.repository_exercises}
      onAnswerTypeChange={setAnswerType}
      onSelectAnother={() => setState((old) => (old ? { ...old, private_spec: null } : null))}
    />
  )
}

export default ExerciseEditor
