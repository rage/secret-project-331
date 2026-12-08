"use client"

import { css, cx } from "@emotion/css"
import { omit } from "lodash"
import React from "react"
import { useTranslation } from "react-i18next"

import { baseTheme } from "@/shared-module/common/styles"
import { formatConjunctionList } from "@/utils/listFormat"

import { ITEM_FIELD_LABEL_KEYS, labelKeyOf, VALUE_LABEL_KEYS } from "./proposalLabels"
import type { ListItemDiff } from "./proposalListDiff"

/** Above this many unchanged items, the bubble gives their count instead of their names. */
const MAX_NAMED_UNCHANGED_ITEMS = 3

const emptyStyle = css`
  color: ${baseTheme.colors.gray[500]};
  font-style: italic;
`

const textStyle = css`
  white-space: pre-wrap;
`

const listStyle = css`
  margin: 0;
  padding-left: 1.25rem;
`

const changeStyle = css`
  margin: 0 0 0.75rem;

  &:last-child {
    margin-bottom: 0;
  }
`

const changeLabelStyle = css`
  margin: 0 0 0.25rem;
  font-weight: 600;
`

const versionsStyle = css`
  display: grid;
  grid-template-columns: max-content minmax(0, 1fr);
  gap: 0.25rem 0.75rem;
  margin: 0;
`

const versionTermStyle = css`
  color: ${baseTheme.colors.gray[600]};
`

const versionValueStyle = css`
  margin: 0;
`

const proposedValueStyle = css`
  font-weight: 500;
`

const listItemStyle = css`
  margin: 0.25rem 0;
  padding: 0.35rem 0 0.35rem 0.6rem;
  border-left: 2px solid ${baseTheme.colors.gray[300]};
`

const addedListItemStyle = css`
  border-left-color: ${baseTheme.colors.green[500]};
`

const removedListItemStyle = css`
  border-left-color: ${baseTheme.colors.crimson[300]};
`

const listItemHeadingStyle = css`
  margin: 0 0 0.15rem;
  font-weight: 500;
`

const removedValueStyle = css`
  text-decoration: line-through;
`

const unchangedItemsStyle = css`
  margin: 0.2rem 0 0;
  color: ${baseTheme.colors.gray[600]};
  font-size: 0.85rem;
`

/** Shows an empty value as such instead of as nothing. */
const EmptyValue: React.FC = () => {
  const { t } = useTranslation()
  return <span className={emptyStyle}>{t("course-plans-assistant-value-empty")}</span>
}

/** Plain text from a proposal, keeping its line breaks; empty text shows as empty. */
export const TextValue: React.FC<{ text: string | null | undefined }> = ({ text }) =>
  text && text.trim() !== "" ? <span className={textStyle}>{text}</span> : <EmptyValue />

/**
 * A workspace value from the plan's stored JSON: lists as lists, and list items such as chapters
 * or workload activities with their fields named the way the forms name them.
 */
export const JsonValue: React.FC<{ value: unknown }> = ({ value }) => {
  const { t } = useTranslation()
  if (value === null || value === undefined || value === "") {
    return <EmptyValue />
  }
  if (typeof value === "boolean") {
    return <span>{value ? t("yes") : t("no")}</span>
  }
  if (typeof value === "string") {
    const labelKey = labelKeyOf(VALUE_LABEL_KEYS, value)
    return labelKey ? <span>{t(labelKey)}</span> : <TextValue text={value} />
  }
  if (typeof value === "number") {
    return <span>{value}</span>
  }
  if (Array.isArray(value)) {
    if (value.length === 0) {
      return <EmptyValue />
    }
    return (
      <ul className={listStyle}>
        {value.map((item, index) => (
          // Proposed items may have no id yet, and the list is never reordered in place.
          // oxlint-disable-next-line react/no-array-index-key
          <li key={index}>
            <JsonValue value={item} />
          </li>
        ))}
      </ul>
    )
  }
  if (typeof value === "object") {
    const item = value as Record<string, unknown>
    const title = item.title
    // oxlint-disable-next-line i18next/no-literal-string -- field names, never rendered
    const entries = Object.entries(omit(item, ["id", "title"]))
    return (
      <>
        {typeof title === "string" && <TextValue text={title} />}
        {entries.length > 0 && (
          <ul className={listStyle}>
            {entries.map(([key, fieldValue]) => {
              const labelKey = labelKeyOf(ITEM_FIELD_LABEL_KEYS, key)
              return (
                <li key={key}>
                  {labelKey ? t(labelKey) : key}: <JsonValue value={fieldValue} />
                </li>
              )
            })}
          </ul>
        )}
      </>
    )
  }
  return <span>{String(value)}</span>
}

const Versions: React.FC<{ current: React.ReactNode; proposed: React.ReactNode }> = ({
  current,
  proposed,
}) => {
  const { t } = useTranslation()
  return (
    <dl className={versionsStyle}>
      <dt className={versionTermStyle}>{t("course-plans-assistant-current")}</dt>
      <dd className={versionValueStyle}>{current}</dd>
      <dt className={versionTermStyle}>{t("course-plans-assistant-proposed")}</dt>
      <dd className={cx(versionValueStyle, proposedValueStyle)}>{proposed}</dd>
    </dl>
  )
}

/** One changed field: its name, then its value now and as proposed. */
export const ProposedChange: React.FC<{
  label: string
  current: React.ReactNode
  proposed: React.ReactNode
}> = ({ label, current, proposed }) => (
  <div className={changeStyle}>
    <p className={changeLabelStyle}>{label}</p>
    <Versions current={current} proposed={proposed} />
  </div>
)

const ListItemChange: React.FC<{
  diff: Exclude<ListItemDiff, { kind: "same" }>
  itemLabel: (number: number) => string
}> = ({ diff, itemLabel }) => {
  const { t } = useTranslation()
  const item = itemLabel(diff.number)
  switch (diff.kind) {
    case "changed":
      return (
        <div className={listItemStyle}>
          <p className={listItemHeadingStyle}>
            {t("course-plans-assistant-list-item-changed", { item })}
          </p>
          <Versions
            current={<JsonValue value={diff.current} />}
            proposed={<JsonValue value={diff.proposed} />}
          />
        </div>
      )
    case "moved":
      return (
        <div className={listItemStyle}>
          <p className={listItemHeadingStyle}>
            {t("course-plans-assistant-list-item-moved", {
              item,
              previous: itemLabel(diff.previousNumber),
            })}
          </p>
        </div>
      )
    case "added":
      return (
        <div className={cx(listItemStyle, addedListItemStyle)}>
          <p className={listItemHeadingStyle}>
            {t("course-plans-assistant-list-item-added", { item })}
          </p>
          <div className={proposedValueStyle}>
            <JsonValue value={diff.proposed} />
          </div>
        </div>
      )
    case "removed":
      return (
        <div className={cx(listItemStyle, removedListItemStyle)}>
          <p className={listItemHeadingStyle}>
            {t("course-plans-assistant-list-item-removed", { item })}
          </p>
          <div className={removedValueStyle}>
            <JsonValue value={diff.current} />
          </div>
        </div>
      )
  }
}

/**
 * A changed list field: only the items that change, each named by its number, then which items
 * stay the same. `itemLabel` names item `number` (1-based).
 */
export const ProposedListChange: React.FC<{
  label: string
  diffs: ListItemDiff[]
  itemLabel: (number: number) => string
}> = ({ label, diffs, itemLabel }) => {
  const { t, i18n } = useTranslation()
  const unchanged = diffs.filter((diff) => diff.kind === "same")
  const changes = diffs.filter((diff) => diff.kind !== "same")
  return (
    <div className={changeStyle}>
      <p className={changeLabelStyle}>{label}</p>
      {changes.map((diff) => (
        <ListItemChange key={`${diff.kind}-${diff.number}`} diff={diff} itemLabel={itemLabel} />
      ))}
      {unchanged.length > 0 && (
        <p className={unchangedItemsStyle}>
          {unchanged.length > MAX_NAMED_UNCHANGED_ITEMS
            ? t("course-plans-assistant-list-items-unchanged-count", { count: unchanged.length })
            : t("course-plans-assistant-list-items-unchanged", {
                count: unchanged.length,
                items: formatConjunctionList(
                  i18n.language,
                  unchanged.map((diff) => itemLabel(diff.number)),
                ),
              })}
        </p>
      )}
    </div>
  )
}
