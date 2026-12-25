"use client"

/* oxlint-disable i18next/no-literal-string */

import type { BlockConfiguration } from "@/utils/Gutenberg/types"

import EmptyBlockSave from "../EmptyBlockSave"
import LtiToolEditor from "./LtiToolEditor"

export interface LtiToolBlockAttributes {
  resourceLinkId: string | undefined
}

const LtiToolBlockConfiguration: BlockConfiguration<LtiToolBlockAttributes> = {
  apiVersion: 3,
  title: "External tool",
  description: "Opens an external learning tool (LTI) that an administrator has added.",
  category: "embed",
  attributes: {
    /** The id of a row in `lti_tool_resource_links`, which holds all the settings. */
    resourceLinkId: {
      type: "string",
      default: undefined,
      agentSchema: {
        type: "string",
        pattern: "^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$",
        description: "The id of a link a teacher made in the editor; keep it as it is.",
      },
    },
  },
  edit: LtiToolEditor,
  save: EmptyBlockSave,
}

export default LtiToolBlockConfiguration
