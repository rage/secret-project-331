import { injectGlobal } from "@emotion/css"

import { DURATION_MS, EASING, LOOP_DURATION_MS } from "./motion"

export const tokensGlobal = injectGlobal`
  :root {
    /* sizing */
    --control-gap: var(--space-3);
    --control-radius: var(--radius-3);
    --surface-radius: var(--radius-3);

    --control-height-sm: var(--space-5);
    --control-height-md: var(--space-6);
    --control-height-lg: var(--space-7);

    --control-padding-x-sm: var(--space-3);
    --control-padding-x-md: var(--space-4);
    --control-padding-x-lg: var(--space-5);

    --font-size-sm: var(--font-size-2);
    --font-size-md: var(--font-size-2);
    --font-size-lg: var(--font-size-3);

    /* spacing scale. A new step is inserted as a half step; renumbering would move every caller. */
    --space-0: 0px;
    --space-1: 2px;
    --space-2: 4px;
    --space-3: 8px;
    --space-3-5: 12px;
    --space-4: 16px;
    --space-4-5: 24px;
    --space-5: 32px;
    --space-6: 40px;
    --space-7: 48px;

    /* type scale */
    --font-size-0: 12px;
    --font-size-1: 14px;
    --font-size-2: 16px;
    --font-size-3: 18px;
    --font-size-3-5: 20px;
    --font-size-4: 24px;
    --font-size-5: 32px;

    /* radii — controls sharpen, surfaces soften, the modal is the softest thing on screen */
    --radius-0: 0px;
    --radius-1: 4px;
    --radius-2: 6px;
    --radius-3: 8px;
    --radius-4: 12px;
    --radius-5: 16px;
    --radius-full: 9999px;

    /* elevation — one neutral shadow colour; each step layers a tight contact shadow with a
       wide ambient one. Never brand-tinted: a shadow is a light model, not a colour choice. */
    --shadow-rgb: 10 15 23;

    --elevation-0: none;
    --elevation-1:
      0 1px 2px rgb(var(--shadow-rgb) / 0.06),
      0 1px 3px rgb(var(--shadow-rgb) / 0.1);
    --elevation-2:
      0 2px 4px rgb(var(--shadow-rgb) / 0.06),
      0 4px 10px rgb(var(--shadow-rgb) / 0.1);
    --elevation-3:
      0 4px 8px rgb(var(--shadow-rgb) / 0.07),
      0 12px 24px rgb(var(--shadow-rgb) / 0.14);
    --elevation-4:
      0 8px 16px rgb(var(--shadow-rgb) / 0.08),
      0 24px 48px rgb(var(--shadow-rgb) / 0.18);
    --elevation-inset-pressed: inset 0 2px 4px rgb(var(--shadow-rgb) / 0.1);

    --scrim: rgb(var(--shadow-rgb) / 0.55);

    /* layering — every portalled overlay (dialog, popover, menu, listbox, tooltip) shares
       --layer-overlay; open order is DOM order, so the last-opened overlay paints on top
       without a token per overlay type. */
    --layer-below: -1;
    --layer-base: 0;
    --layer-raised: 1;
    --layer-sticky: 100;
    --layer-overlay: 1000;
    --layer-toast: 1100;

    /* motion — durations and easings live in motion.ts; nothing here moves longer than
       --duration-deliberate, and only the modal layer gets that */
    --duration-instant: ${DURATION_MS.instant}ms;
    --duration-fast: ${DURATION_MS.fast}ms;
    --duration-base: ${DURATION_MS.base}ms;
    --duration-slow: ${DURATION_MS.slow}ms;
    --duration-deliberate: ${DURATION_MS.deliberate}ms;

    --duration-exit: calc(var(--duration-base) * 0.7);
    --duration-exit-slow: calc(var(--duration-slow) * 0.7);
    --duration-exit-deliberate: calc(var(--duration-deliberate) * 0.7);

    --duration-spin: ${LOOP_DURATION_MS.spin}ms;
    --duration-shimmer: ${LOOP_DURATION_MS.shimmer}ms;
    --duration-progress-beam: ${LOOP_DURATION_MS.progressBeam}ms;

    --ease-standard: ${EASING.standard};
    --ease-entrance: ${EASING.entrance};
    --ease-exit: ${EASING.exit};
    --ease-linear: ${EASING.linear};

    /* type families — declared here; the host app loads the actual font files. Every portalled
       surface must set font-family explicitly, since a portal to document.body escapes any
       styling scoped to the host's app container. Values mirror common's typography.ts;
       components cannot import that package directly. */
    --font-sans:
      "Inter Variable", Inter, system-ui, -apple-system, Cantarell, Ubuntu, "Segoe UI", Roboto,
      "Helvetica Neue", Arial, "Noto Sans", "Liberation Sans", sans-serif, "Apple Color Emoji",
      "Segoe UI Emoji", "Segoe UI Symbol", "Noto Color Emoji";
    --font-heading:
      Raleway, system-ui, -apple-system, Cantarell, Ubuntu, "Segoe UI", Roboto,
      "Helvetica Neue", Arial, "Noto Sans", "Liberation Sans", sans-serif, "Apple Color Emoji",
      "Segoe UI Emoji", "Segoe UI Symbol", "Noto Color Emoji";
    --font-mono:
      "Commit Mono", ui-monospace, "Source Code Pro", "Ubuntu Mono", SFMono-Regular, Menlo, Monaco,
      Consolas, "Liberation Mono", "Courier New", monospace;

    /* focus ring */
    --focus-ring-width: 2px;
    --focus-ring-offset: 2px;
    --focus-ring-offset-color: transparent;
    --focus-ring-color: rgb(31, 105, 100);

    /* disabled: unfilled controls fade; filled buttons take the --btn-disabled-* colors */
    --btn-disabled-opacity: 0.55;

    /* loading */
    --btn-loading-opacity: 0.8;

    /* pressed */
    --btn-pressed-offset: 2px;
    --btn-pressed-shadow: inset 0 2px 4px rgba(0, 0, 0, 0.1);

    /* transitions */
    /* Not "all": animating visibility delays focus() after a hidden ancestor is shown. */
    --btn-transition:
      background-color 0.2s, color 0.2s, border-color 0.2s, box-shadow 0.2s, outline-color 0.2s,
      opacity 0.2s, transform 0.2s;
    --btn-press-transition:
      background-color 0.1s cubic-bezier(0.34, 1.56, 0.64, 1), color 0.1s cubic-bezier(0.34, 1.56, 0.64, 1),
      border-color 0.1s cubic-bezier(0.34, 1.56, 0.64, 1), box-shadow 0.1s cubic-bezier(0.34, 1.56, 0.64, 1),
      outline-color 0.1s cubic-bezier(0.34, 1.56, 0.64, 1), opacity 0.1s cubic-bezier(0.34, 1.56, 0.64, 1),
      transform 0.1s cubic-bezier(0.34, 1.56, 0.64, 1);

    /* palette */
    --color-blue-25: #fbfcfd;
    --color-blue-50: #f2f5f7;
    --color-blue-75: #edf1f5;
    --color-blue-100: #dae3eb;
    --color-blue-200: #b5c7d7;
    --color-blue-300: #90abc3;
    --color-blue-400: #6b8faf;
    --color-blue-500: #46749b;
    --color-blue-600: #215887;
    --color-blue-700: #08457a;
    --color-blue-800: #0e3657;
    --color-blue-900: #0f263b;
    --color-blue-1000: #0a1722;

    --color-green-25: #fbfcfc;
    --color-green-50: #f2f5f5;
    --color-green-75: #edf3f2;
    --color-green-100: #dae6e5;
    --color-green-200: #b4cdcb;
    --color-green-300: #8fb4b2;
    --color-green-400: #6a9b98;
    --color-green-500: #44827e;
    --color-green-600: #1f6964;
    --color-green-700: #065853;
    --color-green-800: #154541;
    --color-green-900: #163331;
    --color-green-1000: #122221;

    --color-crimson-25: #fdfbfb;
    --color-crimson-50: #f7f3f4;
    --color-crimson-75: #f4edee;
    --color-crimson-100: #eadbdd;
    --color-crimson-200: #d5b7ba;
    --color-crimson-300: #c09397;
    --color-crimson-400: #ac6e75;
    --color-crimson-500: #974a53;
    --color-crimson-600: #822630;
    --color-crimson-700: #740e19;
    --color-crimson-800: #57141c;
    --color-crimson-900: #3d1316;
    --color-crimson-1000: #260e0f;

    --color-red-25: #fdfbfb;
    --color-red-50: #f9f4f3;
    --color-red-75: #f7f0ef;
    --color-red-100: #f0e1dd;
    --color-red-200: #e2c2bc;
    --color-red-300: #d3a49a;
    --color-red-400: #c58579;
    --color-red-500: #b66757;
    --color-red-600: #a84835;
    --color-red-700: #9e341f;
    --color-red-800: #823425;
    --color-red-900: #693126;
    --color-red-1000: #512c24;

    --color-yellow-25: #fdfcf6;
    --color-yellow-50: #fcf9e8;
    --color-yellow-75: #faf6e0;
    --color-yellow-100: #faf6e3;
    --color-yellow-200: #f6edc6;
    --color-yellow-300: #f1e4a9;
    --color-yellow-400: #ecdb8d;
    --color-yellow-500: #e8d270;
    --color-yellow-600: #e3c954;
    --color-yellow-700: #e0c341;
    --color-yellow-800: #d5bf5b;
    --color-yellow-900: #cbba6e;
    --color-yellow-1000: #c2b57c;

    --color-purple-25: #fcfbfd;
    --color-purple-50: #f5f3f9;
    --color-purple-75: #f2f0f8;
    --color-purple-100: #e5e0f1;
    --color-purple-200: #cbc1e2;
    --color-purple-300: #b1a2d4;
    --color-purple-400: #9783c5;
    --color-purple-500: #7c64b7;
    --color-purple-600: #6245a9;
    --color-purple-700: #51309f;
    --color-purple-800: #422b77;
    --color-purple-900: #312455;
    --color-purple-1000: #221b38;

    --color-gray-25: #fcfcfc;
    --color-gray-50: #f4f4f5;
    --color-gray-75: #eeeff0;
    --color-gray-100: #dddfe0;
    --color-gray-200: #babdc2;
    --color-gray-300: #989ca3;
    --color-gray-400: #767b85;
    --color-gray-500: #535a66;
    --color-gray-600: #313947;
    --color-gray-700: #1a2333;
    --color-gray-800: #0a0f17;
    --color-gray-900: #010203;
    --color-gray-1000: #000000;

    --color-clear-25: #fbfcfc;
    --color-clear-50: #ffffff;
    --color-clear-75: #fbfcfc;
    --color-clear-100: #f5f6f7;
    --color-clear-200: #ebedee;
    --color-clear-300: #e2e4e6;
    --color-clear-400: #d8dbdd;
    --color-clear-500: #ced2d5;
    --color-clear-600: #c4c9cd;
    --color-clear-700: #bec3c7;
    --color-clear-800: #b8bdc1;
    --color-clear-900: #b3b7ba;
    --color-clear-1000: #adb1b4;

    --color-primary-100: #ffffff;
    --color-primary-200: #000000;

    --gradient-green: linear-gradient(to bottom right, #075854, #4de2c5);
    --gradient-blue: linear-gradient(-70deg, #020344 0%, #28b8d5 100%);

    /* text roles. gray-400 is 4.25:1 on white, under AA, so the quiet role is gray-500. */
    --text-default: var(--color-gray-700);
    --text-muted: var(--color-gray-500);

    /* surface roles, each with the border that edges it */
    --surface-page: var(--color-clear-25);
    --surface-card: var(--color-clear-50);
    --surface-raised: var(--color-clear-50);
    --surface-emphasis: var(--color-green-75);
    --border-divider: var(--color-clear-300);
    --border-card: var(--color-clear-300);
    --border-raised: var(--color-clear-400);
    --border-emphasis: var(--color-green-100);
    /* The only neutral border that is 3:1 on the surfaces; the rest are decorative. */
    --border-indicator: var(--color-gray-400);
    --elevation-raised: var(--elevation-1);

    /* tone roles. Per tone: -fill is the area, -text is legible on that fill (4.5:1), -border is
       3:1 on the page and card surfaces so the shape never rests on hue. The text of every tone
       except progress also passes on those surfaces. No yellow reaches 3:1 on white, so the yellow
       tones are edged and lettered in gray. */
    --tone-progress-fill: var(--color-green-600);
    --tone-progress-border: var(--color-green-700);
    --tone-progress-text: var(--color-clear-50);
    --tone-progress-track: var(--color-green-100);
    --tone-missing-fill: var(--color-yellow-300);
    --tone-missing-border: var(--color-gray-400);
    --tone-missing-text: var(--color-gray-700);
    --tone-success-fill: var(--color-green-75);
    --tone-success-border: var(--color-green-500);
    --tone-success-text: var(--color-green-700);
    --tone-warning-fill: var(--color-yellow-100);
    --tone-warning-border: var(--color-gray-400);
    --tone-warning-text: var(--color-gray-800);
    --tone-danger-fill: var(--color-crimson-75);
    --tone-danger-border: var(--color-crimson-500);
    --tone-danger-text: var(--color-crimson-700);
    --tone-neutral-fill: var(--color-gray-50);
    --tone-neutral-border: var(--color-gray-400);
    --tone-neutral-text: var(--color-gray-700);
    --tone-info-fill: var(--color-blue-50);
    --tone-info-border: var(--color-blue-500);
    --tone-info-text: var(--color-blue-700);
    --tone-muted-fill: var(--color-clear-200);
    --tone-muted-border: var(--color-gray-400);
    --tone-muted-text: var(--color-gray-500);
    /* --tone-missing-border is 3:1 on this, on --tone-progress-track and on --tone-missing-fill,
       which sets a missing zone apart from the track. */
    --meter-track: var(--color-gray-100);

    /* type roles; styles/typography.ts turns them into classes */
    --type-page-title-size: var(--font-size-5);
    --type-page-title-weight: 600;
    --type-page-title-line-height: 1.2;
    --type-section-heading-size: var(--font-size-3-5);
    --type-section-heading-weight: 600;
    --type-section-heading-line-height: 1.3;
    --type-card-title-size: var(--font-size-3);
    --type-card-title-weight: 600;
    --type-card-title-line-height: 1.3;
    --type-subheading-size: var(--font-size-2);
    --type-subheading-weight: 600;
    --type-subheading-line-height: 1.3;
    --type-label-size: var(--font-size-1);
    --type-label-weight: 500;
    --type-body-size: var(--font-size-2);
    --type-body-weight: 400;
    --type-meta-size: var(--font-size-1);
    --type-meta-weight: 400;

    /* spacing roles */
    --card-padding: var(--space-4-5);
    --card-padding-compact: var(--space-4);
    --card-gap: var(--space-4);
    --card-gap-compact: var(--space-3);
    --section-content-gap: var(--space-4);
    --section-gap: var(--space-5);

    /* layout */
    --layout-page-max-width: 1440px;
    --layout-side-column-width: 280px;
    --layout-column-gap: var(--space-6);
    --layout-form-max-width: 720px;

    /* roles — what a color is for. Component tokens map to these, never to the palette, so a
       theme only has to redefine this block. Every *-fg role keeps 4.5:1 on every surface role. */
    --text-primary: var(--color-gray-700);
    --text-secondary: var(--color-gray-500);
    --text-on-strong: var(--color-clear-50);
    --surface-subtle: var(--color-clear-100);
    --surface-hover: var(--color-clear-100);
    --surface-pressed: var(--color-clear-200);
    --surface-selected: var(--color-blue-50);
    --border-subtle: var(--color-clear-300);
    --border-default: var(--color-clear-400);
    --border-strong: var(--color-clear-500);
    --border-selected: var(--color-blue-600);
    --icon-default: var(--color-gray-500);
    --status-success-fg: var(--color-green-600);
    --status-warning-fg: var(--color-gray-700);
    --status-warning-surface: var(--color-yellow-100);
    --status-warning-border: var(--color-yellow-700);
    --status-danger-fg: var(--color-red-700);
    --status-danger-surface: var(--color-red-50);
    --status-danger-border: var(--color-red-200);
    --status-info-fg: var(--color-blue-700);
    --status-info-surface: var(--color-blue-50);
    --status-info-border: var(--color-blue-200);
    --code-fg: var(--color-gray-700);
    --code-surface: var(--color-clear-100);
    --code-border: var(--color-clear-300);
    --code-key: var(--color-blue-700);
    --code-string: var(--color-green-700);
    --code-number: var(--color-crimson-600);
    --code-literal: var(--color-crimson-600);
    --code-punctuation: var(--color-gray-500);
    --surface-strong: var(--color-gray-700);
    --text-selected: var(--color-blue-800);
    --status-neutral-fg: var(--color-gray-700);
    --status-neutral-surface: var(--color-gray-50);
    --status-neutral-border: var(--color-gray-200);
    --status-success-surface: var(--color-green-100);
    --status-success-border: var(--color-green-300);

    /* badge */
    --badge-neutral-fg: var(--status-neutral-fg);
    --badge-neutral-surface: var(--status-neutral-surface);
    --badge-neutral-border: var(--status-neutral-border);
    --badge-info-fg: var(--status-info-fg);
    --badge-info-surface: var(--status-info-surface);
    --badge-info-border: var(--status-info-border);
    --badge-success-fg: var(--status-success-fg);
    --badge-success-surface: var(--status-success-surface);
    --badge-success-border: var(--status-success-border);
    --badge-warning-fg: var(--status-warning-fg);
    --badge-warning-surface: var(--status-warning-surface);
    --badge-warning-border: var(--status-warning-border);
    --badge-danger-fg: var(--status-danger-fg);
    --badge-danger-surface: var(--status-danger-surface);
    --badge-danger-border: var(--status-danger-border);
    --badge-description-fg: var(--text-secondary);

    /* copy button */
    --copy-button-fg: var(--icon-default);
    --copy-button-fg-hover: var(--text-primary);
    --copy-button-surface-hover: var(--surface-pressed);
    --copy-button-success-fg: var(--status-success-fg);
    --copy-button-error-fg: var(--status-danger-fg);
    --copy-button-tooltip-fg: var(--text-on-strong);
    --copy-button-tooltip-surface: var(--surface-strong);
    --copy-button-focus-ring: var(--focus-ring-color);

    /* description list */
    --description-list-label-fg: var(--text-secondary);
    --description-list-value-fg: var(--text-primary);
    --description-list-secondary-fg: var(--text-secondary);
    --description-list-section-fg: var(--text-primary);

    /* dialog */
    --dialog-fg: var(--text-primary);
    --dialog-surface: var(--surface-raised);
    --dialog-description-fg: var(--text-secondary);
    --dialog-rule: var(--border-subtle);
    --dialog-close-surface-hover: var(--surface-pressed);
    --dialog-focus-ring: var(--focus-ring-color);

    /* empty state */
    --empty-state-fg: var(--text-secondary);
    --empty-state-title-fg: var(--text-primary);
    --empty-state-icon-fg: var(--icon-default);

    /* filter chip group */
    --filter-chip-label-fg: var(--text-secondary);
    --filter-chip-fg: var(--text-primary);
    --filter-chip-count-fg: var(--text-secondary);
    --filter-chip-surface: var(--surface-raised);
    --filter-chip-border: var(--border-subtle);
    --filter-chip-border-hover: var(--border-strong);
    --filter-chip-selected-fg: var(--text-selected);
    --filter-chip-selected-surface: var(--surface-selected);
    --filter-chip-selected-border: var(--border-selected);
    --filter-chip-focus-ring: var(--focus-ring-color);

    /* form section */
    --form-section-title-fg: var(--text-primary);
    --form-section-description-fg: var(--text-secondary);
    --form-section-rule: var(--border-subtle);

    /* json viewer */
    --json-viewer-fg: var(--code-fg);
    --json-viewer-surface: var(--code-surface);
    --json-viewer-border: var(--code-border);
    --json-viewer-key: var(--code-key);
    --json-viewer-string: var(--code-string);
    --json-viewer-number: var(--code-number);
    --json-viewer-literal: var(--code-literal);
    --json-viewer-punctuation: var(--code-punctuation);

    /* notice */
    --notice-fg: var(--text-primary);
    --notice-warning-icon: var(--status-warning-fg);
    --notice-warning-surface: var(--status-warning-surface);
    --notice-warning-border: var(--status-warning-border);
    --notice-danger-icon: var(--status-danger-fg);
    --notice-danger-surface: var(--status-danger-surface);
    --notice-danger-border: var(--status-danger-border);
    --notice-info-icon: var(--status-info-fg);
    --notice-info-surface: var(--status-info-surface);
    --notice-info-border: var(--status-info-border);

    /* section card */
    --section-card-fg: var(--text-primary);
    --section-card-meta-fg: var(--text-secondary);
    --section-card-surface: var(--surface-raised);
    --section-card-border: var(--border-default);
    --section-card-rule: var(--border-subtle);
    --section-card-trigger-fg: var(--icon-default);
    --section-card-trigger-surface-hover: var(--surface-hover);
    --section-card-focus-ring: var(--focus-ring-color);

    /* stepper */
    --stepper-fg: var(--text-secondary);
    --stepper-fg-reached: var(--text-primary);
    --stepper-answer-fg: var(--text-secondary);
    --stepper-circle-surface: var(--surface-raised);
    --stepper-circle-border: var(--status-neutral-border);
    --stepper-circle-fg: var(--text-secondary);
    --stepper-reached: var(--status-success-fg);
    --stepper-done-fg: var(--text-on-strong);
    --stepper-current-fg: var(--color-green-700);
    --stepper-current-halo: var(--status-success-surface);
    --stepper-connector: var(--color-gray-100);
    --stepper-connector-reached: var(--color-green-600);

    /* status text */
    --status-text-neutral-fg: var(--text-secondary);
    --status-text-problem-fg: var(--text-primary);
    --status-text-problem-icon: var(--status-danger-fg);

    /* table */
    --table-fg: var(--text-primary);
    --table-font-size: var(--font-size-1);
    --table-header-fg: var(--text-secondary);
    --table-header-fg-hover: var(--text-primary);
    --table-header-font-size: var(--font-size-0);
    --table-caption-fg: var(--text-secondary);
    --table-empty-fg: var(--text-secondary);
    --table-group-fg: var(--text-primary);
    --table-stub-fg: var(--text-secondary);
    --table-stub-action-fg: var(--link-fg);
    --table-status-icon-fg: var(--icon-default);
    --table-cell-padding-y: var(--space-2);
    --table-cell-padding-x: var(--space-3-5);
    --table-rule: var(--border-subtle);
    --table-footer-rule: var(--border-strong);
    --table-stack-border: var(--border-subtle);
    --table-row-hover-surface: var(--surface-hover);
    --table-row-selected-surface: var(--surface-selected);
    --table-detail-surface: var(--surface-subtle);
    --table-sticky-surface: var(--surface-raised);
    --table-sticky-shadow-color: rgb(var(--shadow-rgb) / 0.25);
    --table-fade-color: var(--surface-raised);
    --table-control-fg: var(--icon-default);
    --table-control-fg-hover: var(--text-primary);
    --table-control-surface-hover: var(--surface-pressed);
    --table-focus-ring: var(--focus-ring-color);

    /* link. Blue, not the brand green: a green link is read as a status in a table of statuses,
       and every other link in the app is blue. */
    --link-fg: var(--color-blue-700);
    --link-fg-hover: var(--color-blue-800);

    /* primary */
    --btn-primary-bg: var(--color-green-600);
    --btn-primary-fg: var(--color-primary-100);
    --btn-primary-border: var(--color-green-600);
    --btn-primary-bg-hover: var(--color-primary-100);
    --btn-primary-fg-hover: var(--color-green-700);
    --btn-primary-border-hover: var(--color-primary-100);
    --btn-primary-bg-pressed: var(--color-green-800);
    --btn-primary-shadow-hover: 0 4px 12px rgba(31, 105, 100, 0.15);
    --btn-primary-outline-width: 3px;

    /* secondary */
    --btn-secondary-bg: var(--color-clear-200);
    --btn-secondary-fg: var(--color-gray-700);
    --btn-secondary-border: var(--color-clear-200);
    --btn-secondary-bg-hover: var(--color-gray-700);
    --btn-secondary-fg-hover: var(--color-clear-50);
    --btn-secondary-border-hover: var(--color-gray-700);
    --btn-secondary-bg-pressed: var(--color-clear-400);
    --btn-secondary-shadow-hover: 0 4px 12px rgba(26, 35, 51, 0.15);
    --btn-secondary-outline-width: 3px;

    /* tertiary */
    --btn-tertiary-bg: transparent;
    --btn-tertiary-fg: var(--color-gray-700);
    --btn-tertiary-border: var(--color-clear-400);
    --btn-tertiary-bg-hover: var(--color-gray-700);
    --btn-tertiary-fg-hover: var(--color-primary-100);
    --btn-tertiary-border-hover: var(--color-gray-700);
    --btn-tertiary-bg-pressed: var(--color-clear-300);
    --btn-tertiary-shadow-hover: 0 4px 12px rgba(26, 35, 51, 0.15);
    --btn-tertiary-outline-width: 3px;

    /* icon */
    --btn-icon-bg: transparent;
    --btn-icon-fg: var(--color-gray-700);
    --btn-icon-border: transparent;
    --btn-icon-bg-hover: transparent;
    --btn-icon-fg-hover: var(--color-gray-800);
    --btn-icon-border-hover: transparent;
    --btn-icon-bg-pressed: transparent;
    --btn-icon-fg-pressed: var(--color-gray-900);
    --btn-icon-shadow-hover: none;
    --btn-icon-padding-x-sm: var(--space-3);
    --btn-icon-padding-x-md: calc(var(--space-4) - (var(--space-1) * 2));
    --btn-icon-padding-x-lg: var(--space-4);

    /* danger */
    --btn-danger-bg: var(--color-crimson-700);
    --btn-danger-fg: var(--color-clear-50);
    --btn-danger-border: var(--color-crimson-700);
    --btn-danger-bg-hover: var(--color-crimson-800);
    --btn-danger-bg-pressed: var(--color-crimson-900);

    /* disabled filled buttons */
    --btn-disabled-surface: var(--color-gray-100);
    --btn-disabled-fg: var(--text-secondary);
    --btn-disabled-reason-fg: var(--text-secondary);

    /* link */
    --btn-link-fg: var(--link-fg);
    --btn-link-fg-hover: var(--link-fg-hover);

    /* field */
    --field-bg: #ffffff;
    --field-bg-disabled: var(--color-gray-50);
    --field-border-color: var(--color-gray-400);
    --field-border-color-focus: var(--color-green-600);
    --field-border-color-invalid: var(--color-crimson-600);
    --field-focus-halo: rgb(31 105 100 / 0.16);
    --field-invalid-halo: rgb(130 38 48 / 0.16);
    --field-bg-invalid: var(--color-crimson-25);
    --field-text-color: var(--color-gray-800);
    --field-text-color-disabled: var(--color-gray-400);
    --field-label-color: var(--color-gray-500);
    --field-label-color-focus: var(--color-green-600);
    --field-label-color-invalid: var(--color-crimson-700);
    --field-message-color: var(--color-gray-500);
    --field-message-color-invalid: var(--color-crimson-700);
    --field-icon-color: var(--color-gray-400);
    --field-icon-slot-width: 2.5rem;
    --field-transition:
      border-color 160ms ease,
      box-shadow 200ms cubic-bezier(0.2, 0, 0, 1),
      padding-top 200ms cubic-bezier(0.2, 0, 0, 1),
      padding-bottom 200ms cubic-bezier(0.2, 0, 0, 1);

    /* compatibility aliases for the broader form component set */
    --field-fg: var(--field-text-color);
    --field-label: var(--field-label-color);
    --field-description: var(--field-message-color);
    --field-placeholder: var(--text-secondary);
    --field-chrome: var(--field-icon-color);
    --field-border: var(--field-border-color);
    --field-border-focus: var(--field-border-color-focus);
    --field-error: var(--field-message-color-invalid);
    --field-error-border: var(--field-border-color-invalid);
    --field-disabled-bg: var(--field-bg-disabled);
    --field-disabled-fg: var(--field-text-color-disabled);
    --field-disabled-border: var(--field-border-color);
    --field-readonly-bg: var(--color-blue-25);
    --field-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.7);
    --field-notice: var(--color-yellow-900);
    --field-option-highlight: var(--color-blue-50);
    --field-option-selected: var(--color-green-50);

    --switch-track-off: var(--color-clear-800);
    --switch-track-on: var(--color-green-600);

    /* switch-specific */
    --switch-thumb: var(--color-primary-100);

    /* query result */
    --query-skeleton-surface-light:
      linear-gradient(180deg, rgba(255, 255, 255, 0.8), rgba(255, 255, 255, 0.65)),
      rgba(0, 0, 0, 0.03);
    --query-skeleton-surface-border-light: rgba(0, 0, 0, 0.06);
    --query-skeleton-block-light: rgba(0, 0, 0, 0.05);

    --query-skeleton-surface-dark:
      linear-gradient(180deg, rgba(255, 255, 255, 0.04), rgba(255, 255, 255, 0.02)),
      rgba(255, 255, 255, 0.03);
    --query-skeleton-surface-border-dark: rgba(255, 255, 255, 0.07);
    --query-skeleton-block-dark: rgba(255, 255, 255, 0.06);

    --query-shimmer-mid: rgba(255, 255, 255, 0.18);
    --query-shimmer-edge: rgba(255, 255, 255, 0.05);

    --query-progress-track-light: rgba(0, 0, 0, 0.05);
    --query-progress-beam-light: rgba(255, 255, 255, 0.6);
    --query-progress-track-dark: rgba(255, 255, 255, 0.06);
    --query-progress-beam-dark: rgba(255, 255, 255, 0.45);

    --query-refresh-content-opacity: 0.6;
    --query-refresh-blur: 6px;
    --query-refresh-content-scale: 0.992;
    --query-content-transition: 180ms ease;
    --query-border-width: 1px;
    --query-shimmer-duration: 1.6s;
    --query-progress-beam-duration: 1.1s;
  }
`
