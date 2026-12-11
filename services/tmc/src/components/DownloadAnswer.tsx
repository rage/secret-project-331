import { css } from "@emotion/css"
import { useRef, useState } from "react"
import { useForm } from "react-hook-form"
import { useTranslation } from "react-i18next"

import { dialogAtTopCss, dialogTopPx } from "@/components/dialogPosition"
import { Button } from "@/shared-module/components/components/Button"
import { Checkbox } from "@/shared-module/components/components/Checkbox"
import { Dialog } from "@/shared-module/components/components/Dialog"
import { Infobox } from "@/shared-module/components/components/Infobox"
import { Radio } from "@/shared-module/components/components/Radio"
import { RadioGroup } from "@/shared-module/components/components/RadioGroup"

/** Room the dialog needs below its top edge, so it is not cut off at the iframe's bottom. */
const DIALOG_HEIGHT_PX = 420

const fieldsCss = css`
  display: grid;
  gap: var(--space-4);
`

/** Archive formats the host can serve an answer in. */
type DownloadFormat = "tar.zst" | "zip"

interface DownloadChoice {
  format: DownloadFormat
  includeTemplate: boolean
}

/**
 * The answer's lasting link for `choice`. The host redirects to the stored file when it already is
 * in that form, and otherwise has this service repack it.
 */
export function answerDownloadUrl(downloadUrl: string, choice: DownloadChoice): string {
  const url = new URL(downloadUrl)
  // oxlint-disable-next-line i18next/no-literal-string -- query parameter
  url.searchParams.set("format", choice.format)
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

/** Long enough for the browser to start reading a saved blob before it is revoked. */
const OBJECT_URL_LIFETIME_MS = 60_000

function clickDownloadLink(href: string, fileName: string) {
  const link = document.createElement("a")
  link.href = href
  link.download = fileName
  link.click()
}

/**
 * Downloads `url`, returning whether it succeeded. The host's error responses would otherwise be
 * saved as the download, or replace the exercise in the iframe.
 */
async function downloadAnswer(url: string): Promise<boolean> {
  try {
    const response = await fetch(url, { redirect: "manual" })
    if (response.type === "opaqueredirect") {
      // A redirect to the stored file, which storage does not let this origin read.
      clickDownloadLink(url, "")
      return true
    }
    if (!response.ok) {
      return false
    }
    const objectUrl = URL.createObjectURL(await response.blob())
    clickDownloadLink(objectUrl, attachmentFileName(response.headers.get("content-disposition")))
    setTimeout(() => URL.revokeObjectURL(objectUrl), OBJECT_URL_LIFETIME_MS)
    return true
  } catch {
    return false
  }
}

interface Props {
  /** The answer file's lasting link. */
  downloadUrl: string
  className?: string
}

/**
 * The answer's Download button, which asks for the archive format and whether the exercise
 * template comes along before downloading.
 */
const DownloadAnswer: React.FC<Props> = ({ downloadUrl, className }) => {
  const { t } = useTranslation()
  const buttonRef = useRef<HTMLButtonElement>(null)
  const [dialogTop, setDialogTop] = useState<number | null>(null)
  const { control, handleSubmit } = useForm<DownloadChoice>({
    // oxlint-disable-next-line i18next/no-literal-string -- format value
    defaultValues: { format: "tar.zst", includeTemplate: false },
  })
  const [isDownloading, setIsDownloading] = useState(false)
  const [hasFailed, setHasFailed] = useState(false)
  const close = () => setDialogTop(null)

  const download = handleSubmit(async (choice) => {
    close()
    setHasFailed(false)
    setIsDownloading(true)
    const succeeded = await downloadAnswer(answerDownloadUrl(downloadUrl, choice))
    setIsDownloading(false)
    setHasFailed(!succeeded)
  })

  return (
    <div className={className}>
      <Button
        ref={buttonRef}
        variant="secondary"
        isLoading={isDownloading}
        onPress={() => setDialogTop(dialogTopPx(buttonRef.current, DIALOG_HEIGHT_PX))}
      >
        {t("download-answer-files")}
      </Button>
      {hasFailed && (
        // oxlint-disable-next-line i18next/no-literal-string -- tone name
        <Infobox tone="warning" announce>
          {t("download-failed")}
        </Infobox>
      )}
      <Dialog
        open={dialogTop !== null}
        onClose={close}
        title={t("download-dialog-title")}
        className={dialogAtTopCss(dialogTop ?? 0)}
        actions={[
          {
            label: t("button-cancel", { ns: "shared-module" }),
            variant: "tertiary",
            onPress: close,
          },
          {
            label: t("download-dialog-button"),
            variant: "primary",
            onPress: () => void download(),
          },
        ]}
      >
        <div className={fieldsCss}>
          <RadioGroup name="format" control={control} label={t("download-format-label")}>
            <Radio value="tar.zst" label={t("download-format-tar-zst")} />
            <Radio value="zip" label={t("download-format-zip")} />
          </RadioGroup>
          <Checkbox
            name="includeTemplate"
            control={control}
            label={t("download-include-template")}
            description={t("download-include-template-help")}
          />
        </div>
      </Dialog>
    </div>
  )
}

export default DownloadAnswer
