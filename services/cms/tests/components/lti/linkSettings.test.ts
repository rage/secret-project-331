import { formToSettings, settingsToForm } from "@/components/lti/LinkSettingsFields"

describe("the settings of a placed tool", () => {
  it("keep custom parameters as the tool gave them when only the title changes", () => {
    const settings = {
      title: "Simulation",
      custom_parameters: { level: "abc ", tenant: "a=b" },
      opens_in_new_window: false,
    }
    const saved = formToSettings({ ...settingsToForm(settings), title: "Another title" })
    expect(saved).toMatchObject({
      title: "Another title",
      custom_parameters: settings.custom_parameters,
    })
  })
})
