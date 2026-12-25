"use client"

import { expiringTabAtom } from "./expiringTabAtom"

const STORAGE_KEY = "lti-unconnected-visit"
/** For a tab that is left open. */
const LIFETIME_MS = 12 * 60 * 60 * 1000

interface UnconnectedVisit {
  platform_name: string
  /** `/org/<slug>/courses/<slug>`: other courses in the tab have nothing to do with the platform. */
  course_path: string
  /** Whether opening the link in the platform again could connect the learner's account. */
  can_connect: boolean
}

const COURSE_PATH_SEGMENTS = 5

/** The course that a path of its material belongs to. */
export const coursePathOf = (path: string) => path.split("/", COURSE_PATH_SEGMENTS).join("/")

/** Set while this tab shows material from a platform that gets no points for it. */
export const ltiUnconnectedVisitAtom = expiringTabAtom<UnconnectedVisit>(STORAGE_KEY, LIFETIME_MS)
