"use client"

/* oxlint-disable i18next/no-literal-string */

import type { BlockConfiguration } from "@/utils/Gutenberg/types"

import Aside from "./Aside"
import AsideWithImage from "./AsideWithImage"
import Author from "./Author"
import AuthorInnerBlock from "./AuthorInnerBlock"
import ChapterProgress from "./ChapterProgress"
import Chart from "./Chart"
import ChatbotBlock from "./Chatbot"
import CodeGiveaway from "./CodeGiveaway"
import ConditionalBlock from "./ConditionalBlock"
import Congratulations from "./Congratulations"
import CourseChapterGrid from "./CourseChapterGrid"
import CourseObjectiveSection from "./CourseObjectiveSection"
import CourseProgress from "./CourseProgress"
import EmailCallout from "./EmailCallout"
import EmailOneTimeCode from "./EmailOneTimeCode"
import EmailTeacherNewsletter from "./EmailTeacherNewsletter"
import Exercise from "./Exercise"
import ExerciseSettings from "./Exercise/ExerciseSettings"
import ExerciseSlide from "./Exercise/ExerciseSlide"
import ExerciseSlides from "./Exercise/ExerciseSlides"
import ExerciseTask from "./Exercise/ExerciseTask"
import ExerciseCustomView from "./ExerciseCustomView"
import ExerciseInChapter from "./ExerciseInChapter"
import ExpendableContent from "./ExpandableContent"
import ExpendableContentInnerBlock from "./ExpandableContent/ExpandableContentInnerBlock"
import FlipCard from "./FlipCard"
import BackFlipCard from "./FlipCard/BackFlipCard"
import FrontFlipCard from "./FlipCard/FrontFlipCard"
import Glossary from "./Glossary"
import HeroSection from "./HeroSection"
import HightlightBox from "./HighlightBox"
import Iframe from "./Iframe"
import InfoBox from "./InfoBox"
import Ingress from "./Ingress"
import InstructionBox from "./InstructionBox"
import LandingPageCopyText from "./LandingPageCopyText"
import LandingPageHeroSection from "./LandingPageHeroSection"
import Latex from "./Latex"
import LearningObjectives from "./LearningObjectives"
import LockChapter from "./LockChapter"
import LtiTool from "./LtiTool"
import Map from "./Map"
import PagesInChapter from "./PagesInChapter"
import PartnersBlock from "./Partners"
import ResearchFormQuestion from "./ResearchConsentQuestion"
import RevealableContent from "./RevealableContent"
import RevealableHiddenContent from "./RevealableContent//RevealableHiddenContent"
import TableBox from "./TableBox"
import TerminologyBlock from "./Terminology"
import TopLevelPage from "./TopLevelPage"
import UnsupportedBlock from "./UnsupportedBlock"

/**
 * List of custom blocks to be passed on to Gutenberg.
 */
export const blockTypeMapForPages = [
  ["moocfi/aside", Aside],
  ["moocfi/chart", Chart],
  ["moocfi/chapter-progress", ChapterProgress],
  ["moocfi/congratulations", Congratulations],
  ["moocfi/lock-chapter", LockChapter],
  ["moocfi/course-chapter-grid", CourseChapterGrid],
  ["moocfi/course-progress", CourseProgress],
  ["moocfi/exercise-slide", ExerciseSlide],
  ["moocfi/exercise-task", ExerciseTask],
  ["moocfi/exercise", Exercise],
  ["moocfi/exercise-slides", ExerciseSlides],
  ["moocfi/exercise-settings", ExerciseSettings],
  ["moocfi/exercises-in-chapter", ExerciseInChapter],
  ["moocfi/chatbot", ChatbotBlock],
  ["moocfi/glossary", Glossary],
  ["moocfi/hero-section", HeroSection],
  ["moocfi/infobox", InfoBox],
  ["moocfi/latex", Latex],
  ["moocfi/learning-objectives", LearningObjectives],
  ["moocfi/pages-in-chapter", PagesInChapter],
  ["moocfi/unsupported-block-type", UnsupportedBlock],
  ["moocfi/highlightbox", HightlightBox],
  ["moocfi/instructionbox", InstructionBox],
  ["moocfi/tablebox", TableBox],
  ["moocfi/iframe", Iframe],
  ["moocfi/lti-tool", LtiTool],
  ["moocfi/map", Map],
  ["moocfi/author", Author],
  ["moocfi/author-inner-block", AuthorInnerBlock],
  ["moocfi/conditional-block", ConditionalBlock],
  ["moocfi/exercise-custom-view-block", ExerciseCustomView],
  ["moocfi/top-level-pages", TopLevelPage],
  ["moocfi/expandable-content", ExpendableContent],
  ["moocfi/expandable-content-inner-block", ExpendableContentInnerBlock],
  ["moocfi/revelable-content", RevealableContent],
  ["moocfi/revealable-hidden-content", RevealableHiddenContent],
  ["moocfi/aside-with-image", AsideWithImage],

  ["moocfi/flip-card", FlipCard],
  ["moocfi/front-card", FrontFlipCard],
  ["moocfi/back-card", BackFlipCard],

  ["moocfi/code-giveaway", CodeGiveaway],
  ["moocfi/ingress", Ingress],
  ["moocfi/terminology-block", TerminologyBlock],
  ["moocfi/partners", PartnersBlock],
  // ["moocfi/logo-link", LogoLink],
  // oxlint-disable-next-line typescript/no-explicit-any
] as [string, BlockConfiguration<Record<string, any>>][]

export const blockTypeMapForFrontPages = [
  ["moocfi/congratulations", Congratulations],
  ["moocfi/course-chapter-grid", CourseChapterGrid],
  ["moocfi/course-objective-section", CourseObjectiveSection],
  ["moocfi/course-progress", CourseProgress],
  ["moocfi/glossary", Glossary],
  ["moocfi/landing-page-hero-section", LandingPageHeroSection],
  ["moocfi/latex", Latex],
  ["moocfi/top-level-pages", TopLevelPage],
  ["moocfi/unsupported-block-type", UnsupportedBlock],
  ["moocfi/landing-page-copy-text", LandingPageCopyText],
  ["moocfi/iframe", Iframe],
  ["moocfi/lti-tool", LtiTool],
  ["moocfi/map", Map],
  ["moocfi/author", Author],
  ["moocfi/author-inner-block", AuthorInnerBlock],
  ["moocfi/conditional-block", ConditionalBlock],
  ["moocfi/exercise-custom-view-block", ExerciseCustomView],
  ["moocfi/code-giveaway", CodeGiveaway],
  ["moocfi/expandable-content", ExpendableContent],
  ["moocfi/expandable-content-inner-block", ExpendableContentInnerBlock],
  ["moocfi/partners", PartnersBlock],
  // oxlint-disable-next-line typescript/no-explicit-any
] as [string, BlockConfiguration<Record<string, any>>][]

export const blockTypeMapForTopLevelPages = [
  ...blockTypeMapForFrontPages,
  ["moocfi/hero-section", HeroSection],
  // oxlint-disable-next-line typescript/no-explicit-any
] as [string, BlockConfiguration<Record<string, any>>][]

export const blockTypeMapForResearchConsentForm = [
  ["moocfi/research-consent-question", ResearchFormQuestion],
  // oxlint-disable-next-line typescript/no-explicit-any
] as unknown as [string, BlockConfiguration<Record<string, any>>][]

/** Must match the custom blocks in `EmailBlockName` in headless-lms `email_processor.rs`. */
export const blockTypeMapForEmails = [
  ["moocfi/email-callout", EmailCallout],
  ["moocfi/email-one-time-code", EmailOneTimeCode],
  ["moocfi/email-teacher-newsletter", EmailTeacherNewsletter],
  // oxlint-disable-next-line typescript/no-explicit-any
] as unknown as [string, BlockConfiguration<Record<string, any>>][]
