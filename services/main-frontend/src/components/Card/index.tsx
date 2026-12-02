"use client"

import React from "react"

import IllustrationCard from "./IllustrationCard"
import SimpleCard from "./SimpleCard"

export interface CardExtraProps {
  variant: "simple" | "illustration" | "course"
  title: string
  chapterNumber: number
  url?: string
  bg?: string
  open?: boolean
  allowedToPreview?: boolean
  date?: string
  time?: string
  description?: string
  languages?: string
  backgroundImage?: string | null
  points?: { awarded: number; max: number }
  showLock?: boolean
  isLocked?: boolean
  deadline?: string | null
  exerciseDeadline?: string | null
  exerciseDeadlinesMultiple?: boolean
  /** Sentences about the student's standing in the chapter, shown under the title. */
  notes?: string[]
  /** Points against a per-chapter requirement; drawn above `notes`, which must say the same. */
  requirementBar?: { given: number; max: number; required: number } | null
}

export type CardProps = React.ButtonHTMLAttributes<HTMLDivElement> & CardExtraProps

const variantToComponent = {
  simple: SimpleCard,
  course: SimpleCard,
  illustration: IllustrationCard,
}

const Card: React.FC<React.PropsWithChildren<CardProps>> = (props) => {
  const Component = variantToComponent[props.variant]

  return <Component {...props} />
}

export default Card
