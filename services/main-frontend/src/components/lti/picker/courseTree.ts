import type {
  PickerCourseContent,
  PickerExercise,
  PickerPage,
} from "@/generated/api/types.generated"

/** Something in a course that can be picked, and what is inside it. */
export interface CourseNode {
  /** `null` if it cannot be picked itself. */
  target: string | null
  children: CourseNode[]
}

const exerciseNode = ({ target }: PickerExercise): CourseNode => ({ target, children: [] })

const pageNode = ({ target, exercises }: PickerPage): CourseNode => ({
  target,
  children: exercises.map((exercise) => exerciseNode(exercise)),
})

export const courseTree = (
  target: string,
  { chapters, pages }: PickerCourseContent,
): CourseNode => ({
  target,
  children: [
    ...chapters.map((chapter) => ({
      target: chapter.target ?? null,
      children: [
        ...chapter.exercises.map((exercise) => exerciseNode(exercise)),
        ...chapter.pages.map((page) => pageNode(page)),
      ],
    })),
    ...pages.map((page) => pageNode(page)),
  ],
})

/** The targets of the nodes and of everything inside them, in course order. */
export const targetsIn = (nodes: CourseNode[]): string[] =>
  nodes.flatMap(({ target, children }) => [
    ...(target === null ? [] : [target]),
    ...targetsIn(children),
  ])

/** Whether something is picked together with a thing that contains it. */
export const hasOverlap = (
  { target, children }: CourseNode,
  isPicked: (target: string) => boolean,
): boolean =>
  (target !== null && isPicked(target) && targetsIn(children).some((inner) => isPicked(inner))) ||
  children.some((child) => hasOverlap(child, isPicked))
