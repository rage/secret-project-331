import { useQuery } from "@tanstack/react-query"
import { useCallback } from "react"

import { getCourseMaterialExerciseNumbersOptions } from "@/generated/course-material-api/@tanstack/react-query.generated"
import { exerciseNumberLabel } from "@/shared-module/common/utils/exerciseNumbers"
import { optionalGeneratedQueryOptions } from "@/utils/optionalGeneratedQueryOptions"

/**
 * Looks up exercise numbers of a course, the same for every viewer. The lookup answers null until
 * the numbers have loaded, so callers render the unnumbered form meanwhile.
 */
export function useExerciseNumbers(
  courseId: string | null | undefined,
): (exerciseId: string) => string | null {
  const query = useQuery(
    optionalGeneratedQueryOptions({
      value: courseId,
      build: (id) => getCourseMaterialExerciseNumbersOptions({ path: { course_id: id } }),
    }),
  )
  const numbers = query.data
  return useCallback((exerciseId: string) => exerciseNumberLabel(numbers, exerciseId), [numbers])
}

/** The exercise's name as staff lists show it: `3.2 Loops`, or the bare name without a number. */
export function numberedExerciseName(number: string | null, name: string): string {
  return number ? `${number} ${name}` : name
}
