import { selectCourseInstanceIfPrompted } from "@/utils/courseMaterialActions"
import { PROFILE_STUDIES_URL } from "@/utils/creditRegistration"
import { expect, testThatCanFail as test } from "@/utils/nonBlockingTest"
import { runMaterializeTick } from "@/utils/suotarControl"

const COURSE_URL = "http://project-331.local/org/uh-cs/courses/automatic-completions"
const COURSE_PAGE_URL = `${COURSE_URL}/chapter-1/page-1`
const COURSE_NAME = "Automatic Completions"

test.use({
  storageState: "src/states/student4@example.com.json",
})

test("the studies page shows the student's points, result and the registration step left to do", async ({
  page,
}) => {
  test.slow()

  // The default module of this course completes after one attempted exercise worth one point.
  await page.goto(COURSE_URL)
  await selectCourseInstanceIfPrompted(page)
  await page.goto(COURSE_PAGE_URL)
  await page.frameLocator("iframe").getByText("b").click()
  await page.getByRole("button", { name: "Submit" }).click()
  await expect(page.getByText("Good job!")).toBeVisible()
  // The completion is registrable, so the background worker creates a registration waiting for the
  // student number at a moment of its own; ticking now makes the page show it every run.
  await runMaterializeTick(page.request, {
    courseSlug: "automatic-completions",
    userEmail: "student4@example.com",
  })

  await page.goto(PROFILE_STUDIES_URL)

  await expect(page.getByRole("heading", { level: 1, name: "My studies" })).toBeVisible()
  const somethingToDo = page
    .locator("section")
    .filter({ has: page.getByRole("heading", { name: "Something you need to do" }) })
  await expect(somethingToDo.getByText(COURSE_NAME, { exact: false }).first()).toBeVisible()
  await expect(page.getByRole("heading", { name: "Credits that did not go through" })).toHaveCount(
    0,
  )

  // The tile's own label: the ECTS amount itself is on the module row as well.
  await expect(page.getByText("Credits earned")).toBeVisible()

  const courseCard = page
    .getByTestId("profile-course-card")
    .filter({ hasText: COURSE_NAME })
    .first()
  await expect(courseCard.getByRole("heading", { level: 3, name: COURSE_NAME })).toBeVisible()

  // Nothing to open: the progress and the result are on the card as it renders. A module that is
  // already passed states its result instead of drawing a bar towards a threshold it has cleared.
  await expect(courseCard.getByText(/\d+ of \d+ completed/)).toBeVisible()
  await expect(courseCard.getByText("Passed")).toBeVisible()
  await expect(courseCard.getByRole("link", { name: "Go to course" })).toBeVisible()
})
