// 悬浮窗编排信号 / 能力卡 / 上下文丢失透明底恢复的源码契约。
//
// 这些行为依赖真实网关事件与 WebView2，无法在 node 环境跑端到端；
// 这里锁住「接线存在」，真帧验证由 QA 注入 + 真实 Tauri 截图完成。
import { describe, expect, it } from 'vitest'
import source from '@/views/PetOverlayView.vue?raw'

describe('PetOverlayView —— 编排信号与透明底恢复', () => {
  it('订阅真实 session.event.progress 并归约成 pulse', () => {
    expect(source).toMatch(/rpc\.on\('session\.event\.progress', onOrchestrationProgress\)/)
    expect(source).toMatch(/reducePetPulse\(pulse\.value, payload, Date\.now\(\)\)/)
  })

  it('渲染脉冲文案与能力卡', () => {
    expect(source).toContain('{{ pulseChip }}')
    expect(source).toContain('<PetCapabilityCard')
    // 待审批数取 app store 与 /api/approvals 快照的较大值（悬浮窗独立 webview 双保险）。
    expect(source).toMatch(/summarizePetPulse\([\s\S]{0,200}appStore\.approvalCount/)
    expect(source).toMatch(/Math\.max\(appStore\.approvalCount, pendingApprovalCount\.value\)/)
  })

  it('上下文丢失回退完成后请求壳恢复透明底', () => {
    expect(source).toMatch(/initStage\(false\)\.finally\([\s\S]{0,240}restoreTransparentBackground\(\)/)
    expect(source).toMatch(/petOverlayResetBackground/)
  })
})
