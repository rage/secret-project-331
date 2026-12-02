declare module "*.svg" {
  import type ReactTypes from "react"
  const ReactComponent: ReactTypes.FunctionComponent<
    ReactTypes.SVGProps<SVGSVGElement> & { title?: string }
  >
  export default ReactComponent
}
