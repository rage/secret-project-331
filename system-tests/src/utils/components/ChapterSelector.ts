import type { Locator, Page } from "@playwright/test"
import { expect } from "@playwright/test"

import { escapeForRegExp } from "../regex"

export class ChapterSelector {
  private readonly page: Page

  public constructor(page: Page) {
    this.page = page
  }

  public getChapterLink(chapterNumber: number): Locator {
    return this.page.getByTestId(`chapter-link-${chapterNumber}`)
  }

  public async clickChapter(chapterNumber: number): Promise<void> {
    const link = this.getChapterLink(chapterNumber)
    await expect(link).toBeVisible()
    await link.click()
  }

  public async clickChapterByTitle(title: string): Promise<void> {
    // A card's heading is "Chapter N: title" and its link only the title; the heading skips the
    // "Previous: title" link.
    const escaped = escapeForRegExp(title)
    await this.page
      .getByRole("heading", { level: 3, name: new RegExp(`^Chapter \\d+: ${escaped}`) })
      .getByRole("link")
      .click()
  }
}
