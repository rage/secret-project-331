"use client"

import { css } from "@emotion/css"
import React from "react"

import type { SisuRowCause } from "@/generated/api/types.generated"
import { Link } from "@/shared-module/components"

import type { CreditRegistrationTFunction } from "../constants"
import { REGISTRATION_SISU_ANCHOR } from "./RegistrationSisuCard"

const causeLinkCss = css`
  display: block;
`

/**
 * The link to the page's Sisu card for a row a known Sisu setup problem holds up, for its current
 * Confirmation substep; `null` for other rows.
 */
export const sisuCauseLink = (
  t: CreditRegistrationTFunction,
  cause: SisuRowCause | null | undefined,
): React.ReactNode =>
  cause?.cause === "known_problem" ? (
    <Link className={causeLinkCss} href={`#${REGISTRATION_SISU_ANCHOR}`}>
      {t("credit-registration-sisu-known-setup-problem")}
    </Link>
  ) : null
