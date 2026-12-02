# 设置页 Mallow 桌宠开关（2026-11-30 P7）

- 遗留补齐：此前桌宠只能经托盘恢复，设置页没有开关。
- 新增文件：`webui/src/components/marguerite/MallowSettingsToggle.vue` +
  `MallowSettingsToggle.test.ts`（独立 harness 7/7 通过，vue-tsc 0 报错）。

## 1. 开关是真的，不是摆设

- **读/写真实偏好存储**：与 `useMallowPet` / App.vue onMounted 同一个 key
  `marguerite.mallow-pet.prefs.v1`，字段 `visible`，默认开（缺省
  `visible=true`，与桌宠默认开一致）；JSON 损坏 / 字段非法时逐项回退默认值。
- **在桌面壳里调真实命令**：开 → `mallow_pet_show`，关 → `mallow_pet_hide`
 （与托盘同一批命令，`gui/src-tauri/src/mallow_pet.rs`，已在 lib.rs
  `invoke_handler` 里）。窗口立即显/隐；命令失败时偏好不改动、错误原样显示。
- **不在桌面壳里不谎报**：无 invoke 时开关只写偏好，状态明示
  “偏好已保存，下次在桌面端启动时生效”——App.vue 启动时读同一偏好
  决定是否自动唤醒桌宠。绝不谎称窗口已打开。
- **存储不可用不谎报**：写偏好失败时状态显示“操作失败”，不写“已保存”。

## 2. 挂载点（宿主合并时接，本组件不改路由、不改 App.vue）

设置页外观分区（路由 `/settings/appearance` 附近的偏好区）挂一行：

```vue
<script setup lang="ts">
import MallowSettingsToggle from './MallowSettingsToggle.vue'
import { getDesktopInvoke } from '../platform/desktopBridge'
</script>

<MallowSettingsToggle :invoke="getDesktopInvoke()" />
```

`invoke` 不传时组件自动走“只写偏好”分支。注意：设置页与桌宠窗口是
两个窗口——开关写偏好后，若当前桌宠窗口开着，`mallow_pet_hide` 会直接
把它隐藏；反之 `mallow_pet_show` 会建窗/置前（幂等）。托盘恢复仍可
用，两条路写同一个偏好，不打架。

## 3. 未做的事

- 勿扰（DND）开关不在本次范围：`useMallowPet` 已有 `dnd` 偏好与
  `setDnd`，如需设置页入口可另起一小件。
- 桌宠点击仍打开聊天（只追加摸头），见 Mallow 升级遗留，未动。
- 未在真机看过：设置页渲染与开关手感待 Windows 本机目视验收。
