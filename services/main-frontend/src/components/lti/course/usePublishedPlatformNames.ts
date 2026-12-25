import { useQuery } from "@tanstack/react-query"

import { isPublished } from "@/components/lti/PlatformPublications"
import { useLtiEnabled } from "@/components/lti/useLtiEnabled"
import { getCourseLtiPublicationsOptions } from "@/generated/api/@tanstack/react-query.generated"

/** The platforms the course is published to. Empty while loading, and for those who may not see them. */
const usePublishedPlatformNames = (courseId: string): string[] => {
  const { isEnabled } = useLtiEnabled()
  const { data } = useQuery({
    ...getCourseLtiPublicationsOptions({ path: { course_id: courseId } }),
    enabled: isEnabled,
  })
  return (data?.platforms ?? [])
    .filter((platform) => isPublished(platform))
    .map((platform) => platform.name)
}

export default usePublishedPlatformNames
