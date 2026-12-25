"use client"

import { css, cx } from "@emotion/css"
import { useQueries, useQuery } from "@tanstack/react-query"
import { LinesClipboard, XmarkCircle } from "@vectopus/atlas-icons-react"
import React, { useEffect, useMemo, useRef, useState } from "react"
import { useTranslation } from "react-i18next"

import DeleteUserAccountForm from "@/components/forms/DeleteUserAccountForm"
import ResearchOnCoursesForm from "@/components/forms/ResearchOnCoursesForm"
import { IfLtiEnabled } from "@/components/lti/LtiGate"
import LtiLinksSection from "@/components/lti/userLinks/LtiLinksSection"
import {
  getCourseBreadcrumbInfoOptions,
  getUserDetailsForAuthenticatedUserOptions,
  getUserResearchFormQuestionAnswersOptions,
} from "@/generated/api/@tanstack/react-query.generated"
import useUserResearchConsentQuery from "@/hooks/useUserResearchConsentQuery"
import { withSignedIn } from "@/shared-module/common/contexts/LoginStateContext"
import { usePageTitle } from "@/shared-module/common/hooks/usePageTitle"
import { baseTheme, fontWeights } from "@/shared-module/common/styles"
import { respondToOrLarger } from "@/shared-module/common/styles/respond"
import { omitUndefined } from "@/shared-module/common/utils/nullability"
import { courseFrontPageRoute } from "@/shared-module/common/utils/routes"
import { Button, Link, QueryResult } from "@/shared-module/components"
import { settingsCardCss } from "@/styles/sharedStyles"

import OAuthGrantsSection from "./OAuthGrantsSection"
import SharedLinksSection from "./SharedLinksSection"

// Linked to from tmc.mooc.fi's account deletion page.
const DELETE_ACCOUNT_SECTION_ID = "delete-account"

const PermissionsSettingsPage: React.FC = () => {
  const { t } = useTranslation()
  // Higher order than the parent user-settings layout so this specific page title wins deterministically.
  usePageTitle(t("link-permissions"), { order: 10 })

  const [openResearchForm, setOpenResearchForm] = useState<boolean>(false)
  const getUserConsent = useUserResearchConsentQuery()

  const getUserDetails = useQuery({
    ...getUserDetailsForAuthenticatedUserOptions(),
  })

  const getAllResearchFormAnswers = useQuery({
    ...getUserResearchFormQuestionAnswersOptions(),
  })

  const deleteAccountSectionRef = useRef<HTMLDivElement>(null)
  const [isDeleteAccountDialogOpen, setIsDeleteAccountDialogOpen] = useState(false)
  const isDeleteAccountSectionShown =
    getUserDetails.isSuccess && Boolean(getUserDetails.data?.email)
  useEffect(() => {
    if (!isDeleteAccountSectionShown) {
      return
    }
    const openDeleteAccountFromHash = () => {
      if (window.location.hash !== `#${DELETE_ACCOUNT_SECTION_ID}`) {
        return
      }
      deleteAccountSectionRef.current?.scrollIntoView()
      setIsDeleteAccountDialogOpen(true)
      // Consumed so that a reload does not reopen the dialog and the same link works again.
      window.history.replaceState(
        window.history.state,
        "",
        window.location.pathname + window.location.search,
      )
    }
    openDeleteAccountFromHash()
    window.addEventListener("hashchange", openDeleteAccountFromHash)
    return () => window.removeEventListener("hashchange", openDeleteAccountFromHash)
  }, [isDeleteAccountSectionShown])

  const handleGeneralResearchFormButton = async () => {
    await getUserConsent.refetch()
    setOpenResearchForm(true)
  }

  const handleGeneralResearchFormAfterSubmit = () => {
    setOpenResearchForm(false)
  }

  const allCourseIds = useMemo(() => {
    const data = getAllResearchFormAnswers.data
      ?.map((obj) => obj.course_id)
      .filter((course_id: string, index, currentVal) => currentVal.indexOf(course_id) === index)
    return data ?? []
  }, [getAllResearchFormAnswers.data])

  const breadcrumbQueries = useMemo(
    () =>
      allCourseIds.map((courseId) => ({
        ...getCourseBreadcrumbInfoOptions({
          path: {
            course_id: courseId,
          },
        }),
      })),
    [allCourseIds],
  )
  const courseBreadcrumbInfos = useQueries({ queries: breadcrumbQueries })

  return (
    <div
      className={css`
        display: flex;
        flex-direction: column;
        gap: 1.25rem;
        ${respondToOrLarger.md} {
          gap: 1.5rem;
        }
      `}
    >
      <div data-testid="research-consents-section" className={settingsCardCss}>
        <div
          className={css`
            display: flex;
            justify-content: space-between;
            align-items: center;
            margin-bottom: 1.25rem;
            padding-bottom: 1rem;
            border-bottom: 1px solid ${baseTheme.colors.gray[100]};
          `}
        >
          <div
            className={css`
              display: flex;
              align-items: center;
              gap: 0.625rem;
            `}
          >
            <div
              className={css`
                display: flex;
                align-items: center;
                justify-content: center;
                width: 32px;
                height: 32px;
                background: ${baseTheme.colors.green[75]};
                border-radius: 6px;
                flex-shrink: 0;
              `}
            >
              <LinesClipboard
                size={16}
                className={css`
                  color: ${baseTheme.colors.green[700]};
                `}
              />
            </div>
            <h2
              className={css`
                font-size: 1.0625rem;
                font-weight: ${fontWeights.semibold};
                color: ${baseTheme.colors.gray[700]};
                margin: 0;
              `}
            >
              {t("title-research-consents")}
            </h2>
          </div>
          <Button
            data-testid="edit-research-consent-button"
            variant="tertiary"
            size="small"
            onClick={handleGeneralResearchFormButton}
          >
            {t("edit")}
          </Button>
        </div>

        {!openResearchForm && (
          <div
            className={css`
              margin-top: 1rem;
            `}
          >
            <div
              className={css`
                font-size: 0.75rem;
                font-weight: 500;
                text-transform: uppercase;
                letter-spacing: 0.03em;
                color: ${baseTheme.colors.gray[500]};
                margin-bottom: 0.375rem;
              `}
            >
              {t("title-general-research-consent")}
            </div>
            <div
              data-testid="general-research-consent-value"
              className={css`
                font-size: 0.9375rem;
                color: ${baseTheme.colors.gray[700]};
                font-weight: 500;
              `}
            >
              <QueryResult query={getUserConsent}>
                {(data) =>
                  data?.research_consent === true
                    ? t("yes")
                    : data?.research_consent === false
                      ? t("no")
                      : "-"
                }
              </QueryResult>
            </div>
          </div>
        )}

        {openResearchForm && (
          <ResearchOnCoursesForm
            afterSubmit={handleGeneralResearchFormAfterSubmit}
            onCancel={handleGeneralResearchFormAfterSubmit}
            {...omitUndefined({ initialConsentValue: getUserConsent.data?.research_consent })}
          />
        )}

        {courseBreadcrumbInfos.length > 0 && (
          <div
            className={css`
              margin-top: 1rem;
            `}
          >
            <h3
              className={css`
                font-size: 0.8125rem;
                font-weight: 500;
                text-transform: uppercase;
                letter-spacing: 0.03em;
                color: ${baseTheme.colors.gray[500]};
                margin: 0 0 0.75rem 0;
              `}
            >
              {t("title-course-specific-research-consents")}
            </h3>

            <div
              data-testid="course-specific-consents-list"
              className={css`
                display: flex;
                flex-direction: column;
                gap: 0.625rem;
              `}
            >
              {courseBreadcrumbInfos.map((course, index) => (
                <QueryResult key={`course-breadcrumb-${index}`} query={course}>
                  {(data) => (
                    <div
                      data-testid={`course-consent-item-${data.course_id}`}
                      className={css`
                        display: flex;
                        justify-content: space-between;
                        align-items: center;
                        padding: 0.875rem 1rem;
                        background: ${baseTheme.colors.gray[50]};
                        border: 1px solid ${baseTheme.colors.gray[100]};
                        border-radius: 8px;
                      `}
                    >
                      <span
                        data-testid={`course-consent-item-${data.course_id}-name`}
                        className={css`
                          font-size: 0.9375rem;
                          font-weight: 500;
                          color: ${baseTheme.colors.gray[700]};
                        `}
                      >
                        {data.course_name}
                      </span>
                      {data.organization_slug && data.course_slug && (
                        <Link
                          href={`${courseFrontPageRoute(data.organization_slug, data.course_slug)}/?show_research_form=1`}
                          aria-label={t("edit-research-consent-for", { course: data.course_name })}
                          className={css`
                            font-size: 0.8125rem;
                            font-weight: 500;
                            color: ${baseTheme.colors.green[700]};
                            text-decoration: none;
                            padding: 0.375rem 0.625rem;
                            border-radius: 6px;
                            transition: all 0.15s ease;
                            &:hover {
                              background: ${baseTheme.colors.green[75]};
                            }
                          `}
                        >
                          {t("edit")}
                        </Link>
                      )}
                    </div>
                  )}
                </QueryResult>
              ))}
            </div>
          </div>
        )}
      </div>

      <OAuthGrantsSection />

      <IfLtiEnabled>
        <LtiLinksSection />
      </IfLtiEnabled>

      <SharedLinksSection />

      {isDeleteAccountSectionShown && (
        <div
          id={DELETE_ACCOUNT_SECTION_ID}
          ref={deleteAccountSectionRef}
          data-testid="delete-account-section"
          className={cx(
            settingsCardCss,
            css`
              border-color: ${baseTheme.colors.red[100]};
            `,
          )}
        >
          <div
            className={css`
              display: flex;
              align-items: center;
              gap: 0.625rem;
              margin-bottom: 1.25rem;
              padding-bottom: 1rem;
              border-bottom: 1px solid ${baseTheme.colors.red[100]};
            `}
          >
            <div
              className={css`
                display: flex;
                align-items: center;
                justify-content: center;
                width: 32px;
                height: 32px;
                background: ${baseTheme.colors.red[75]};
                border-radius: 6px;
                flex-shrink: 0;
              `}
            >
              <XmarkCircle
                size={16}
                className={css`
                  color: ${baseTheme.colors.red[700]};
                `}
              />
            </div>
            <h2
              className={css`
                font-size: 1.0625rem;
                font-weight: ${fontWeights.semibold};
                color: ${baseTheme.colors.gray[700]};
                margin: 0;
              `}
            >
              {t("user-settings-delete-account")}
            </h2>
          </div>
          <DeleteUserAccountForm
            isDialogOpen={isDeleteAccountDialogOpen}
            onDialogOpenChange={setIsDeleteAccountDialogOpen}
          />
        </div>
      )}
    </div>
  )
}

export default withSignedIn(PermissionsSettingsPage)
