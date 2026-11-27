import { describe, expect, it } from 'vitest'
import {
  createProject,
  normalizeProject,
  workflowEdgesFor,
  workflowNodeId,
  workflowNodesFor,
  workflowStageIndex,
  WORKFLOW_KINDS,
} from './model'

describe('studio workflow graph', () => {
  it('derives all stages in a fixed upstream-to-downstream order', () => {
    const project = createProject('workflow test')
    const shotId = project.shots[0].id
    const nodes = workflowNodesFor(project, shotId)

    expect(nodes.map(node => node.kind)).toEqual(WORKFLOW_KINDS)
    expect(nodes[0].id).toBe(workflowNodeId(shotId, 'script'))
    expect(workflowStageIndex('script')).toBeLessThan(workflowStageIndex('canvas'))
    expect(workflowStageIndex('continuity')).toBeLessThan(workflowStageIndex('generate'))
    expect(workflowStageIndex('sound')).toBeLessThan(workflowStageIndex('generate'))
    expect(workflowStageIndex('review')).toBeGreaterThan(workflowStageIndex('asset'))
    expect(workflowStageIndex('generate')).toBeLessThan(workflowStageIndex('asset'))
  })

  it('keeps persisted node ids/status and drops edges that point outside the shot', () => {
    const project = createProject('workflow test')
    const shotId = project.shots[0].id
    project.workflow.nodes = [
      {
        id: 'wf_persisted_prompt',
        kind: 'prompt',
        shotId,
        status: 'done',
        lastRunAt: '2026-11-21T10:00:00Z',
      },
    ]
    project.workflow.edges = [
      { from: workflowNodeId(shotId, 'script'), to: 'wf_persisted_prompt' },
      { from: 'wf_missing', to: workflowNodeId(shotId, 'canvas') },
      { from: workflowNodeId(shotId, 'shot'), to: 'wf_persisted_prompt' },
      { from: workflowNodeId(shotId, 'shot'), to: 'wf_persisted_prompt' },
    ]

    const nodes = workflowNodesFor(project, shotId)
    expect(nodes.find(node => node.kind === 'prompt')?.status).toBe('done')
    expect(nodes.find(node => node.kind === 'prompt')?.id).toBe('wf_persisted_prompt')
    expect(workflowEdgesFor(project, shotId)).toEqual([
      { from: workflowNodeId(shotId, 'script'), to: 'wf_persisted_prompt' },
      { from: workflowNodeId(shotId, 'shot'), to: 'wf_persisted_prompt' },
    ])
  })

  it('survives project normalization without losing workflow edges', () => {
    const project = createProject('workflow test')
    const shotId = project.shots[0].id
    project.workflow.edges = [
      { from: workflowNodeId(shotId, 'script'), to: workflowNodeId(shotId, 'shot') },
    ]
    const normalized = normalizeProject(project)
    expect(normalized.workflow.edges).toHaveLength(1)
    expect(normalized.workflow.edges[0].from).toContain(shotId)
  })
})
