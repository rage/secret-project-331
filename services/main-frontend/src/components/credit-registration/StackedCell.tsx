"use client"

import React from "react"

import { metaCss } from "@/shared-module/components"

import { stackedCellCss } from "./styles"

/** A table cell's line with a quieter note under it; the line alone when there is no note. */
export const StackedCell: React.FC<{ line: React.ReactNode; note?: React.ReactNode }> = ({
  line,
  note,
}) =>
  note ? (
    <span className={stackedCellCss}>
      <span>{line}</span>
      <span className={metaCss}>{note}</span>
    </span>
  ) : (
    line
  )
