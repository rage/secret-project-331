"use client"

import { css } from "@emotion/css"
import React from "react"
import { useTranslation } from "react-i18next"

import { Link } from "@/shared-module/components"

import { CREDIT_REGISTRATION_NS, LINK_QUIET } from "../constants"
import { EXTERNAL_REL, EXTERNAL_TARGET } from "./sisuUrls"

const linksCss = css`
  display: inline-flex;
  flex-wrap: wrap;
  gap: var(--space-1) var(--space-3-5);
  font-size: var(--font-size-1);
  white-space: nowrap;
`

/** Where one thing can be looked at outside the platform; a missing URL leaves its link out. */
interface SisuLinksProps {
  /** Sisu's staff view. */
  staffUrl?: string | null | undefined
  /** Sisu's student view. */
  studentUrl?: string | null | undefined
  /** A realisation's enrolled students in Sisu's staff view. */
  enrollmentsUrl?: string | null | undefined
  /** The public Studies Service page. */
  studiesServiceUrl?: string | null | undefined
  /** The document's public JSON in Kori. */
  koriUrl?: string | null | undefined
  /**
   * What the links are about, such as a person's name or a course code, added to each link's
   * accessible name where several sets of links share one view.
   */
  subject?: string | undefined
}

/**
 * The links for one Sisu thing in a fixed order (Staff view, Student view, Enrollments, Studies
 * Service, JSON), each opening in a new tab.
 */
const SisuLinks: React.FC<SisuLinksProps> = ({
  staffUrl,
  studentUrl,
  enrollmentsUrl,
  studiesServiceUrl,
  koriUrl,
  subject,
}) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const links = [
    staffUrl ? { href: staffUrl, label: t("credit-registration-sisu-link-staff-view") } : null,
    studentUrl
      ? { href: studentUrl, label: t("credit-registration-sisu-link-student-view") }
      : null,
    enrollmentsUrl
      ? { href: enrollmentsUrl, label: t("credit-registration-sisu-link-enrollments") }
      : null,
    studiesServiceUrl
      ? { href: studiesServiceUrl, label: t("credit-registration-sisu-link-studies-service") }
      : null,
    koriUrl
      ? {
          href: koriUrl,
          label: t("credit-registration-sisu-link-json"),
          name: t("credit-registration-sisu-link-json-in-kori"),
        }
      : null,
  ]
    .filter((link) => link !== null)
    .map((link) => {
      const name = "name" in link ? link.name : link.label
      return {
        ...link,
        accessibleName: subject
          ? t("credit-registration-sisu-link-about", { link: name, subject })
          : "name" in link
            ? link.name
            : undefined,
      }
    })
  if (links.length === 0) {
    return null
  }
  return (
    <span className={linksCss}>
      {links.map((link) => (
        <Link
          key={link.href}
          href={link.href}
          target={EXTERNAL_TARGET}
          rel={EXTERNAL_REL}
          appearance={LINK_QUIET}
          aria-label={link.accessibleName}
        >
          {link.label}
        </Link>
      ))}
    </span>
  )
}

export default SisuLinks
