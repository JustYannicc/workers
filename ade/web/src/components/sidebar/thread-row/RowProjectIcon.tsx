import { ProjectDot } from '@/components/projects/ProjectDot'
import { ProjectIcon } from '@/components/projects/ProjectIcon'
import type { SidebarRowProject } from './types'

/** A chat project's own icon; the folder for a plain one. */
export function RowProjectIcon({ project }: { project: SidebarRowProject }) {
  return project.own ? (
    <ProjectIcon project={project.own} />
  ) : (
    <ProjectDot color={project.color} />
  )
}
