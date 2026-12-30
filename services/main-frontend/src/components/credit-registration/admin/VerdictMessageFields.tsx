"use client"

import type { Control, FieldValues, Path, PathValue } from "react-hook-form"
import { useController } from "react-hook-form"
import { useTranslation } from "react-i18next"

import { Checkbox, TextArea, TextField } from "@/shared-module/components"

import { CREDIT_REGISTRATION_NS } from "../constants"
import type { VerdictMessageValues } from "./enrollmentVerdicts"
import { EARLIER_MESSAGES, EARLIER_WRONG_COURSES } from "./lookIntoHooks"
import { lookIntoProseCss } from "./lookIntoStyles"
import { EarlierReasonPicker } from "./ReasonConfirmDialog"

const EMAIL_STUDENT = "emailStudent"
const MESSAGE = "message"
const WRONG_COURSE = "wrongCourse"

/** A field of a form whose values include `VerdictMessageValues`; TS can't infer it from the bound. */
const field = <T extends FieldValues>(name: keyof VerdictMessageValues) => name as Path<T>

/** A text field's setter, for an earlier-entries picker to copy its pick into. */
const useSetText = <T extends FieldValues>(control: Control<T>, name: Path<T>) => {
  const {
    field: { onChange },
  } = useController({ name, control })
  return (text: string) => onChange(text as PathValue<T, Path<T>>)
}

interface VerdictFieldProps<T extends FieldValues> {
  control: Control<T>
  /** How many students the verdict goes to, which the labels follow; one by default. */
  studentCount?: number
}

/**
 * The course a student enrolled on instead, as a "wrong course" verdict records it, with the
 * courses written before to pick from. Required, and blank counts as missing.
 *
 * @example
 * <WrongCourseField control={control} studentCount={rows.length} />
 */
export function WrongCourseField<T extends FieldValues & VerdictMessageValues>({
  control,
  studentCount = 1,
}: VerdictFieldProps<T>) {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const name = field<T>(WRONG_COURSE)
  const setWrongCourse = useSetText(control, name)
  return (
    <div className={lookIntoProseCss}>
      <EarlierReasonPicker
        source={EARLIER_WRONG_COURSES}
        label={t("credit-registration-look-into-earlier-courses")}
        onPick={setWrongCourse}
      />
      <TextField
        name={name}
        control={control}
        label={t("credit-registration-look-into-wrong-course", { count: studentCount })}
        description={t("credit-registration-look-into-wrong-course-description", {
          count: studentCount,
        })}
        isRequired
        rules={{ validate: (value) => String(value).trim() !== "" || t("required-field") }}
      />
    </div>
  )
}

/**
 * The student-facing part of an enrollment verdict: whether to email them, and an optional message
 * shown on their page and in the email exactly as written, with earlier messages to pick from.
 *
 * @example
 * <VerdictMessageFields control={control} studentCount={rows.length} />
 */
export function VerdictMessageFields<T extends FieldValues & VerdictMessageValues>({
  control,
  studentCount = 1,
}: VerdictFieldProps<T>) {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const messageName = field<T>(MESSAGE)
  const setMessage = useSetText(control, messageName)
  return (
    <>
      <div>
        <Checkbox
          name={field<T>(EMAIL_STUDENT)}
          control={control}
          label={t("credit-registration-look-into-email-the-student", { count: studentCount })}
        />
      </div>
      <div className={lookIntoProseCss}>
        <EarlierReasonPicker
          source={EARLIER_MESSAGES}
          label={t("credit-registration-look-into-earlier-messages")}
          onPick={setMessage}
        />
        <TextArea
          name={messageName}
          control={control}
          label={t("credit-registration-look-into-message", { count: studentCount })}
          description={t("credit-registration-look-into-message-description", {
            count: studentCount,
          })}
        />
      </div>
    </>
  )
}
