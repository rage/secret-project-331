"use client"

import React, { useId } from "react"

import { metaCss } from "@/shared-module/components"

import { sisuBlockCss, sisuBlockHeaderCss, sisuHeadingCss } from "./sisuStyles"

/** A section under an h3, with an optional caption beside the heading. */
const SisuSubsection: React.FC<{
  heading: React.ReactNode
  caption?: React.ReactNode
  /** Gets the heading's id, for a table that the heading names. */
  children: (headingId: string) => React.ReactNode
}> = ({ heading, caption, children }) => {
  const headingId = useId()
  return (
    <section className={sisuBlockCss} aria-labelledby={headingId}>
      <div className={sisuBlockHeaderCss}>
        <h3 id={headingId} className={sisuHeadingCss}>
          {heading}
        </h3>
        {caption && <span className={metaCss}>{caption}</span>}
      </div>
      {children(headingId)}
    </section>
  )
}

export default SisuSubsection
