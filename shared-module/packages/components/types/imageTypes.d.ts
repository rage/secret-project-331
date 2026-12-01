declare module "*.svg" {
  import type ReactTypes from "react"
  const ReactComponent: ReactTypes.FunctionComponent<
    ReactTypes.SVGProps<SVGSVGElement> & { title?: string }
  >
  export default ReactComponent
}
declare module "*.png" {
  import type { ReactNode } from "react"
  // oxlint-disable-next-line typescript/no-explicit-any
  const content: React.ReactNode
  export default content
  export default content
}
