"use client"

import { css } from "@emotion/css"
import { skipToken, useQuery } from "@tanstack/react-query"
import { useAtomValue } from "jotai"
import { usePathname, useSearchParams } from "next/navigation"
import React from "react"

import { IGNORE_BLOCK_FEEDBACK_CLASS } from "@/components/course-material/SelectionListener"
import { useLtiEnabled } from "@/components/lti/useLtiEnabled"
import { getLtiToolOnPage } from "@/generated/api/sdk.generated"
import { useCurrentPagePathForReturnTo } from "@/shared-module/common/utils/redirectBackAfterLoginOrSignup"
import { loginRoute } from "@/shared-module/common/utils/routes"
import { QueryResult } from "@/shared-module/components"
import { currentPageIdAtom } from "@/state/course-material/selectors"

import type { BlockRendererProps } from "../.."
import ToolOpener from "./ToolOpener"

interface LtiToolBlockProps {
  resourceLinkId: string | undefined
}

const LtiToolBlock: React.FC<BlockRendererProps<LtiToolBlockProps>> = ({ data }) => {
  const linkId = data.attributes.resourceLinkId
  const pageId = useAtomValue(currentPageIdAtom)
  const pathname = usePathname()
  const query = useSearchParams().toString()
  const returnTo = useCurrentPagePathForReturnTo(query ? `${pathname}?${query}` : pathname)
  const { isEnabled } = useLtiEnabled({ isNeeded: Boolean(linkId) })
  const toolQuery = useQuery({
    queryKey: ["lti-tool-on-page", pageId, linkId],
    queryFn:
      isEnabled && pageId && linkId
        ? () => getLtiToolOnPage({ path: { page_id: pageId, link_id: linkId } })
        : skipToken,
  })

  if (!linkId || !isEnabled) {
    return null
  }

  return (
    <section className={IGNORE_BLOCK_FEEDBACK_CLASS} data-testid="lti-tool-block">
      <QueryResult query={toolQuery}>
        {(tool) => (
          <div
            className={css`
              display: flex;
              flex-direction: column;
              align-items: flex-start;
              gap: 1rem;
            `}
          >
            <h2>{tool.title}</h2>
            {tool.description && <p>{tool.description}</p>}
            <ToolOpener tool={tool} loginHref={loginRoute(returnTo)} />
          </div>
        )}
      </QueryResult>
    </section>
  )
}

export default LtiToolBlock
