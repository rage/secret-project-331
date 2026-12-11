import { css } from "@emotion/css"
import { useRef, useState } from "react"
import { useForm } from "react-hook-form"
import { useTranslation } from "react-i18next"

import { dialogAtTopCss, dialogTopPx } from "@/components/dialogPosition"
import { Button } from "@/shared-module/components/components/Button"
import { Checkbox } from "@/shared-module/components/components/Checkbox"
import { Dialog } from "@/shared-module/components/components/Dialog"
import { Radio } from "@/shared-module/components/components/Radio"
import { RadioGroup } from "@/shared-module/components/components/RadioGroup"

/** Room the dialog needs below its top edge, so it is not cut off at the iframe's bottom. */
const DIALOG_HEIGHT_PX = 420

const fieldsCss = css`
  display: grid;
  gap: var(--space-4);
`

/** Archive formats the host can serve an answer in; the first is the one answers are stored in. */
const FORMATS = ["tar.zst", "zip"] as const
type DownloadFormat = (typeof FORMATS)[number]

interface DownloadChoice {
  format: DownloadFormat
  includeTemplate: boolean
}

/**
 * The answer's lasting link for `choice`. The stored form is the plain link, which the host
 * redirects to the stored file; anything else has the host ask this service to repack it.
 */
export function answerDownloadUrl(downloadUrl: string, choice: DownloadChoice): string {
  const url = new URL(downloadUrl)
  if (choice.format !== FORMATS[0]) {
    // oxlint-disable-next-line i18next/no-literal-string -- query parameter
    url.searchParams.set("format", choice.format)
  }
  if (choice.includeTemplate) {
    // oxlint-disable-next-line i18next/no-literal-string -- query parameter
    url.searchParams.set("include_template", "1")
  }
  return url.toString()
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
    defaultValues: { format: FORMATS[0], includeTemplate: false },
  })
  const close = () => setDialogTop(null)

  const download = handleSubmit((choice) => {
    const link = document.createElement("a")
    link.href = answerDownloadUrl(downloadUrl, choice)
    link.download = ""
    link.click()
    close()
  })

  return (
    <div className={className}>
      <Button
        ref={buttonRef}
        variant="secondary"
        onPress={() => setDialogTop(dialogTopPx(buttonRef.current, DIALOG_HEIGHT_PX))}
      >
        {t("download-answer-files")}
      </Button>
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
