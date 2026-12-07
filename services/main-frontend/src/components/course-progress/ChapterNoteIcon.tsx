"use client"

import { BlockProhibited, Clock, Padlock } from "@vectopus/atlas-icons-react"
import React from "react"

import type { ChapterRowNote } from "./chapterRowText"

const ICON_SIZE = 16

/** The icon for a chapter note, shared by the progress rows and the chapter cards. */
const ChapterNoteIcon: React.FC<{ kind: ChapterRowNote["kind"] }> = ({ kind }) => {
  const Icon = {
    pendingReview: Clock,
    notOpen: Padlock,
    closed: BlockProhibited,
    locked: Padlock,
  }[kind]
  return <Icon size={ICON_SIZE} aria-hidden="true" />
}

export default ChapterNoteIcon
