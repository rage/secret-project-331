import type { CheckSpec } from "@/generated/api/types.generated"
import type { TableColumnDef } from "@/shared-module/components"
import { createTableColumnHelper } from "@/shared-module/components"

import { COLUMN_ID } from "../columnIds"
import type { CreditRegistrationTFunction } from "../constants"
import { sisuAffectsLabel } from "./sisuCopy"

/** The Affects column of a table of checks: which students a check's problem reaches. */
export const affectsColumn = <Row extends { spec: CheckSpec }>(
  t: CreditRegistrationTFunction,
): TableColumnDef<Row> =>
  createTableColumnHelper<Row>().display({
    id: COLUMN_ID.affects,
    header: t("credit-registration-sisu-column-affects"),
    meta: { nowrap: true },
    cell: ({ row: { original } }) => sisuAffectsLabel(t, original.spec.affects),
  })
