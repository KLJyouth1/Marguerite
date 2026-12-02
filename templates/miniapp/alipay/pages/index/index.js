// 首页脚本：展示问候并回显一句话需求（由 Marguerite miniapp.scaffold 生成，支付宝平台）。
Page({
  data: {
    motto: 'Hello Marguerite',
    brief: ''
  },
  onLoad() {
    const app = getApp()
    const brief = app && app.globalData ? app.globalData.brief : ''
    this.setData({ brief: brief || '' })
  },
  onTapGreeting() {
    my.showToast({ content: this.data.motto, type: 'success' })
  }
})
