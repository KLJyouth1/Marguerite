# 3D 玛格丽特公主 —— headless Blender 管线

PRD：`docs/prd/2026-11-17-princess-3d.md` 的代码载体（解读 A：写实比例原创角色，米制 1:1）。

## 四件套交付（F7，缺一不称完成）

`.blend` + `.fbx` + `.glb` + 渲染图 + 校验报告（`princess.v1_*` 版本线，不覆盖）。

## 运行（随仓 Blender 4.5.9，CPU 渲染）

```bash
third_party/blender/blender-4.5.9-windows-x64/blender.exe --background \
  --python blender/princess/princess_pipeline.py -- --out-dir outputs/princess
```

调试（跳过渲染，报告如实标注 `renderSkipped=true`）：

```bash
third_party/blender/blender-4.5.9-windows-x64/blender.exe --background \
  --python blender/princess/princess_pipeline.py -- --out-dir outputs/princess --skip-render
```

## 纯校验模式（无 Blender，CI 可跑）

```bash
python blender/princess/princess_pipeline.py --verify-glb outputs/princess/princess.v1.glb --height 1.65
```

- `glb_readback.py`：纯 stdlib 的 GLB 回读量具（mesh/material 非空 + 身高差 ±0.05m）。
- `scan_gate.py`：真人扫描重建通道（F8）——输入契约（≥24 张环绕照片或 OBJ/PLY 网格）
  + 肖像授权门禁；缺任一拒绝启动并逐项列缺，0 冒充产物。

## 工位交棒（blender-swarm-modeling 纪律）

blockout / material / light / render / export 五工位各出验收单（`handoff` 字段），
任一 `station_pass=false` 即拒绝交棒。细化未完成时报告如实标
「代理级（blockout），非精模」，不冒充精模或扫描级（AC-11）。
