# Opening exams and courses from Moodle: instructions

Short texts to share with teachers and learners. Administrators: see [Connecting Moodle](./lti-moodle-setup.md).

## For teachers

1. Add the exam to your Moodle course. Either [pick it in Moodle](./lti-moodle-setup.md#pick-content-in-moodle-content-selection), which also publishes an unpublished exam and turns score sending on, or publish it here and [add the activity by hand](./lti-moodle-setup.md#add-the-activity-by-hand).
   Publishing opens the exam to every course on that Moodle: any teacher there can add it.
2. Tell learners to open the activity once before exam day. This connects their accounts while there is time to fix problems.
3. Tell learners to have an account on this site, or to create one when asked.
4. **Tell learners to check which account they are logged in to before they connect.** The connection is permanent from the first click: connecting opens the exam, and after that the learner cannot remove it. Only support (a global administrator) can.
5. Do not use Moodle's "Log in as" to try the activity: you could connect your own account here to that learner. The learner is then refused until support removes the connection.
6. Opening the exam from Moodle does not start it and does not enroll anyone. Learners start it on the exam page within the exam's opening times.
7. Exam scores are sent to Moodle after the exam has ended and, if you grade manually, after you publish the results. No score goes into a grade column before this site has [checked the column](./lti-moodle-setup.md#checking-the-grade-column). See [Grades](./lti-moodle-setup.md#grades).

### Courses

You can also publish a course and link to it, or to a chapter, page or exercise in it, from Moodle. First [publish the course](./lti-moodle-setup.md#publish-a-course-to-a-moodle) here, then [pick the content in Moodle](./lti-moodle-setup.md#courses). Content selection never publishes a course.

- A publication covers every language version, also versions added later. You need the right to edit all of them.
- **A launch from a platform the course is published to stands in for the join code.** A learner who has launched once keeps access to the whole course for good. Unpublishing, unlinking or deactivating the platform does not take it back.
- If anyone may read the course without logging in, a learner can read it from Moodle before logging in. A course with a join code asks them to log in first. See [Course links](#course-links).
- Course scores are sent to Moodle when **Send scores** is on for the course and the Moodle activity has a gradebook column. They are points, running totals that change as the learner works. A link to the whole course can instead [report the completion or the grade](./lti-moodle-setup.md#what-a-link-to-the-whole-course-reports). See [Grades](./lti-moodle-setup.md#courses-chapters-pages-and-exercises) for who gets one and when, and [Checking the grade column](./lti-moodle-setup.md#checking-the-grade-column) if scores wait.

### Known limits on retakes

A learner cannot take an exam again by disconnecting their account and connecting another. The system cannot, however, tell that two accounts belong to the same person:

- A learner starts the exam on one account without Moodle, reads the questions, and then opens it from Moodle with another account.
- Someone takes the exam on an account that was never connected, and another learner then logs in to that account from Moodle and connects it, which gives them the result.
- A learner disconnects an account before opening any exam from Moodle, and connects another. The first account can then still take the exam without Moodle.

To prevent these, link the exam to a course whose completion requirements nobody can meet. Then only learners who have opened the exam from Moodle can start it:

1. Use a course made only for this, because the requirements also apply to completing the course.
2. On the course's **Modules** page, set the default module to require **Points at least** more than the course offers.
3. On the exam's manage page, under **Courses**, add the course with **Add course**. Any other linked course with requirements must be just as impossible to pass, or remove it.

This does not cover:

- A learner who has two Moodle accounts, or an exam opened from two connected Moodle sites (or one that was registered again). Each is treated separately, so do not register a site again during an exam period.

## For learners

**Open the link once before exam day.** The steps below are for exams, and for courses that ask you to log in before you can read them. For other courses see [Course links](#course-links).

1. Open the activity in Moodle. It opens in a new window. If your browser blocks it, use the link Moodle shows. On a phone or tablet it replaces the Moodle page.
2. Log in with your normal account on this site, or choose **Create an account**. Moodle never logs you in here and never creates an account for you. The sign-up form may have your name and email from Moodle filled in; check them and change them if you like. After signing up, choose **Done** to go on. Do this within 30 minutes of opening the activity.
3. The first time, a page asks **Connect these accounts?** It shows:
   - the Moodle site,
   - your name there (or your email, if Moodle sends no name),
   - the account you are logged in to here.
4. **Before you choose Connect and continue, check which account you are logged in to.** The connection is permanent: you cannot remove or change it yourself. Then choose **Connect and continue**. The exam or course page opens.

Later, you only need to be logged in. The activity opens without the question. After connecting through a course link, you keep access to that course, also without its join code.

### Course links

If anyone may read the course, the login page also has **Read without logging in**. Nothing is then connected to you, nothing is sent to Moodle, and the course shows a notice saying so.

- To get your points in Moodle, open the course from Moodle again and log in. You are then asked **Connect these accounts?**, unless they are connected already. Logging in from the course page alone does not connect them.
- If Moodle does not say who you are, you can read the course, but nothing is ever sent to Moodle.

Course scores can reach Moodle only after your accounts are connected, and only if your teacher has set up score sending.

### Back to Moodle

**Back to** your Moodle site's name is in the menu in the top bar, and on the exam page once your exam is over. It is there only if Moodle sent a return address on its own site, in the browser tab the activity opened, until you log out and for at most 12 hours.

### Wrong account

- Before connecting, choose **Use another account** to log in as someone else.
- If the page says **You are logged in with the wrong account**, one of the two is already connected to another account. Choose **Log out and use another account**. If you have no other account or did not connect it yourself, contact support, or ask your teacher to.
- If the page shows no name or email for you on Moodle, check that you are logged in to Moodle as yourself before you connect.
- If someone else is logged in to Moodle on the computer, your results go to them. Log out of Moodle first.

### Connected the wrong account?

Your user settings show the connection under **Connected learning platforms**. Once you have opened or taken an exam through it, you cannot remove it yourself: contact support, or ask your teacher to, as soon as possible. A connection made by opening a course you can remove there yourself.

### If the link does not work

- "This link was already used or has expired": go back to Moodle and open the activity again. You have 30 minutes to log in after opening it.
- Any other error: send your teacher the error code and reference shown on the page.
