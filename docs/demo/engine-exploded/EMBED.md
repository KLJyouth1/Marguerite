# 官网嵌入说明

## 边界

- 本文只给现有官网演示节的嵌入片段，**不修改 `website/`、不新增导航页**。
- 部署时把整个 `engine-exploded/` 目录作为同源静态资产发布。下面示例假定入口映射为 `/demos/engine-exploded/index.html`；若官网路径不同，只改 iframe 的 `src`。
- 页面运行不依赖第三方 CDN、远程字体、远程模型或贴图。参数均为“演示参数，非真实机型数据”。

## 可粘贴 section

```html
<section class="engine-exploded-demo" aria-labelledby="engine-exploded-title">
  <h2 id="engine-exploded-title">涡扇发动机爆炸拆解交互演示</h2>
  <p>演示参数，非真实机型数据。模型由程序化基元拼装。</p>
  <iframe
    class="engine-exploded-demo__frame"
    src="/demos/engine-exploded/index.html"
    title="TURBO-9X 涡扇发动机爆炸拆解交互演示"
    width="1440"
    height="900"
    loading="lazy"
    sandbox="allow-scripts allow-same-origin"
  ></iframe>
</section>

<style>
.engine-exploded-demo {
  margin: 0;
  background: #04070c;
  color: #cfe3ee;
}
.engine-exploded-demo__frame {
  display: block;
  width: 100%;
  max-width: 1440px;
  height: 900px;
  margin: 0 auto;
  border: 0;
}
@media (max-width: 720px) {
  .engine-exploded-demo__frame {
    max-width: 390px;
    height: 844px;
  }
}
</style>
```

## 视口与安全裁切

| 用途 | 实测/目标视口 | 嵌入建议 |
|---|---:|---|
| 桌面 | 1440×900 | iframe 宽不超过 1440px，高度 900px；保持完整四区布局 |
| 手机竖屏 | 390×844 | iframe 宽不超过 390px，高度 844px；页面内以 mobile-tabs 切换零件、视图、参数和时间轴 |

不要把桌面 iframe 强行缩成手机宽度；移动端规则会自行切换面板。若官网可用高度不足，允许纵向裁切 iframe 外区域，不要给 iframe 加横向滚动。

## 降级与验收

- 强制静态降级入口：`/demos/engine-exploded/index.html?degrade=1`。
- 降级文案必须为“当前设备不支持 3D，已降级为静态视图”。
- 上线前按 `MEASURE.md` 复测离线请求、页面错误、390 横向溢出、键盘与降级路径；本文件不代表已实际修改或上线官网。

## 渲染限制与降级路径（必须保留）

**当前是 Canvas2D 伪 3D，不是 WebGL 真 3D。** 不得把它宣传成“WebGL 3D 引擎”或真实机型渲染器；几何由程序化基元拼装，参数仅为演示值。

静态图兜底路径：

1. 浏览器无 WebGL 时，页面自动进入降级状态，显示内置静态拼接图和“当前设备不支持 3D，已降级为静态视图”。静态图是内嵌 data PNG，不发外部请求。
2. 低性能设备或需要明确展示降级态时，使用 `/demos/engine-exploded/index.html?degrade=1`；页面顶栏的“强制降级视图（测试）”按钮也可手动切换。
3. 降级不是白屏，也不依赖 WebGL、CDN、远程模型或贴图。

## 当前验收边界

本轮 `INDEPENDENT_VERIFY_EXIT=0`：两个视口的五档拆解均 `inside=true`，移动 HUD 交叠面积为 0，390 横向溢出为 0；详细原始值见 `MEASURE.md`。目前只实测本机 Chromium，嵌入官网后仍应在目标站点环境复测。
