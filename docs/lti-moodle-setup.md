# Connecting Moodle

How to let learners open an exam or course material here from a Moodle course. Moodle calls this an External tool activity.

The steps and names below were tried with Moodle 5.1.10 in English. What could not be tried is marked "to be verified". Names differ between Moodle versions.

See also [instructions for teachers and learners](./lti-instructions.md) and [what is implemented](./lti-conformance.md).

## Before you start

- Both sites are reachable from the internet over HTTPS.
- LTI is enabled on this site (`LTI_ENABLED`, see [LTI 1.3](./lti.md#configuration)).
- You need a Moodle administrator and a global administrator here.
- Every launch opens in a new window. Nothing is shown inside the Moodle page.

The other direction is described at the end: [external tools in our courses](#external-tools-in-courses-here) and [Moodle as such a tool](#moodle-as-an-external-tool).

## This site's addresses

Replace `<this site>` with the address of this site.

| Purpose                             | Address                                         |
| ----------------------------------- | ----------------------------------------------- |
| Tool URL, redirect (launch) address | `https://<this site>/api/v0/lti/tool/launch`    |
| Login initiation                    | `https://<this site>/api/v0/lti/tool/login`     |
| Public keys (JWKS)                  | `https://<this site>/api/v0/lti/tool/jwks.json` |
| Dynamic registration                | A single-use link, made for each platform       |
| Content Selection URL               | `https://<this site>/api/v0/lti/tool/deep-link` |

Most of these are also shown here when you add a platform, under "Values to enter in the platform".

Content selection (deep linking) lets a teacher pick exams and course content in Moodle instead of copying a custom parameter.

The **Content Selection URL** must be exactly the address above: not empty, not the launch address, and without a trailing slash. With any other value, every choice ends with a message to open the content selection again, and nothing is added. The redirect URI stays the launch address.

The oldest supported Moodle is 5.1.

## Manual registration

### 1. Moodle administrator: add the tool

1. Go to **Site administration > Plugins > Activity modules > External tool > Manage tools**.
2. Choose **configure a tool manually**.
3. Fill in:

| Moodle field                                 | Value                                                    |
| -------------------------------------------- | -------------------------------------------------------- |
| Tool name                                    | Any name, for example the name of this site              |
| Tool URL                                     | The launch address above                                 |
| LTI version                                  | LTI 1.3                                                  |
| Public key type                              | Keyset URL                                               |
| Public keyset                                | The public keys address above                            |
| Initiate login URL                           | The login initiation address above                       |
| Redirection URI(s)                           | The launch address above                                 |
| Default launch container                     | **New window**                                           |
| Supports Deep Linking (Content-Item Message) | On, to let teachers pick content in Moodle               |
| Content Selection URL                        | The Content Selection URL above, exactly                 |
| Tool configuration usage                     | **Show in activity chooser and as a preconfigured tool** |

4. Under **Privacy**, set **Share launcher's name with tool** and **Share launcher's email with tool** to **Always**. They are shown to the learner when linking accounts and suggested in the [sign-up form](./lti-instructions.md#for-learners). They are saved here only if the learner signs up with them.
5. Under **Privacy**, set **Accept grades from the tool** to **Always**. Otherwise a teacher who adds an activity by hand has to tick **Allow … to add grades in the gradebook** in it, also when giving it a grade later, and [turning that off and on](#checking-the-grade-column) stops the scores for up to a day.
6. Under **Services**, set **IMS LTI Assignment and Grade Services** to **Use this service for grade sync only**. This site then sends scores and [checks the grade columns](#checking-the-grade-column). Without that check it sends nothing.
7. Save.

The default launch container must be **New window**, because neither the content picker nor the teacher can choose it. On phones and tablets Moodle replaces the whole page instead (to be verified).

If **Tool configuration usage** is left at another value, teachers do not find the tool when adding an activity. An editing teacher can then turn on **Show in activity chooser** for it on the course's **LTI External tools** page, unless the site has taken away that right.

### 2. Moodle administrator: send these to the global administrator here

Open the tool's **View configuration details** and copy:

- Platform ID
- Client ID
- Deployment ID
- Public keyset URL
- Access token URL
- Authentication request URL

### 3. Global administrator here: add the platform

1. Open `https://<this site>/manage/lti/platforms` and choose **Add platform**.
2. Fill in:

| Field here                 | Value from Moodle                                                 |
| -------------------------- | ----------------------------------------------------------------- |
| Name                       | A name teachers will recognize                                    |
| Issuer                     | Platform ID                                                       |
| Client ID                  | Client ID                                                         |
| Authentication request URL | Authentication request URL                                        |
| Access token URL           | Access token URL. Leave empty for a platform that takes no scores |
| Token audience             | Leave empty                                                       |
| Key set URL (JWKS)         | Public keyset URL                                                 |

3. Save. A platform added by hand is active at once.
4. On the platform's page, under **Deployments**, add the Deployment ID. Launches fail without it.

**Other allowed addresses** (saving new ones on an active platform asks for confirmation) is only for a platform that uses several sites, for example one issuer and sign-in address for all schools but grade services on each school's own address. List those sites, one per line, such as `https://school.example.com`: the access token, scores and learners may be sent there.

The platform is not tied to an organization. Anyone who may edit an exam can publish it to any active platform.

The lock against retaking an exam with another account works per registration. So publish an exam to one platform only, and do not register a platform again during an exam period.

### 4. Global administrator here: check the connection

On the platform's page, under **Connection to the platform**, choose **Check connection**. It asks Moodle for an access token, and reads the grade columns of a course that has been opened from it. Nothing is changed in Moodle.

The results are shown for **Access token** and **Line items** (grade columns):

| Result                                                                | Meaning and what to do                                                                                                                                                                                                                                                                                                  |
| --------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Works**                                                             | The service answered                                                                                                                                                                                                                                                                                                    |
| **Not checked: no opened link has given an address that can be used** | Open an activity from Moodle and check again. If it stays, check the services in step 1 (point 6). An address on another host than the issuer, authentication request URL or access token URL is not used, and the launch log names it. If the platform really uses that host, add it under **Other allowed addresses** |
| **Not checked: the platform does not let this app read this**         | The platform offers no right to read grade columns, so which column a link has cannot be confirmed and no scores are sent. The platform's administrator can allow it in the tool's services                                                                                                                             |
| **Not checked: the platform may not be sent more requests yet**       | Try again after the time shown                                                                                                                                                                                                                                                                                          |
| **The platform refused**                                              | Moodle said no. Check the values above and the tool's services and privacy settings in Moodle                                                                                                                                                                                                                           |
| **No usable answer**                                                  | No access token or no proper reply. Check the addresses above and that Moodle is reachable                                                                                                                                                                                                                              |
| **Something failed on this server**                                   | Look at this site's logs                                                                                                                                                                                                                                                                                                |

**The registration is not finished, so nothing could be checked** means that values are missing from the form.

**Sending scores** shows whether sending is **Not paused**, or is **Paused** or **Trying again** because requests to the platform keep failing. Single scores can fail even when it is not paused: **Check connection** tells whether the platform answers. Scores wait during a pause. If everything that was checked works, a pause ends early; correcting the values above does not end it by itself. **Requests to this platform** opens the log of the requests. The list of platforms shows **Sending scores** too, with the last successful launch and how many were refused in 24 hours.

## Dynamic registration

Moodle and this site fill in the values themselves.

1. A global administrator here opens `https://<this site>/manage/lti/platforms`, chooses **Add platform**, and under **Register through a link** gives a name and saves.
2. On the platform's page they choose **Create link** and send it to the Moodle administrator. The link is shown only until the page is left, works once and for 7 days. Creating a new link or saving a change to the registration cancels it.
3. The Moodle administrator pastes it into the **Tool URL** box on **Manage tools** and chooses **Add LTI Advantage**. A page of this site opens inside the Moodle page. It closes at once when it succeeds, and otherwise says why it failed. The tool then shows in **Manage tools** as **Pending**.
4. In Moodle, the administrator chooses **Activate** on the tool, then edits it and sets **Default launch container** to **New window**, **Tool configuration usage** to **Show in activity chooser and as a preconfigured tool** and **Accept grades from the tool** to **Always**. The Content Selection URL, the services and the sharing of names and emails are already right.
5. The global administrator checks on the platform's page which platform answered, adds the deployment ID under **Deployments** if it is missing (Moodle sends it), and activates the registration. It stays pending until then.

The registration asks Moodle for the learner's name and email, and for the right to send scores and read grade columns.

A platform whose addresses are on several hosts can register through a link too: list the other sites under **Other allowed addresses** of the draft before creating the link. The platform's answer never adds to that list.

**Do not register a connected Moodle again.** Neither **Update** in Moodle nor **Register as a new external tool** is safe: Moodle resets the launch container to embedded, the tool configuration usage to preconfigured only, the custom parameters to empty, grade synchronisation to sync only, and name and email sharing to **Always** (to be verified). If someone did, set these back as above.

## Changing or removing a platform

To stop a platform for a while, choose **Deactivate**: everything is kept and works again after activating it. **Delete** also removes the platform's publications, links, account connections and unsent scores, and they do not come back when it is registered again. The confirmation lists what is lost.

## Add content to a Moodle course

A teacher can pick the content in Moodle with content selection, or publish it here and add the activity by hand. A course has to be published here first; an exam can also be published by content selection.

## Pick content in Moodle (content selection)

The teacher needs an account here with the right to edit what they pick, and pop-ups must be allowed for this site.

1. In Moodle, turn edit mode on, choose **+** in a section, then **Activity or resource**, this site's tool by its name, and **Add**.
2. Choose **Select content**.
3. In the dialog inside Moodle, press **Choose content**. A new window opens. Keep the Moodle page open.
4. In the new window, log in with your own account here. The first time, confirm that your Moodle account and this account belong together.
5. Choose the content and press **Add to the platform**. Moodle may let you choose only one. **Cancel without adding** adds nothing.
6. The window closes by itself. Back in Moodle, one chosen item fills in the activity's name, custom parameter and maximum grade: choose **Save and return to course**. Several items are listed first, and are all added when you save.

At most 200 items can be added at a time. To add more, open the content selection again.

### Exams

Under **Exams** the list shows every exam you may edit.

**Picking an exam that is not yet published to your Moodle publishes it and turns score sending on.** The list says so for each such exam. Publishing has the effects described [below](#1-teacher-here-publish-the-exam). To undo it, open the exam's manage page here, find **Opening this exam from other platforms** and choose **Stop publishing**, or **Stop sending scores** to keep it open. See [Grades](#grades). Picking an already published exam leaves its settings as they are.

### Courses

- Only courses already [published to your Moodle](#publish-a-course-to-a-moodle) are listed. Unlike with exams, content selection never publishes a course.
- You need the right to edit the language version you pick from. Drafts and hidden pages are not offered.

Choose a version under **Course**. **Content of** that course then lists:

| In the list                          | What you pick                                   |
| ------------------------------------ | ----------------------------------------------- |
| **The whole course**                 | The course                                      |
| **Chapter 1: …**                     | The chapter's front page                        |
| **Pages and exercises in chapter 1** | Single pages and exercises; open it to see them |
| **Pages outside chapters**           | Single pages and exercises outside any chapter  |

- A chapter without a front page cannot be added itself.
- **Choose every chapter** picks all chapters at once. It is shown only if Moodle takes several items.
- **Some of your choices include others** warns that you picked something together with a thing inside it. Moodle's gradebook may then show the same points in several columns. You can still add them.
- Choices count only for the course that is shown. To add from a second course, open the content selection again.
- When **Send scores** is on for that platform, each item asks Moodle for a gradebook column with the maximum points in the version you pick from, or 100 if there are more. Scores are scaled to the column: 170 of 340 points shows as 50 of 100. For an item that gives no points this site asks for no column, but Moodle still makes one of 100 points if **Accept grades from the tool** is **Always**. In the activity's settings, set the grade type to **None** to remove it. With Moodle's **Natural** aggregation a column weighs as much as its maximum, so set weights in the gradebook if exercises over 100 points should weigh more. Picking course content never turns [score sending](#grades) on.

A picked course or exercise opens in the learner's language version, as in [the table below](#what-a-custom-parameter-can-open).

### If the choice is lost

If the choice is lost, for example because a window was closed or the connection dropped, check the Moodle course first. If the activity is not there, open the content selection from Moodle again. An exam may already have been published.

### Known limits

- A platform is refused if Moodle's return address is on another host than its issuer, authentication request URL or an [allowed address](#3-global-administrator-here-add-the-platform) (`invalid_claims`).
- The page inside the Moodle dialog is in English only.
- Content selection works in Chromium and in Firefox with strict tracking protection. It has not been tried in Safari (to be verified).

## Add the activity by hand

### 1. Teacher here: publish the exam

1. Open the exam's manage page, `https://<this site>/manage/exams/<exam id>`.
2. Under **Opening this exam from other platforms**, choose **Publish** next to your Moodle. The section appears only when there is an active platform.
3. Copy the custom parameter shown below the list. It looks like `target=exam:<exam id>`.

Publishing opens the exam to every course on that platform: any teacher there can add it.

Publishing is required: without it the launch is refused. Publishing also lets learners who open the exam from Moodle take it even if they do not meet the requirements of the linked courses.

**Stop publishing** stops new launches only. Learners who already opened the exam from Moodle can still take it.

### 2. Teacher in Moodle: add the activity

1. Turn edit mode on, choose **+** in a section, then **Activity or resource**, this site's tool by its name, and **Add**.
2. Give the activity a name.
3. Choose **Show more** and paste the line into **Custom parameters**.
4. Under **Grade**, choose **Point** as the type and give a maximum grade. If **Allow … to add grades in the gradebook** is shown, tick it first.
5. Save and open the activity once to check it.

The activity name and the exam are tied only by the custom parameter. A copy of the activity in the same Moodle opens the same exam. Read [Copying a Moodle course for a new term](#copying-a-moodle-course-for-a-new-term) before reusing a course.

## Publish a course to a Moodle

Publish the course, then pick from it with [content selection](#courses) or add the activity by hand.

### 1. Teacher here: publish the course

1. Open the course's LTI page, `https://<this site>/manage/courses/<course id>/other/lti`.
2. Under **Opening this course from other platforms**, choose **Publish** next to your Moodle. You need the right to edit every language version of the course.
3. To add the activity by hand, copy the custom parameter shown below the list. It looks like `target=course:<course language group id>`.

A publication covers every language version of the course, also versions copied or joined to the others later.

**A launch from a platform the course is published to stands in for the join code.** Anyone who has opened the course, or anything in it, from there can view the whole course in every language version. That access is permanent: unpublishing the course, unlinking the account or deactivating the platform does not take it back. Any teacher on that Moodle can add the course, not only you.

**Publish** also turns score sending on; **Stop sending scores** turns it off. See [Grades](#grades).

**Stop publishing** stops new launches only.

### 2. Teacher in Moodle: add the activity

Use [content selection](#pick-content-in-moodle-content-selection), or add an External tool activity as for [an exam](#2-teacher-in-moodle-add-the-activity), with the course's custom parameter.

### What a custom parameter can open

Content selection fills the parameter in for you. This table is for adding an activity by hand.

| Custom parameter                               | Opens                                           |
| ---------------------------------------------- | ----------------------------------------------- |
| `target=course:<course language group id>`     | The course, in the learner's language version   |
| `target=chapter:<chapter id>`                  | The chapter's front page                        |
| `target=page:<page id>`                        | The page                                        |
| `target=exercise:<exercise language group id>` | The exercise, in the learner's language version |

All four need the course to be published. The LTI page shows the course line; for a chapter, page or exercise, use content selection. A page's id is also in the address of its editor, `/cms/pages/<page id>`.

- A learner who already studies one language version of the course gets that version, even when the parameter names a chapter or page of another. If their version lacks the content, they get one that has it.
- Otherwise a course or exercise opens in the version matching Moodle's language, else in the oldest.
- Drafts are never opened.
- A course that anyone may read can be [read without logging in](./lti-instructions.md#course-links). Such a visitor gets the version matching Moodle's language, else the oldest, and nothing is recorded or sent to Moodle until they open the activity again and connect their account.
- After connecting, the learner is enrolled in the course automatically if it has one course instance and asks no questions at enrollment. Otherwise the course asks them as usual.

## Grades

### Exams

Exam scores are sent to Moodle when **Send scores** is on for that platform, the activity accepts grades and its grade column has [passed the check](#checking-the-grade-column).

- Scores are sent as points out of the total of the exam's exercises.
- Nothing is sent before the exam has ended.
- For a manually graded exam, nothing is sent before the teacher has published the results. Answers can be graded once the learner has ended the exam, or five minutes after their time has run out or the exam has closed.
- A learner who opened the exam but answered nothing gets a score only if the teacher has published a grade for them, for example 0. Until then the column stays empty.
- Nothing is sent for teacher testing.
- You can turn sending on later, with the publish button or the picker. The scores of learners who have already opened the exam from that Moodle are then sent too, under the same rules.

### Courses, chapters, pages and exercises

Scores are sent when **Send scores** is on for that platform on the course's LTI page and the activity has a gradebook column that has [passed the check](#checking-the-grade-column). If you turn sending on later, the scores of learners who have already opened something in the course from that Moodle are sent too.

**Content picked while Send scores was off** has no gradebook column with the right maximum, because content selection asks for one only if sending is on when you pick. If **Accept grades from the tool** is **Always**, Moodle makes a column of 100 points instead; otherwise there is none. To get scores for it:

1. In Moodle, edit the activity and give it a grade: tick **Allow … to add grades in the gradebook** if it is shown, choose **Point** as the type, and set the maximum. Do this first, because Moodle locks the type and the maximum once there are grades.
2. On the course's LTI page here, choose **Send scores** for that platform.
3. Open the activity once from Moodle, so that this site learns of the column.

When the column has passed the check, the scores of learners who opened the activity before are sent too.

**Who gets a score:** a learner who has connected their accounts and opened the activity from Moodle.

**What is sent:** the learner's points out of the points of all exercises in what the activity opens. A link to the whole course can [report something else](#what-a-link-to-the-whole-course-reports).

- A course counts the exercises in its chapters. Exercises outside chapters do not count.
- A chapter counts the chapter's exercises, and a page the page's.
- One language version counts: the one the learner currently studies in, if they have started anything there that the activity covers, otherwise the one they last worked in. Points of two versions are never added together. So a link that names an English chapter also gives a score to a learner who works in the Finnish version.
- A page or chapter counts in another version only if the page, or the chapter's front page, is linked between the versions. Without that link, work in that version does not count for this activity.
- Points you give by hand count in place of the automatic ones.
- Points the account already has count, including answers given before the accounts were connected.

**Maximum:** with points, a gradebook column keeps the maximum of the version the teacher picked. A score from another version comes with that version's own maximum, and Moodle scales it: 15 of 20 shows as 7.5 in a column of 10.

**Changing language versions:** joining a course to a language group or splitting it off, and linking or unlinking pages or exercises between versions, sends the changed scores of learners who worked in what moved.

The changed scores are sent in the background, which for a very large course can take hours.

- If a learner has no started work left under the link, their grade stays in Moodle. After a split or an unlink, choosing **Send again** for the link clears it (to be verified).
- Split a course off before publishing it to Moodle.
- A join or split doesn't carry the course's publication over. Afterwards, open the course's LTI page and publish the course to every Moodle where it isn't published yet. A new publication [reports points](#what-a-link-to-the-whole-course-reports), so choose **Completion** or **Grade** there again if the course had that. Then add the link to the whole course again in Moodle. Links to its chapters, pages and exercises open again once it is published. The old link to the whole course opens only the language versions that the course left, or stops opening if it left none.

**When:** shortly after the learner's points or completion change, and within a day after a teacher changes the content, such as an exercise's points. Points are a running total, not a final grade. After a reset the new total is sent, or the grade is cleared if nothing is left.

A grade that somebody types in Moodle's gradebook stays there, also when the score here changes, is reset or is sent again. To let the scores from here through, remove the override in Moodle's gradebook and then choose **Send again**. Deleting a course here leaves its grades in Moodle.

**No score is sent:**

- while **Send scores** is off for that platform, or after **Stop publishing**. Scores already in Moodle stay there.
- for an activity without a gradebook column, or until its column has [passed the check](#checking-the-grade-column).
- for a link whose scores have been [stopped](#stopping-the-scores-of-one-link).
- for a learner who has not connected their accounts, or whose connection was removed.
- for a learner who has not opened that activity from Moodle.
- with points: before the learner has started an exercise that counts, or if the exercises that count are worth no points.
- with completion or grade: while the learner has neither started an exercise nor has a completion.

#### What a link to the whole course reports

A link to the whole course reports points unless you choose otherwise. Links to a chapter, a page or an exercise always report points.

To choose, open the course's LTI page. Each platform that scores are sent to shows **What a link to the whole course reports**. Choose **Change what is reported** there, pick a choice and confirm. You need the right to edit every language version of the course.

| Choice         | What Moodle gets                                                                                                          |
| -------------- | ------------------------------------------------------------------------------------------------------------------------- |
| **Points**     | The points the learner has so far                                                                                         |
| **Completion** | 1 of 1 when the learner has passed the course, 0 of 1 when they have failed it, and no grade until then                   |
| **Grade**      | The grade of the completed course out of 5, or 0 for a fail. A pass without a grade is sent as completed, without a grade |

- What counts is the completion of the course's default module, in any language version. A fail for confirmed cheating counts before anything else, then the best pass that waits for nothing.
- A completion under review, or one that waits for other modules, is sent as not completed: no grade, like a course in progress.
- A link you pick while **Completion** is chosen asks Moodle for a column with a maximum of 1, and with **Grade** 5.
- Changing the choice sends the scores of everyone who has opened the whole course from that Moodle again. Grades that Moodle already has are replaced, or cleared where there is nothing to report.
- A column that already exists keeps its maximum. Moodle scales what is sent to it: in a column of 100, a pass with **Completion** shows as 100, and a grade of 3 out of 5 with **Grade** as 60.

### Checking the grade column

In Moodle a learner can change which grade column a launch names, so this site asks Moodle whether a column belongs to the activity before any score goes there. The check is made soon after somebody, also you, has opened the activity from Moodle with connected accounts, even if there is no score to send yet. So open an exam's activity yourself well before the exam, and look a few minutes later whether one of these messages is shown. Without one the column has passed.

For a course, the message is in the table **Scores sent to platforms**, under **State**. For an exam it is in the section of the same name on the exam's manage page.

| Message                                                                                                                                                                                                                | What happens to scores         | What to do                                                                                                                                 |
| ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------ |
| **We are checking with the platform that the grade column belongs to this link. Scores wait until then.**                                                                                                              | They wait                      | Wait a few minutes. If it stays, ask the global administrator to [check the connection](#4-global-administrator-here-check-the-connection) |
| **The grade column that the platform named belongs to another activity or address. Scores wait until the link is opened with its own column.**                                                                         | They wait                      | Open the activity from Moodle again. If it stays, ask the global administrator: Moodle's address may have changed                          |
| **The platform does not let us check which link its grade column belongs to, so no scores are sent there. Ask its administrator to let this tool read grade columns, and then open the link from the platform again.** | None are sent                  | As it says, see [step 1](#1-moodle-administrator-add-the-tool)                                                                             |
| **The platform does not say which link its grade column belongs to, so no scores are sent there.**                                                                                                                     | None are sent                  | Ask the global administrator                                                                                                               |
| **The grade column was removed on the platform. Open the link from the platform again to tell us the new one. It can take up to a day before opening the link helps.**                                                 | None are sent                  | Give the activity a grade again if it has none, then open it from Moodle [the next day](#checking-the-grade-column)                        |
| **The link has no grade column on the platform.**                                                                                                                                                                      | None are sent                  | Give the activity a grade in Moodle, then open it from Moodle                                                                              |
| **A launch named a grade column of another activity. No scores are sent to it.**                                                                                                                                       | They go on to the right column | Nothing                                                                                                                                    |

- When a new column passes, the scores of everyone who has opened the activity are sent there. Scores already in an old column stay in it.
- A removed column is noticed when the next score cannot be delivered. Unticking **Allow … to add grades in the gradebook** removes the column and its grades, and ticking it again makes a new one. Moodle does not tell this site the new column until its daily task **LTI Assignment and Grade Services table cleanup** has run, or a Moodle administrator runs it. Open the activity from Moodle after that.

Global administrators get a daily mail about scores that were given up or have failed for a day, grade columns that cannot be used, and platforms or links that have kept failing for over an hour while scores wait. It is sent only if this site has an email template for it.

## Copying a Moodle course for a new term

A copied activity still opens the same thing here: Moodle copies its custom parameter. On the same Moodle nothing needs publishing again. Each copy gets a grade column of its own.

### Before you copy

1. Copy without user data.
2. Decide whether the new term uses the same course here or a new one. The same goes for each exam.

**The same course or exam here:**

- Returning learners bring what they already have: their points, completions and exam results reach the new Moodle course once they open the activity there. An exam that they have taken, they cannot take again.
- Last year's gradebook still changes for the learners who opened an activity there, so save a copy of it first. If it should get no more scores, [stop](#stopping-the-scores-of-one-link) its links. Until you do, new work here changes its grades, and a progress reset can clear them.

**A new course or exam here:** the copied activities still open last year's. Publish the new one and pick each activity again. A copied link to last year's exam also gives this term's learners the right to take that exam.

### After you copy

Open each activity once, so that its [grade column is checked](#checking-the-grade-column).

A grade that was copied with user data opens the learner's work only after that learner has opened the copy.

Locking last year's gradebook makes Moodle refuse new scores for it.

### Duplicating an activity

A duplicate in the same Moodle course has a grade column of its own. A learner who opens both gets the points in both, so they count twice in the course total.

### For the Moodle administrator

- Add the tool for the whole site, as in [step 1](#1-moodle-administrator-add-the-tool), not inside a course. A tool added inside one course stops working in a copy of it in another course (to be verified).
- If the same Moodle site moves to another address, edit its registration: connections, links and scores stay. Then open each activity once from the new address. Until then its scores wait, because the grade columns that this site knows are at the old address. Saving another issuer asks for confirmation, because people are recognized by their Moodle user IDs, and those of a different site would be taken for the old one's.
- Another Moodle site needs its own registration here and its own publications. A course restored there is refused until then, and its teachers may have to choose the tool in each activity again (to be verified).

## When something goes wrong

### A learner connected the wrong account

A connection made by opening an exam is permanent from the first click. The learner and the teacher cannot remove it. Support (a global administrator) can: open `https://<this site>/manage/users/<user id>`, and under **LTI account links** choose **Remove** next to the platform.

A connection made by opening a course, or through content selection, can be removed in the user settings until an exam is opened or taken through it.

Before removing it, check whether the account already started the exam. Removing the connection lets the learner connect another account, and so take the exam again.

An account that opened or took an exam from Moodle keeps its connection also when the account is deleted. Then find the connection by Moodle user ID on `https://<this site>/manage/lti/user-links`, and choose **Remove** there. You cannot remove your own connection after an exam, another administrator has to.

The learner may see **You are logged in with the wrong account**, with the code `account_conflict`. First check that they are logged in to the right account here and in Moodle. If they are, send them to support.

### A score did not arrive

First check the [connection to the platform](#4-global-administrator-here-check-the-connection) and the cases where [no score is sent](#grades).

**Sent, but Moodle's column is empty:** the activity's **Grade** type is **None**, and Moodle accepts scores without showing them. Edit the activity, choose **Point** as the type and save. The scores that were already sent then show. If the gradebook shows a grade that differs from the score here, somebody may have typed it there: see [Grades](#courses-chapters-pages-and-exercises).

**Exams.** The exam's manage page has the section **Scores sent to platforms**, with a table for each link to the exam, named by the platform, the Moodle course and the activity. Above the table is what is wrong with the link's [grade column](#checking-the-grade-column), if anything. The table shows each student's score; **Student** is their name and email and links to the user's page:

| **State**           | Meaning                                                                                                  |
| ------------------- | -------------------------------------------------------------------------------------------------------- |
| **Waiting**         | Not sent yet. **Detail** may say why, see below                                                          |
| **Trying again**    | An attempt failed and another follows. **Detail** shows why                                              |
| **Sent**            | Moodle accepted the score, at the time under **Sent**                                                    |
| **Not sent**        | Sending was given up. **Detail** shows why                                                               |
| **Nothing to send** | There is no score, or sending is off, the activity has no grade column or the accounts are not connected |

| **Detail**                                                              | What to do                   |
| ----------------------------------------------------------------------- | ---------------------------- |
| **The exam has no end time.**                                           | Set an end time for the exam |
| **Scores are sent after the exam has ended.**                           | Wait                         |
| **The exam has just ended. Scores go out a few minutes after the end.** | Wait                         |
| **An answer has no grade yet.**                                         | Grade the answer             |
| **A grade is not published yet.**                                       | Publish the grades           |
| **Automatic grading is not finished.**                                  | Wait                         |

If Moodle refused the score, **Detail** says why, with Moodle's answer below it:

| Moodle's answer | Usual cause                                                                 | What to do                                                           |
| --------------- | --------------------------------------------------------------------------- | -------------------------------------------------------------------- |
| 400             | The learner is not enrolled in the Moodle course with a role that is graded | Enrol them                                                           |
| 401             | Moodle's web server drops the `Authorization` header (to be verified)       | Ask the server's administrator to pass it on                         |
| 403             | The tool may not send scores (to be verified)                               | Check **Services** in [step 1](#1-moodle-administrator-add-the-tool) |
| 404             | The grade column was removed                                                | See [Checking the grade column](#checking-the-grade-column)          |
| 500             | The grade or the column is locked                                           | Unlock it, then choose **Send again**                                |

A score that Moodle refuses is tried for 7 days by default, one of a person who did not open the link as a student only once. While Moodle does not answer at all, scores wait and none are given up.

**Send again** in the table queues that student's score to be computed and sent again, and checks again a [grade column](#checking-the-grade-column) that is waiting, refused or removed. Use it when you have fixed the cause of **Not sent**, or when the score is missing in Moodle although it shows **Sent**. The same rules apply as the first time. The button is there only while scores are sent to the platform. The button above the table does the same for everyone who has opened the link.

**Courses, chapters, pages and exercises** are in the table **Scores sent to platforms** on the course's LTI page. It is there only while **Send scores** is on for at least one platform, and you need the right to teach every language version of the course. Each row is a link that someone has opened. It shows what the link **Opens**, the **Platform** with the names of the Moodle course and activity, and the numbers of learners whose score is **Waiting** or **Not sent**. The table names no learners.

**Send again** asks first, then sends the scores of everyone who has opened the link. It also clears the grade of anyone who has no work left under the link (to be verified). **State** says why scores are not being sent, such as a [grade column](#checking-the-grade-column) or the latest refusal. For the full error, a global administrator here looks under **Service calls** on `/manage/lti/launches`.

### Stopping the scores of one link

You can stop the scores of one link, for example one in last year's Moodle course. Under **Scores sent to platforms**, on the course's LTI page or the exam's manage page, choose **Stop** for it and confirm. **Start again** ends the stop. This takes the right to edit the exam, or every language version of the course.

- **While stopped,** nothing is sent through the link: no scores and no clearing of grades. Grades already in Moodle stay, and learners can still open the content.
- **After Start again,** the current scores of everyone who has opened the link are sent. Grades of work that was reset are cleared, and grades typed in Moodle stay.
- A link added later is not stopped.

### Error codes

A failed launch shows an error code and usually a reference. Give both to the global administrator here, who finds the launch by the reference under **Launches** on `https://<this site>/manage/lti/launches`, with what was wrong in it. The codes are listed in [LTI 1.3](./lti.md#error-codes).

| Code                                            | Check                                                               |
| ----------------------------------------------- | ------------------------------------------------------------------- |
| `unknown_registration`, `registration_inactive` | Platform ID and client ID; the registration is active               |
| `unknown_deployment`                            | The deployment ID is added to the platform                          |
| `invalid_target`, `target_not_found`            | The custom parameter is pasted correctly                            |
| `target_not_published`                          | The exam or course is published to this platform and is not a draft |
| `state_mismatch`                                | The browser blocked a cookie; open the activity in a new window     |

If Moodle shows the launch inside its page, this site shows a button that opens a new window. Set the launch container to New window to avoid the extra step.

## External tools in courses here

Courses here can open tools that run elsewhere, in a page or an exercise. This is off unless `LTI_TOOLS_ENABLED` is set (see [Configuration](./lti.md#configuration)).

A global administrator registers each tool by hand:

1. Open `https://<this site>/manage/lti/tools`, choose **Add tool** and fill in the tool's addresses and keys.
2. Give the tool's administrator the **Values to enter in the tool**. The tool must use the **Access token URL** (shown as **Token audience**) or the issuer as the only audience of its token requests.
3. Add the places where the tool is available under **Deployments**. The deployment ID is the same in all of them.
4. Try **Test launch**. A tool saved with all its values is active at once.

**Check now** on the tool's page shows whether the tool's login address and key set answer. It does not show that a launch works, and a wrong path on a working site can go unnoticed.

A teacher then adds an **External tool** block in the editor.

- **Share the user's name with the tool** and **Share the user's email with the tool** are off by default, and apply to a learner only after they have seen the notice.
- **Let the tool ask for the microphone, the camera and the screen** is off by default, and is set for each tool.
- To change this site's signing key, rotate it in two steps: publish the new public key first, and sign with it a day later (see [the steps](./lti.md#configuration)).

### Points from tools

A tool can give points only when it is in an exercise, and only to a learner who has opened it from there and takes the course. A score counts when the tool marks it as fully graded.

- **Points you give by hand stay.** The tool's scores do not replace them. Give points by hand when they must stay as you decided.
- **Resetting an exercise** removes the tool's points, but the tool can send a new score without the learner doing anything, and the points come back.
- **The tool can withdraw its points**, for example when the learner's attempt is reset there. Points given by hand stay.
- **Late scores:** a score that comes after the learner's deadline counts only if the tool says that the work was submitted in time. That is the tool's word and is not checked. If your tool does not say it, set the deadline in the tool and not here.
- **Work redone after a reset** can count although it is late, if the tool sends no submission time for it: the time of the first attempt is then used.
- **Selecting other content** for a tool that is already in use takes effect at once, also on the published page. Learners keep their points until the tool sends a newer score, even one for the earlier content.

The course's LTI page lists the exercises under **Scores from external tools**. **Show log** there tells why a score was not used.

### What a tool can reach

- Hiding a page does not stop its tool from sending scores to the exercise. Removing the exercise does.
- When a course is copied, its tools work in the copy at once if they are available in the whole organization or everywhere.

## Moodle as an external tool

Moodle can be such a tool through its **Publish as LTI tool** enrolment method and its **LTI** authentication plugin. The same applies to other learning platforms used as tools.

1. In Moodle, the administrator enables both plugins and opens **Site administration > Plugins > Enrolments > Publish as LTI tool > Tool registration**. **Register a platform** asks for a name, and then shows the **Tool URL**, **Initiate login URL**, **JWKS URL** and **Deep linking URL** under **Tool details**.
2. [Add the tool here](#external-tools-in-courses-here): the login initiation URL is Moodle's **Initiate login URL** with its `?id=`, the target link URI its **Tool URL**, then its **JWKS URL** and **Deep linking URL**. Enter both the **Tool URL** and the **Deep linking URL** as redirect URIs. Allow it to read line items and send scores.
3. Back in Moodle, enter this site's values under **Platform details > Edit platform details**, and the deployment ID under **Deployments > Add a deployment**.
4. In the Moodle course, open **More > Published as LTI tools**, choose **Add** and pick the activity under **Tool to be published**.
5. In the editor here, choose the tool in an exercise, enter a title, and copy the **Launch URL** to **Address in the tool** and the **Custom properties** (`id=…`) to **Custom parameters**. Tick **Open in a new window** and save the page.

What to know:

- **Open Moodle in a new window.** By default Moodle refuses to be shown in a frame, and the frame stays empty. Its setting **Allow frame embedding** changes that, but browsers that block other sites' cookies still show an error in the frame, as WebKit does and Safari probably does too. In a new window the learner presses **Open tool** once more.
- **Select content** shows Moodle in a frame, so it needs **Allow frame embedding**. The teacher links their Moodle account the first time. Without the setting, copy the values by hand as in step 5.
- **Publish a separate activity for each exercise and each course run.** Moodle sends one grade for each user and published activity, so a grade already sent through one link is not sent through another (to be verified).
- Moodle does not send an unchanged grade again, nor a zero to a learner who has had no other grade. After resetting an exercise here, give the points by hand or change the grade in Moodle.
- Scores arrive up to 30 minutes late and may not say when the work was submitted. **Set the deadline in Moodle, not here**, or a score for work done in time is refused.
- **User synchronisation** is on by default in Moodle and does nothing: this site serves no list of course members.
- Learners get a new Moodle account of their own at the first launch. Without name and email sharing it has no real name.
