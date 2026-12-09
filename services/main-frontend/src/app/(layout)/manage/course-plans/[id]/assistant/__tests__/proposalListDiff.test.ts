import { diffList } from "../proposalListDiff"

const A = "6f1c9d5e-0d3a-4c1e-9a4b-1a2b3c4d5e6f"
const B = "7a2d0e6f-1e4b-4d2f-8b5c-2b3c4d5e6f70"

describe("diffList", () => {
  test("matches a title-only current item to the proposed item with an id", () => {
    expect(diffList(["Intro"], [{ id: A, title: "Intro" }])).toEqual([{ kind: "same", number: 1 }])
  })

  test("matches a proposed item without an id to the current item with the same title", () => {
    const current = [
      { id: A, title: "A" },
      { id: B, title: "B" },
    ]
    const proposed = [{ id: A, title: "A" }, { title: " b " }, { title: "C" }]
    expect(diffList(current, proposed)).toEqual([
      { kind: "same", number: 1 },
      { kind: "changed", number: 2, current: current[1], proposed: proposed[1] },
      { kind: "added", number: 3, proposed: proposed[2] },
    ])
  })

  test("reports items whose id is gone as removed", () => {
    const current = [
      { id: A, title: "A" },
      { id: B, title: "B" },
    ]
    expect(diffList(current, [current[1]])).toEqual([
      { kind: "same", number: 1 },
      { kind: "removed", number: 1, current: current[0] },
    ])
  })
})
