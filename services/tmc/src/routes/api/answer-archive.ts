import { createFileRoute } from "@tanstack/react-router"

import { handleAnswerArchive } from "@/server/answerArchive"

export const Route = createFileRoute("/api/answer-archive")({
  server: {
    handlers: {
      POST: ({ request }) => handleAnswerArchive(request),
    },
  },
})
