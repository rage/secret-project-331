"use client"

import React from "react"

/** Stands in for an SVGR-imported `.svg`, which the services' bundlers turn into a component. */
const SvgComponent: React.FC<React.SVGProps<SVGSVGElement>> = (props) => <svg {...props} />

export default SvgComponent
