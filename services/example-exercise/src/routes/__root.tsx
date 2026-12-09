import { ClientOnly, createRootRoute, HeadContent, Outlet, Scripts } from "@tanstack/react-router"
import type { ReactNode } from "react"
import { useTranslation } from "react-i18next"

import ClientLayoutWrapper from "@/components/layout/ClientLayoutWrapper"

export const Route = createRootRoute({
  head: () => ({
    meta: [
      { charSet: "utf-8" },
      { name: "viewport", content: "width=device-width, initial-scale=1" },
      { title: "Example exercise" },
    ],
    // Empty-data-URI icon so the browser doesn't fire a `GET /favicon.ico` that 404s and shows up as
    // a console error in every session (the exercise renders inside the host's chrome, so it has no
    // favicon of its own).
    links: [{ rel: "icon", href: "data:," }],
  }),
  component: RootComponent,
  notFoundComponent: NotFound,
})

function RootComponent() {
  return (
    <RootDocument>
      <ClientLayoutWrapper>
        {/* The SPA shell is prerendered without route content, so hydrate the outlet empty and render
            it afterwards; otherwise React throws #418 (TanStack/router#8473). */}
        <ClientOnly>
          <Outlet />
        </ClientOnly>
      </ClientLayoutWrapper>
    </RootDocument>
  )
}

function RootDocument({ children }: Readonly<{ children: ReactNode }>) {
  return (
    <html lang="en">
      {/* oxlint-disable-next-line @next/next/no-head-element -- TanStack Start renders a real <head>, not Next's Head */}
      <head>
        <HeadContent />
      </head>
      <body>
        {children}
        <Scripts />
      </body>
    </html>
  )
}

function NotFound() {
  const { t } = useTranslation()
  return (
    <div>
      <h2>{t("not-found")}</h2>
      <p>{t("could-not-find-requested-resource")}</p>
    </div>
  )
}
