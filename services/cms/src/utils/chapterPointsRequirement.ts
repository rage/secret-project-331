import type { Course, CourseModule, DatabaseChapter } from "@/generated/api/types.generated"

/**
 * Whether students need points in some chapter to open the next one or to mark it done. Such a
 * course can't have exercises the teacher reviews after locking.
 *
 * Mirrors `courses::chapter_unlock_conflicts` in headless-lms, which refuses saving such exercises.
 */
export const hasChapterPointsRequirement = (
  course: Pick<Course, "chapter_locking_enabled" | "chapter_unlock_rule">,
  modules: Pick<CourseModule, "id" | "chapter_unlock_points_percentage">[],
  chapters: Pick<DatabaseChapter, "course_module_id" | "unlock_points_percentage_override">[],
): boolean => {
  if (!course.chapter_locking_enabled) {
    return false
  }
  if (course.chapter_unlock_rule === "points_in_previous") {
    return true
  }
  const moduleUnlockPercentages = new Map(
    modules.map((module) => [module.id, module.chapter_unlock_points_percentage ?? null] as const),
  )
  return chapters.some(
    (chapter) =>
      (chapter.unlock_points_percentage_override ??
        moduleUnlockPercentages.get(chapter.course_module_id) ??
        0) > 0,
  )
}
