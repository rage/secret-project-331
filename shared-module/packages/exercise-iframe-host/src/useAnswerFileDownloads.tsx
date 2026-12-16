"use client"

import { css } from "@emotion/css"
import React, { useId, useRef } from "react"
import { useTranslation } from "react-i18next"

import type {
  AnswerArchiveFormat,
  AnswerFileRef,
  DownloadAnswerFileMessage,
  ExtendedIframeState,
} from "@/shared-module/exercise-protocol/core/exercise-service-protocol-types"

import type { ExerciseDialogApi } from "./exerciseDialogApi"
import { clickDownloadLink, saveResponseAsDownload } from "./parentLinkActions"
import useEventCallback from "./useEventCallback"

/** How the user asked for an answer file in the download dialog. */
export interface AnswerDownloadChoice {
  format: AnswerArchiveFormat | null
  includeTemplate: boolean
}

/** The answer files the host handed the iframe in `state`. */
function answerFilesIn(state: ExtendedIframeState | null): AnswerFileRef[] {
  switch (state?.view_type) {
    case "answer-exercise":
      return state.data.previous_submission_files ?? []
    case "view-submission":
      return state.data.user_answer_files ?? []
    default:
      return []
  }
}

/** The lasting download link of the file `fileId` names in `state`, if the viewer may download it. */
export function answerFileDownloadUrl(
  state: ExtendedIframeState | null,
  fileId: string,
): string | null {
  return answerFilesIn(state).find((file) => file.id === fileId)?.download_url ?? null
}

/** `downloadUrl` asking the host for the file in the form `choice` names. */
export function answerDownloadUrlFor(downloadUrl: string, choice: AnswerDownloadChoice): string {
  const url = new URL(downloadUrl, window.location.href)
  if (choice.format !== null) {
    // oxlint-disable-next-line i18next/no-literal-string -- query parameter
    url.searchParams.set("format", choice.format)
  }
  if (choice.includeTemplate) {
    // oxlint-disable-next-line i18next/no-literal-string -- query parameter
    url.searchParams.set("include_template", "1")
  }
  return url.toString()
}

/** The file name a `Content-Disposition` header suggests, preferring its UTF-8 form. */
export function attachmentFileName(contentDisposition: string | null): string {
  const encoded = contentDisposition?.match(/filename\*=UTF-8''([^;]+)/i)?.[1]
  if (encoded) {
    try {
      return decodeURIComponent(encoded)
    } catch {
      // Fall through to the plain form.
    }
  }
  return contentDisposition?.match(/filename="([^"]*)"/i)?.[1] ?? ""
}

/**
 * Downloads an answer file from the host's link, returning whether it succeeded. Following the link
 * directly would save the host's error responses as the download.
 */
async function downloadAnswerFile(url: string): Promise<boolean> {
  try {
    const response = await fetch(url, { redirect: "manual" })
    if (response.type === "opaqueredirect") {
      // A redirect to the stored file, which storage serves as an attachment but does not let this
      // origin read. A new tab keeps an error from storage from replacing the page.
      clickDownloadLink(url, null, { newTab: true })
      return true
    }
    if (!response.ok) {
      return false
    }
    await saveResponseAsDownload(
      response,
      attachmentFileName(response.headers.get("content-disposition")),
    )
    return true
  } catch {
    return false
  }
}

const fieldsCss = css`
  display: grid;
  gap: 1rem;
`

const formatFieldsetCss = css`
  display: grid;
  gap: 0.5rem;
  margin: 0;
  padding: 0;
  border: 0;
`

const optionCss = css`
  display: flex;
  gap: 0.5rem;
  align-items: flex-start;
`

const helpCss = css`
  margin: 0.25rem 0 0;
  font-size: 0.875rem;
  opacity: 0.8;
`

interface OptionsProps {
  formats: AnswerArchiveFormat[]
  canIncludeTemplate: boolean
  /** Updated in place, since the confirm dialog only reports whether the user confirmed. */
  choice: AnswerDownloadChoice
}

const AnswerDownloadOptions: React.FC<OptionsProps> = ({ formats, canIncludeTemplate, choice }) => {
  const { t } = useTranslation()
  const name = useId()
  const checkboxId = useId()
  const helpId = useId()
  return (
    <div className={fieldsCss}>
      {formats.length > 0 && (
        <fieldset className={formatFieldsetCss}>
          <legend>{t("download-answer-format-label")}</legend>
          {formats.map((option) => (
            <label key={option} className={optionCss}>
              <input
                type="radio"
                name={name}
                defaultChecked={choice.format === option}
                onChange={() => (choice.format = option)}
              />
              {option === "zip"
                ? t("download-answer-format-zip")
                : t("download-answer-format-tar-zst")}
            </label>
          ))}
        </fieldset>
      )}
      {canIncludeTemplate && (
        <div className={optionCss}>
          <input
            id={checkboxId}
            type="checkbox"
            aria-describedby={helpId}
            defaultChecked={choice.includeTemplate}
            onChange={(event) => (choice.includeTemplate = event.target.checked)}
          />
          <div>
            <label htmlFor={checkboxId}>{t("download-answer-include-template")}</label>
            <p id={helpId} className={helpCss}>
              {t("download-answer-include-template-help")}
            </p>
          </div>
        </div>
      )}
    </div>
  )
}

/**
 * Handler for the iframe's `download-answer-file` requests: asks how the user wants the file when
 * the exercise offers choices, then downloads it from the host's own link.
 */
export default function useAnswerFileDownloads(
  dialog: ExerciseDialogApi,
  /** The iframe's current state, which names the files it may ask for. */
  getState: () => ExtendedIframeState | null,
): (request: DownloadAnswerFileMessage) => void {
  const { t } = useTranslation()
  // A repack can take seconds with nothing on screen, so a second click would download twice.
  const inProgressFileIds = useRef(new Set<string>())

  return useEventCallback((request: DownloadAnswerFileMessage) => {
    const { fileId, formats = [], canIncludeTemplate = false } = request
    const downloadUrl = answerFileDownloadUrl(getState(), fileId)
    if (downloadUrl === null) {
      console.warn("[MessageChannelIFrame] Refusing to download a file the iframe was not given", {
        fileId,
      })
      return
    }
    if (inProgressFileIds.current.has(fileId)) {
      return
    }
    inProgressFileIds.current.add(fileId)
    const choice: AnswerDownloadChoice = { format: formats[0] ?? null, includeTemplate: false }
    const download = async () => {
      if (formats.length > 0 || canIncludeTemplate) {
        const confirmed = await dialog.confirm({
          title: t("download-answer-title"),
          message: (
            <AnswerDownloadOptions
              formats={formats}
              canIncludeTemplate={canIncludeTemplate}
              choice={choice}
            />
          ),
          confirmLabel: t("download-answer-button"),
          cancelLabel: t("button-cancel"),
        })
        if (!confirmed) {
          return
        }
      }
      if (!(await downloadAnswerFile(answerDownloadUrlFor(downloadUrl, choice)))) {
        await dialog.alert({
          title: t("download-answer-title"),
          message: t("download-answer-failed"),
        })
      }
    }
    void download().finally(() => inProgressFileIds.current.delete(fileId))
  })
}
