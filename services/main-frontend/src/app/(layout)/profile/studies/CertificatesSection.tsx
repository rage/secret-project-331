"use client"

import { css } from "@emotion/css"
import { useQuery } from "@tanstack/react-query"
import React from "react"
import { useTranslation } from "react-i18next"

import { getMyCertificatesOptions } from "@/generated/api/@tanstack/react-query.generated"
import type { UserCertificate } from "@/generated/api/types.generated"
import { certificateValidateRoute } from "@/shared-module/common/utils/routes"
import { dateToString } from "@/shared-module/common/utils/time"
import withErrorBoundary from "@/shared-module/common/utils/withErrorBoundary"
import {
  Card,
  DividedList,
  Link,
  QueryResult,
  SENTENCE_SEPARATOR,
  Row,
  metaCss,
} from "@/shared-module/components"

import { cardListCss } from "./cardSurface"

const titleCss = css`
  font-weight: 500;
  color: var(--color-gray-700);
`

/**
 * The student's certificates, listed only once they hold one.
 *
 * Its own query and error boundary so a failure here cannot blank the study record beside it. No
 * empty state: a heading over "you have none" tells a student nothing they did not know.
 */
const CertificatesSection: React.FC = () => {
  const query = useQuery({ ...getMyCertificatesOptions() })

  return (
    // No `emptyFallback`: its default renders nothing, which is the empty state this section wants.
    <QueryResult query={query}>
      {(certificates) => <CertificatesList certificates={certificates} />}
    </QueryResult>
  )
}

export const CertificatesList: React.FC<{ certificates: UserCertificate[] }> = ({
  certificates,
}) => {
  const { t } = useTranslation()

  return (
    <Card variant="emphasized" title={t("heading-my-certificates")}>
      <DividedList className={cardListCss}>
        {certificates.map((certificate) => (
          <Row as="li" justify="between" key={certificate.id}>
            <div>
              <div className={titleCss}>
                {certificate.course_module_name ?? certificate.course_name}
              </div>
              <div className={metaCss}>
                {certificate.course_module_name ? (
                  <>
                    {certificate.course_name}
                    {SENTENCE_SEPARATOR}
                  </>
                ) : null}
                {/* The name is fixed at generation time, so a typo is only ever noticed here. */}
                {t("certificate-issued-to-name-on-date", {
                  name: certificate.name_on_certificate,
                  date: dateToString(certificate.created_at, false),
                })}
              </div>
            </div>
            <Link
              href={certificateValidateRoute(certificate.verification_id)}
              styledAsButton
              variant="secondary"
              size="small"
            >
              {t("view_certificate")}
            </Link>
          </Row>
        ))}
      </DividedList>
    </Card>
  )
}

export default withErrorBoundary(CertificatesSection)
