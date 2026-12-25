"use client"

import { redirect } from "next/navigation"

import { manageLtiPlatformsRoute } from "@/shared-module/common/utils/ltiRoutes"

export default function ManageLtiRedirect() {
  redirect(manageLtiPlatformsRoute())
}
