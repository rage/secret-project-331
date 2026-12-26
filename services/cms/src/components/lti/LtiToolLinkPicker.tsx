"use client"

import { css } from "@emotion/css"
import { useQuery, useQueryClient } from "@tanstack/react-query"
import React, { useState } from "react"
import { type Control, useForm, useWatch } from "react-hook-form"

import {
  createCmsLtiToolLinkMutation,
  getCmsLtiAvailableToolsOptions,
  getCmsLtiToolLinkOptions,
  updateCmsLtiToolLinkMutation,
} from "@/generated/api/@tanstack/react-query.generated"
import type { LtiToolLink, LtiToolPlacement } from "@/generated/api/types.generated"
import useToastMutationOptions from "@/shared-module/common/hooks/useToastMutationOptions"
import { Button, ErrorNotice, QueryResult, Select } from "@/shared-module/components"

import ContentPicker from "./ContentPicker"
import LinkSettingsFields, {
  formToSettings,
  type LinkSettingsValues,
  settingsToForm,
} from "./LinkSettingsFields"
import type { ReturnedContent } from "./returnedContent"
import ToolDataNote from "./ToolDataNote"
import { useLtiTranslation } from "./useLtiTranslation"

const formCss = css`
  display: flex;
  flex-direction: column;
  align-items: stretch;
  gap: var(--space-3);
  width: 100%;
`

const buttonsCss = css`
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-3);
`

export interface LtiToolLinkPickerProps {
  courseId: string
  /** What a new link is for. */
  placement: LtiToolPlacement
  linkId: string | null
  /** Called with the id of a new link, and with `null` when the teacher wants another tool. */
  onLinkIdChange: (linkId: string | null) => void
  /** Takes the further links when a teacher selects several. Without it, a tool may return one. */
  onMoreLinks?: (linkIds: string[]) => void
}

interface NewLinkValues extends LinkSettingsValues {
  lti_tool_registration_id: string
}

type NewLinkFormProps = Omit<LtiToolLinkPickerProps, "linkId"> & {
  onContent: (content: ReturnedContent) => void
}

const NewLinkForm: React.FC<NewLinkFormProps> = ({
  courseId,
  placement,
  onLinkIdChange,
  onMoreLinks,
  onContent,
}) => {
  const { t } = useLtiTranslation()
  const queryClient = useQueryClient()
  const tools = useQuery(getCmsLtiAvailableToolsOptions({ path: { course_id: courseId } }))
  const { control, handleSubmit } = useForm<NewLinkValues>({
    defaultValues: { lti_tool_registration_id: "", ...settingsToForm() },
  })
  const createMutation = useToastMutationOptions(
    createCmsLtiToolLinkMutation(),
    { notify: false },
    {
      onSuccess: (link) => {
        queryClient.setQueryData(getCmsLtiToolLinkOptions({ path: { id: link.id } }).queryKey, link)
        onLinkIdChange(link.id)
      },
    },
  )
  const toolId = useWatch({ control, name: "lti_tool_registration_id" })
  const chosenTool = tools.data?.find((tool) => tool.lti_tool_registration_id === toolId)

  return (
    <QueryResult query={tools} emptyFallback={<p>{t("tool-block-no-tools")}</p>}>
      {(available) => (
        <form
          className={formCss}
          noValidate
          onSubmit={handleSubmit((values) =>
            createMutation.mutate({
              path: { course_id: courseId },
              body: {
                lti_tool_registration_id: values.lti_tool_registration_id,
                placement,
                settings: formToSettings(values),
              },
            }),
          )}
        >
          <Select
            name="lti_tool_registration_id"
            control={control}
            label={t("common-tool")}
            isRequired
            rules={{ validate: (value) => value !== "" || t("registration-required") }}
            options={available.map((tool) => ({
              value: tool.lti_tool_registration_id,
              label: tool.name,
            }))}
          />
          {chosenTool && (
            <div>
              <ToolDataNote tool={chosenTool} />
            </div>
          )}
          {chosenTool && (
            <ContentPicker
              tool={chosenTool}
              placement={placement}
              acceptMultiple={onMoreLinks !== undefined}
              onContent={onContent}
            />
          )}
          <LinkSettingsFields control={control as unknown as Control<LinkSettingsValues>} />
          {createMutation.isError && <ErrorNotice error={createMutation.error} />}
          <div className={buttonsCss}>
            <Button
              type="submit"
              variant="primary"
              size="medium"
              disabled={createMutation.isPending}
            >
              {t("tool-block-add")}
            </Button>
          </div>
        </form>
      )}
    </QueryResult>
  )
}

interface ExistingLinkFormProps {
  link: LtiToolLink
  onLinkIdChange: LtiToolLinkPickerProps["onLinkIdChange"]
  onContent: (content: ReturnedContent) => void
}

const ExistingLinkForm: React.FC<ExistingLinkFormProps> = ({ link, onLinkIdChange, onContent }) => {
  const { t } = useLtiTranslation()
  const queryClient = useQueryClient()
  const tools = useQuery(getCmsLtiAvailableToolsOptions({ path: { course_id: link.course_id } }))
  const tool = tools.data?.find(
    (available) => available.lti_tool_registration_id === link.lti_tool_registration_id,
  )
  const {
    control,
    handleSubmit,
    formState: { isDirty },
  } = useForm<LinkSettingsValues>({ values: settingsToForm(link.settings) })
  const updateMutation = useToastMutationOptions(
    updateCmsLtiToolLinkMutation(),
    { notify: true, method: "PUT", isErrorHandledByCaller: () => true },
    {
      onSuccess: (updated) => {
        queryClient.setQueryData(
          getCmsLtiToolLinkOptions({ path: { id: updated.id } }).queryKey,
          updated,
        )
      },
    },
  )

  return (
    <form
      className={formCss}
      noValidate
      onSubmit={handleSubmit((values) =>
        updateMutation.mutate({ path: { id: link.id }, body: formToSettings(values) }),
      )}
    >
      {link.tool_name && <p>{t("tool-block-chosen", { name: link.tool_name })}</p>}
      {!link.is_available && <p role="status">{t("tool-block-unavailable")}</p>}
      {tool && (
        <ContentPicker
          tool={tool}
          placement={link.placement}
          acceptMultiple={false}
          linkId={link.id}
          onContent={onContent}
        />
      )}
      <LinkSettingsFields control={control} />
      <p>{t("tool-block-save-note")}</p>
      {updateMutation.isError && <ErrorNotice error={updateMutation.error} />}
      <div className={buttonsCss}>
        <Button
          type="submit"
          variant="primary"
          size="medium"
          disabled={!isDirty || updateMutation.isPending}
        >
          {t("registration-save")}
        </Button>
        {/* The link stays, so that undo and older versions of the page still find it. */}
        <Button variant="secondary" size="medium" onClick={() => onLinkIdChange(null)}>
          {t("tool-block-change")}
        </Button>
      </div>
    </form>
  )
}

/** Picks one of the course's tools and edits how it opens. Knows nothing of blocks. */
const LtiToolLinkPicker: React.FC<LtiToolLinkPickerProps> = ({ linkId, ...rest }) => {
  const { t } = useLtiTranslation()
  const queryClient = useQueryClient()
  const [status, setStatus] = useState<string | null>(null)

  const onLinkIdChange = (newLinkId: string | null) => {
    setStatus(null)
    rest.onLinkIdChange(newLinkId)
  }
  const onContent = async (content: ReturnedContent) => {
    const [first, ...more] = content.linkIds
    if (first === undefined) {
      setStatus(content.message ?? t("tool-block-nothing-selected"))
      return
    }
    if (first === linkId) {
      setStatus(content.message ?? t("tool-block-content-replaced"))
      await queryClient.invalidateQueries(getCmsLtiToolLinkOptions({ path: { id: first } }))
      return
    }
    if (more.length > 0) {
      rest.onMoreLinks?.(more)
    }
    onLinkIdChange(first)
    setStatus(content.message)
  }

  return (
    <>
      <div role="status">{status}</div>
      {linkId === null ? (
        <NewLinkForm {...rest} onLinkIdChange={onLinkIdChange} onContent={onContent} />
      ) : (
        <ExistingLink
          linkId={linkId}
          courseId={rest.courseId}
          onLinkIdChange={onLinkIdChange}
          onContent={onContent}
        />
      )}
    </>
  )
}

const ExistingLink: React.FC<
  Pick<LtiToolLinkPickerProps, "courseId"> &
    Omit<ExistingLinkFormProps, "link"> & { linkId: string }
> = ({ linkId, courseId, onLinkIdChange, onContent }) => {
  const { t } = useLtiTranslation()
  const link = useQuery(getCmsLtiToolLinkOptions({ path: { id: linkId } }))
  // A pasted block still names the link of the course it was copied from.
  const isOfOtherCourse = link.data !== undefined && link.data.course_id !== courseId
  return (
    <div className={formCss}>
      <QueryResult query={link}>
        {(data) =>
          isOfOtherCourse ? (
            <p role="status">{t("tool-block-other-course")}</p>
          ) : (
            <ExistingLinkForm link={data} onLinkIdChange={onLinkIdChange} onContent={onContent} />
          )
        }
      </QueryResult>
      {(link.isError || isOfOtherCourse) && (
        <Button variant="secondary" size="medium" onClick={() => onLinkIdChange(null)}>
          {t("tool-block-change")}
        </Button>
      )}
    </div>
  )
}

export default LtiToolLinkPicker
