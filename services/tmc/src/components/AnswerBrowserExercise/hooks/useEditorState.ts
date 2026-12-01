import cloneDeep from "lodash/cloneDeep"
import { useMemo, useState } from "react"

import type { ExerciseFile } from "@/util/stateInterfaces"

export function useEditorState(
  initialState: ExerciseFile[],
  startingFiles: ExerciseFile[] | null,
  onFilesChange: (files: ExerciseFile[]) => void,
) {
  const [editorFiles, setEditorFiles] = useState(initialState)

  const setEditorState = (files: ExerciseFile[]) => {
    setEditorFiles(files)
    onFilesChange(files)
  }

  const resetToStart = () => {
    if (startingFiles === null) {
      return
    }
    setEditorState(cloneDeep(startingFiles))
  }

  const isAtStart = useMemo(
    () =>
      startingFiles !== null &&
      editorFiles.every(
        (file) =>
          startingFiles.find((start) => start.filepath === file.filepath)?.contents ===
          file.contents,
      ),
    [editorFiles, startingFiles],
  )

  return { editorFiles, setEditorState, resetToStart, isAtStart }
}
