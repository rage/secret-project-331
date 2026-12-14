# UI components and writing

## Components

- New UI uses `@/shared-module/components`; Storybook shows each one. `no-restricted-imports` in `.oxlintrc.json` blocks replaced legacy components; remove a file from its exemption list when you migrate it.
- The shared package holds only reusable components. Feature-specific ones go in `services/main-frontend`.
- Style with the tokens in `styles/tokens.ts`. `pnpm run export-tokens-css <file>` in `shared-module` writes them as plain CSS.

| Need                                  | Use                                 |
| ------------------------------------- | ----------------------------------- |
| Spacing, ruled rows                   | `Stack`, `Row`, `DividedList`       |
| Titled part of a page; side column    | `Section`; `SidebarLayout`          |
| Content on a surface                  | `Card`                              |
| Label and value pairs; records        | `DescriptionList`; `Table`          |
| Status with a tone; neutral fact      | `Badge`; `Tag`                      |
| Message in the page; finished action  | `Infobox`; `showToast`              |
| Failed request; failed part of a page | `ErrorNotice`; `InlineLoadError`    |
| Nothing to show; one missing value    | `EmptyState`; `EmptyValue`          |
| Progress; small chart; key figure     | `Meter`; `MiniBarChart`; `StatTile` |
| Sub-pages with their own URLs         | `RouteTabs`                         |
| Edit, Save and Cancel                 | `EditableSection`                   |
| Help reachable by touch and keyboard  | `Toggletip`, not `Tooltip`          |

## Writing

- Plain language (ISO 24495-1), American English.
- Dates and numbers use `lib/utils/format.ts`. Counts use i18next plurals, never "(s)".
- No middle-dot separators. Monospace only for code.
- Terms: "old version of the platform", "credit registration", "study registry", "Link your student number". Finnish: "kurssitodistus", "liittää".

## Integrity

- Nothing a student sees may reveal that their work is flagged for suspected cheating.
- No UI or text explains how suspected cheating is detected.
