import { expect, test } from "@playwright/test"

import { Checkbox } from "@/utils/components/Checkbox"
import { answerQuiz, openCoursePage } from "@/utils/courseMaterialActions"
import { editModule } from "@/utils/courseModules"
import { respondToConfirmDialog } from "@/utils/dialogs"
import { waitForSuccessNotification } from "@/utils/notificationUtils"

// Seeded by `seed_per_chapter_completion_course.rs`.
const COURSE_ID = "b1e6d7a4-9c2f-4d38-8e05-3f6a9c2b1d44"
const COURSE_URL = "http://project-331.local/org/uh-mathstat/courses/per-chapter-completion-course"
const EXAM_COURSE_URL = "http://project-331.local/org/uh-mathstat/courses/per-chapter-exam-course"
const EXAM_URL =
  "http://project-331.local/org/uh-mathstat/exams/d3b7e9f1-2a6c-4e80-9b14-5f9c2e4a3b66"

test.describe("Completion counted per chapter", () => {
  test.describe("as a student", () => {
    test.use({ storageState: "src/states/student1@example.com.json" })

    test("The module completes once every chapter with exercises meets the requirement", async ({
      page,
    }) => {
      await answerQuiz(page, `${COURSE_URL}/chapter-1/exercise-1`, true)
      await answerQuiz(page, `${COURSE_URL}/chapter-2/exercise-1`, true)

      await test.step("Two of three chapters is not enough", async () => {
        await openCoursePage(page, COURSE_URL)
        await expect(page.getByText("Requirement met in 2 of 3 chapters.")).toBeAttached()
        await expect(
          page.getByText("of the points in every chapter that has exercises"),
        ).toBeVisible()
        await page.getByRole("button", { name: /^About chapter 3,/ }).click()
        // The chapter's card says the same in its points badge, whose tip stays closed.
        await expect(
          page
            .getByText("1 more point to meet the 50% completion requirement.")
            .filter({ visible: true }),
        ).toBeVisible()
        await expect(page.getByText("Congratulations!")).toHaveCount(0)
      })

      await test.step("Chapters without exercises and exempt chapters are not listed", async () => {
        await expect(page.getByRole("button", { name: /^About chapter 4,/ })).toHaveCount(0)
        await expect(page.getByRole("button", { name: /^About chapter 5,/ })).toHaveCount(0)
      })

      await answerQuiz(page, `${COURSE_URL}/chapter-3/exercise-1`, true)

      await test.step("The third chapter completes the module without the exempt one", async () => {
        await openCoursePage(page, COURSE_URL)
        await expect(page.getByText("Requirement met in 3 of 3 chapters.")).toBeAttached()
        await expect(page.getByText("Congratulations!").first()).toBeVisible()
      })
    })
  })

  test.describe("with a chapter that has not opened", () => {
    test.use({ storageState: "src/states/student2@example.com.json" })

    test("The unopened chapter keeps the module from completing", async ({ page }) => {
      await answerQuiz(page, `${COURSE_URL}/chapter-6/exercise`, true)
      await openCoursePage(page, COURSE_URL)
      await page.getByRole("button", { name: "Module With Unopened Chapter" }).click()
      await expect(page.getByText("Requirement met in 1 of 2 chapters.")).toBeAttached()
      await expect(
        page.getByRole("button", { name: "About chapter 7, Upcoming Chapter" }),
      ).toBeVisible()
    })
  })

  test.describe("before an exam", () => {
    test.use({ storageState: "src/states/student3@example.com.json" })

    test("The exam names the chapters still missing", async ({ page }) => {
      await test.step("Both chapters are missing at first", async () => {
        await page.goto(EXAM_URL)
        await expect(
          page.getByText("You have not met the requirements for taking this exam."),
        ).toBeVisible()
        await expect(
          page.getByText(
            "Chapters where you don't meet the requirement yet: Chapter 1: First Exam Chapter and Chapter 2: Second Exam Chapter.",
          ),
        ).toBeVisible()
      })

      await answerQuiz(page, `${EXAM_COURSE_URL}/chapter-1/exercise`, true)

      await test.step("Only the unmet chapter is named", async () => {
        await page.goto(EXAM_URL)
        await expect(
          page.getByText(
            "Chapters where you don't meet the requirement yet: Chapter 2: Second Exam Chapter.",
          ),
        ).toBeVisible()
      })

      await answerQuiz(page, `${EXAM_COURSE_URL}/chapter-2/exercise`, true)

      await test.step("With every chapter met the exam can be started", async () => {
        await page.goto(EXAM_URL)
        await expect(page.getByRole("button", { name: "Start the exam!" })).toBeEnabled()
        await expect(
          page.getByText("You have not met the requirements for taking this exam."),
        ).toBeHidden()
        await expect(
          page.getByText(/Chapters where you don't meet the requirement yet/),
        ).toBeHidden()
      })
    })
  })

  test.describe("as a teacher", () => {
    test.use({ storageState: "src/states/teacher@example.com.json" })

    test("Switching a module with completions to per chapter asks first", async ({ page }) => {
      const form = await editModule(page, COURSE_ID, "Module Counted Overall")

      const perChapter = form.getByRole("radio", { name: "In every chapter" })
      await perChapter.click()
      await expect(perChapter).toBeChecked()
      await Checkbox.labelled(
        page,
        "Points for the completion requirement, in each chapter",
        form,
      ).setChecked(true)
      await form
        .getByRole("textbox", { name: "Points for the completion requirement, in each chapter" })
        .fill("25")
      await page.keyboard.press("Tab")
      await page.getByRole("button", { name: "Done" }).click()

      await waitForSuccessNotification(page, async () => {
        await page.getByText("Save changes").click()
        await respondToConfirmDialog(
          page,
          true,
          "Some students have already completed a module whose requirements you changed. Their completions stay. The new requirements apply to everyone else.",
        )
      })

      await page.goto(`http://project-331.local/manage/courses/${COURSE_ID}/overview`)
      await expect(
        page.getByText(/at least 25% of the points in every chapter with exercises/),
      ).toBeVisible()
    })
  })
})
