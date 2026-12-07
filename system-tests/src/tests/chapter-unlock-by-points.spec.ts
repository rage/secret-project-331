import { createHash } from "crypto"

import type { Browser, Page } from "@playwright/test"
import { expect, test } from "@playwright/test"

import { Checkbox } from "@/utils/components/Checkbox"
import { Select } from "@/utils/components/Select"
import { answerQuiz, getExerciseRegion, openCoursePage } from "@/utils/courseMaterialActions"
import { editModule } from "@/utils/courseModules"
import { respondToConfirmDialog } from "@/utils/dialogs"
import { getExerciseTaskFrame, getLocatorForNthExerciseServiceIframe } from "@/utils/iframeLocators"
import { storageStateOf } from "@/utils/languageVersions"
import { waitForSuccessNotification } from "@/utils/notificationUtils"

// Seeded by `seed_points_unlock_course.rs`.
const POINTS_COURSE_ID = "4c4d1f0e-5a3b-4c8e-9a21-6f0b2d9e7c11"
const POINTS_COURSE_URL =
  "http://project-331.local/org/uh-mathstat/courses/chapter-unlock-by-points-course"
const LOCK_COURSE_ID = "7d2e8a61-3f4b-4e0c-8b57-1c9a6e2f4d22"
const LOCK_COURSE_URL =
  "http://project-331.local/org/uh-mathstat/courses/lock-chapter-with-points-course"
const CONFLICT_COURSE_ID = "a8f3c5d2-6e1b-4a97-b0c4-2d5e8f1a9b33"

const STUDENT1_USER_ID = "02364d40-2aac-4763-8a06-2381fd298d79"

const CHAPTER_2_NEEDS_POINTS =
  "To open this chapter, get at least 2 of the 4 points in chapter 1. You have 1 point."

const PEER_REVIEWED_EXERCISE = "Chapter 2 Peer Reviewed Exercise"

/** The ids the seed derives with `SeedContext::v5`, a UUIDv5 in the course's namespace. */
function seededId(courseId: string, name: string): string {
  const hash = createHash("sha1")
    .update(Buffer.from(courseId.replaceAll("-", ""), "hex"))
    .update(name)
    .digest()
  hash.writeUInt8((hash.readUInt8(6) & 0x0f) | 0x50, 6)
  hash.writeUInt8((hash.readUInt8(8) & 0x3f) | 0x80, 8)
  const hex = hash.subarray(0, 16).toString("hex")
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`
}

const newPage = async (browser: Browser, email: string): Promise<Page> => {
  const context = await browser.newContext({ storageState: storageStateOf(email) })
  return context.newPage()
}

async function expectChapterOpen(page: Page, url: string) {
  await openCoursePage(page, url)
  await expect(page.getByRole("button", { name: "Submit" })).toBeVisible()
  await expect(
    page.getByText("You can answer this exercise when this chapter is open."),
  ).toBeHidden()
}

/** `message` is what the exercise says opens the chapter. */
async function expectChapterNotOpen(page: Page, url: string, message: string | RegExp) {
  await openCoursePage(page, url)
  await expect(page.getByText(message).first()).toBeVisible()
  await expect(page.getByRole("button", { name: "Submit" })).toBeHidden()
}

/** The "Not open yet" badge on a chapter grid card, described by what opens the chapter. */
function notOpenBadge(page: Page, chapterNumber: number) {
  return page
    .getByRole("listitem")
    .filter({
      has: page.getByRole("heading", { level: 3, name: new RegExp(`^Chapter ${chapterNumber}:`) }),
    })
    .getByRole("button", { name: "Not open yet" })
}

async function setUnlockPercentage(page: Page, percentage: string, expectWarning: boolean) {
  const form = await editModule(page, POINTS_COURSE_ID, "Default module")
  await form
    .getByRole("textbox", { name: /Points needed to open the next chapter/ })
    .fill(percentage)
  await page.keyboard.press("Tab")
  const warning = form.getByText(
    "Lowering the requirement opens chapters right away for students who now have enough points. Raising it again does not close them.",
  )
  if (expectWarning) {
    await expect(warning).toBeVisible()
  } else {
    await expect(warning).toBeHidden()
  }
  await page.getByRole("button", { name: "Done" }).click()
  await waitForSuccessNotification(page, async () => {
    await page.getByText("Save changes").click()
  })
}

/** Gives one peer review, rating the answer as good. Only the first review needs starting. */
async function reviewAnswer(student: Page, { isFirst }: { isFirst: boolean }) {
  const region = getExerciseRegion(student, PEER_REVIEWED_EXERCISE)
  if (isFirst) {
    await region.getByRole("button", { name: "Start peer review", disabled: false }).click()
  }
  const radio = region.getByRole("radio", { name: "Strongly agree" })
  await expect(async () => {
    await radio.click()
    await expect(radio).toBeChecked()
  }).toPass({ timeout: 15_000 })
  await waitForSuccessNotification(student, async () => {
    await region.getByRole("button", { name: "Submit" }).click()
  })
}

async function setStudentChapterStatus(
  page: Page,
  chapterId: string,
  status: "Unlocked" | "Completed and locked",
) {
  await page.goto(
    `http://project-331.local/manage/courses/${POINTS_COURSE_ID}/user-status-summary/${STUDENT1_USER_ID}`,
  )
  await page.getByTestId(`teacher-edit-chapter-status-${chapterId}`).click()
  const dialog = page.getByRole("dialog", { name: "Edit chapter lock status" })
  const lockStatus = new Select(page, dialog.locator("#teacher-chapter-status-select"), {
    name: "Chapter lock status",
  })
  await lockStatus.chooseOption(status)
  await waitForSuccessNotification(page, async () => {
    await dialog.getByRole("button", { name: "Save" }).click()
  })
}

test.describe("Chapters that open by points", () => {
  // The second test needs the chapter the first opens, and the last one changes the requirement
  // for every student.
  test.describe.configure({ mode: "serial" })

  test("The next chapter opens when the student has enough points", async ({ browser }) => {
    const student = await newPage(browser, "student1@example.com")

    await answerQuiz(student, `${POINTS_COURSE_URL}/chapter-1/exercise-1`, true)

    await test.step("Below the requirement, chapter 2 says what opens it", async () => {
      await openCoursePage(student, POINTS_COURSE_URL)
      await expect(notOpenBadge(student, 2)).toHaveAccessibleDescription(
        "Not open yet. Opens when you have 2 of the 4 points in chapter 1. You have 1.",
      )
      await expectChapterNotOpen(
        student,
        `${POINTS_COURSE_URL}/chapter-2/quiz`,
        CHAPTER_2_NEEDS_POINTS,
      )
    })

    await test.step("The server refuses answers in chapter 2", async () => {
      const exerciseId = seededId(POINTS_COURSE_ID, "ch2:quiz:exercise")
      const response = await student.request.post(
        `http://project-331.local/api/v0/course-material/exercises/${exerciseId}/submissions`,
        {
          data: {
            exercise_slide_id: seededId(POINTS_COURSE_ID, "ch2:quiz:slide"),
            exercise_task_submissions: [],
          },
        },
      )
      expect(response.status()).toBe(403)
      expect((await response.json()).message_key).toBe("chapter_not_unlocked_yet")
    })

    await test.step("Enough points open chapter 2 without a reload", async () => {
      await openCoursePage(student, `${POINTS_COURSE_URL}/chapter-1/exercise-2`)
      const frame = await getLocatorForNthExerciseServiceIframe(student, "quizzes", 1)
      await frame.getByRole("button", { name: "Correct answer" }).click()
      await student.getByRole("button", { name: "Submit" }).click()
      await expect(frame.getByText("Your answer was correct.")).toBeVisible()
      await expect(student.getByText("1 of 1 points")).toBeVisible()
      await openCoursePage(student, POINTS_COURSE_URL)
      await expect(notOpenBadge(student, 2)).toBeHidden()
    })

    await test.step("Chapter 2 is open and chapter 1 can still be answered", async () => {
      await expectChapterOpen(student, `${POINTS_COURSE_URL}/chapter-2/quiz`)
      await expectChapterOpen(student, `${POINTS_COURSE_URL}/chapter-1/exercise-3`)
    })

    await student.context().close()
  })

  test("A chapter the teacher closes stays closed", async ({ browser }) => {
    const student = await newPage(browser, "student1@example.com")
    const teacher = await newPage(browser, "teacher@example.com")
    const chapter2Id = seededId(POINTS_COURSE_ID, "chapter:2")
    const closedText =
      "Your teacher has closed this chapter for you. Ask your teacher if you think this is a mistake."

    await test.step("The student has opened chapter 2", async () => {
      await expectChapterOpen(student, `${POINTS_COURSE_URL}/chapter-2/quiz`)
    })

    await test.step("The teacher closes chapter 2", async () => {
      await setStudentChapterStatus(teacher, chapter2Id, "Completed and locked")
      await expect(teacher.getByTestId(`teacher-chapter-lock-status-${chapter2Id}`)).toContainText(
        "Completed and locked",
      )
    })

    await test.step("The Progress tab marks the chapter as closed by the teacher", async () => {
      await teacher.goto(
        `http://project-331.local/manage/courses/${POINTS_COURSE_ID}/students/progress`,
      )
      await expect(teacher.getByRole("cell", { name: /Closed by teacher\./ })).toBeVisible()
      await expect(teacher.getByRole("cell", { name: /Not open/ }).first()).toBeVisible()
    })

    await test.step("A new correct answer in chapter 1 doesn't reopen it", async () => {
      await answerQuiz(student, `${POINTS_COURSE_URL}/chapter-1/exercise-4`, true)
      await openCoursePage(student, `${POINTS_COURSE_URL}/chapter-2/quiz`)
      await expect(student.getByText(closedText)).toBeVisible()
      await expect(student.getByRole("button", { name: "Submit" })).toBeHidden()
    })

    await test.step("The teacher reopens chapter 2", async () => {
      await setStudentChapterStatus(teacher, chapter2Id, "Unlocked")
      await openCoursePage(student, `${POINTS_COURSE_URL}/chapter-2/quiz`)
      await expect(student.getByText(closedText)).toBeHidden()
      await expect(student.getByRole("button", { name: "Submit" })).toBeVisible()
    })

    await student.context().close()
    await teacher.context().close()
  })

  test("Points waiting for peer review open the next chapter once reviewed", async ({
    browser,
  }) => {
    test.slow()
    const reviewee = await newPage(browser, "student3@example.com")
    const reviewer = await newPage(browser, "student4@example.com")
    const bystander = await newPage(browser, "user@example.com")
    const peerReviewUrl = `${POINTS_COURSE_URL}/chapter-2/peer-review`

    for (const student of [reviewee, reviewer, bystander]) {
      await answerQuiz(student, `${POINTS_COURSE_URL}/chapter-1/exercise-1`, true)
      await answerQuiz(student, `${POINTS_COURSE_URL}/chapter-1/exercise-2`, true)

      await test.step("Answer the peer reviewed exercise", async () => {
        await openCoursePage(student, peerReviewUrl)
        const region = getExerciseRegion(student, PEER_REVIEWED_EXERCISE)
        await getExerciseTaskFrame(region, 1).getByRole("checkbox", { name: "a" }).click()
        await region.getByRole("button", { name: "Submit" }).click()
        await student.getByText("Good job!").waitFor()
      })
    }

    await test.step("The pending review is shown while the chapter waits", async () => {
      await openCoursePage(reviewee, peerReviewUrl)
      await reviewAnswer(reviewee, { isFirst: true })
      await reviewAnswer(reviewee, { isFirst: false })
      await reviewee.reload()
      await expect(
        reviewee.getByText(
          "1 answer waiting for review. Its points count once it has been reviewed.",
        ),
      ).toBeVisible()
      await expectChapterNotOpen(
        reviewee,
        `${POINTS_COURSE_URL}/chapter-4/exercise`,
        /^To open this chapter|^This chapter is not open yet/,
      )
    })

    // The reviewer has only the two other answers to review, so one of them is the reviewee's.
    await test.step("The review opens the chapter after the one without exercises", async () => {
      await openCoursePage(reviewer, peerReviewUrl)
      await reviewAnswer(reviewer, { isFirst: true })
      await reviewAnswer(reviewer, { isFirst: false })
      await expectChapterOpen(reviewee, `${POINTS_COURSE_URL}/chapter-4/exercise`)
    })

    await reviewee.context().close()
    await reviewer.context().close()
    await bystander.context().close()
  })

  test("Lowering the requirement opens chapters for good", async ({ browser }) => {
    const teacher = await newPage(browser, "teacher@example.com")
    const qualifying = await newPage(browser, "student2@example.com")

    await answerQuiz(qualifying, `${POINTS_COURSE_URL}/chapter-1/exercise-1`, true)
    await expectChapterNotOpen(
      qualifying,
      `${POINTS_COURSE_URL}/chapter-2/quiz`,
      CHAPTER_2_NEEDS_POINTS,
    )

    await test.step("The teacher lowers the requirement after a warning", async () => {
      await setUnlockPercentage(teacher, "25", true)
      await expectChapterOpen(qualifying, `${POINTS_COURSE_URL}/chapter-2/quiz`)
    })

    await test.step("Raising it again keeps opened chapters open", async () => {
      await setUnlockPercentage(teacher, "50", false)
      await expectChapterOpen(qualifying, `${POINTS_COURSE_URL}/chapter-2/quiz`)
    })

    await test.step("A new student needs the raised amount", async () => {
      const newStudent = await newPage(browser, "student5@example.com")
      await answerQuiz(newStudent, `${POINTS_COURSE_URL}/chapter-1/exercise-1`, true)
      await openCoursePage(newStudent, POINTS_COURSE_URL)
      await expect(notOpenBadge(newStudent, 2)).toHaveAccessibleDescription(
        "Not open yet. Opens when you have 2 of the 4 points in chapter 1. You have 1.",
      )
      await expectChapterNotOpen(
        newStudent,
        `${POINTS_COURSE_URL}/chapter-2/quiz`,
        CHAPTER_2_NEEDS_POINTS,
      )
      await newStudent.context().close()
    })

    await teacher.context().close()
    await qualifying.context().close()
  })
})

test.describe("Marking a chapter as done with a points requirement", () => {
  test.use({ storageState: "src/states/student1@example.com.json" })

  test("The lock needs enough points", async ({ page }) => {
    const lockPageUrl = `${LOCK_COURSE_URL}/chapter-1/lock-page`

    await test.step("Below the requirement the lock button is disabled", async () => {
      await openCoursePage(page, lockPageUrl)
      await expect(
        page.getByText(
          "You can mark this chapter as done when you have at least 50% of its points. That is 1 point. You have 0.",
        ),
      ).toBeVisible()
      await expect(page.getByRole("button", { name: "Lock Chapter" })).toBeDisabled()
    })

    await test.step("The server refuses the lock", async () => {
      const response = await page.request.post(
        `http://project-331.local/api/v0/course-material/chapters/${seededId(LOCK_COURSE_ID, "chapter:1")}/lock`,
      )
      expect(response.status()).toBe(403)
      expect((await response.json()).message_key).toBe("chapter_points_requirement_not_met")
    })

    await answerQuiz(page, `${LOCK_COURSE_URL}/chapter-1/exercise-1`, true)

    await test.step("With enough points the chapter can be locked", async () => {
      await openCoursePage(page, lockPageUrl)
      await expect(
        page.getByText("You have enough points to mark this chapter as done."),
      ).toBeVisible()
      await page.getByRole("button", { name: "Lock Chapter" }).click()
      await respondToConfirmDialog(page, true, "Are you sure you want to lock this chapter?")
      await page.getByText("Chapter locked").waitFor()
    })
  })
})

test.describe("Exercises the teacher reviews after locking", () => {
  test.use({ storageState: "src/states/teacher@example.com.json" })

  test("Course settings refuse opening chapters by points", async ({ page }) => {
    await page.goto(`http://project-331.local/manage/courses/${CONFLICT_COURSE_ID}`)
    await page.getByRole("button", { name: "Edit", exact: true }).click()
    const dialog = page.getByLabel("Edit course")
    const pointsOption = dialog.getByRole("radio", {
      name: "Chapters open by points",
    })
    await pointsOption.click()
    await expect(pointsOption).toBeChecked()
    await dialog.getByRole("button", { name: "Update", exact: true }).click()
    await expect(
      dialog.getByText(
        /Chapters can't open by points while some exercises are reviewed by the teacher after locking\./,
      ),
    ).toBeVisible()
    await expect(dialog.getByText(/Teacher Reviewed Exercise/)).toBeVisible()
  })

  test("The exercise editor disables the setting in a course that opens chapters by points", async ({
    page,
  }) => {
    const response = await page.request.get(
      "http://project-331.local/api/v0/course-material/courses/chapter-unlock-by-points-course/page-by-path/chapter-1/exercise-1",
    )
    expect(response.ok()).toBeTruthy()
    const pageId: string = (await response.json()).page.id
    await page.goto(`http://project-331.local/cms/pages/${pageId}`)

    const teacherReview = Checkbox.labelled(page, "Teacher reviews answer after locking")
    await expect(teacherReview.getInput()).toBeDisabled()
    await teacherReview.expectChecked(false)
    await expect(
      page.getByText(
        "Chapters in this course need points to open or to be marked as done. Answers reviewed by the teacher after locking get points only after the review, so students could not reach the requirement.",
      ),
    ).toBeVisible()
  })
})
