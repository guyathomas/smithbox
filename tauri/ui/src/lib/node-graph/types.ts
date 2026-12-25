/** Where links leave a node, on its right side. */
export interface GraphPort {
  id: string
  /** Below the top of the node. */
  y: number
}

/** A node. All lengths are in rem. */
export interface GraphNode {
  id: string
  /** Read instead of its content. */
  label: string
  x: number
  y: number
  width: number
  height: number
  /** Where links arrive, below the top of the node, on its left side. Nothing leads to a node without it. */
  into?: number
  ports: GraphPort[]
}

export interface GraphLink {
  id: string
  /** A port. */
  from: string
  /** A node. */
  to: string
  /** A CSS colour. */
  color?: string
}

/** What the pointer is on. */
export interface GraphHit {
  kind: 'node' | 'port' | 'link'
  id: string
}
