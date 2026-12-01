import cloneDeep from "lodash/cloneDeep"
import { useState } from "react"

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

  // The editor stays mounted and applies the new value as an edit, so Undo brings the code back.
  const resetToStart = () => {
    if (startingFiles === null) {
      return
    }
    setEditorState(cloneDeep(startingFiles))
  }

  const isAtStart =
    startingFiles !== null &&
    editorFiles.every(
      (file) =>
        startingFiles.find((start) => start.filepath === file.filepath)?.contents === file.contents,
    )

  return { editorFiles, setEditorState, resetToStart, isAtStart }
}
