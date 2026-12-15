//! 鼠标集群：多个「逻辑指针」按编排移动，并输出可可视化的帧与事件。
//!
//! # 它解决什么
//!
//! 主智能体 / 专家 / 团队 / 子代理 / 蜂群 各自都可能需要操作桌面。串行执行时用户
//! 只能看到一个光标闪来闪去，**看不出是谁在动、动到哪、下一步是谁**。本模块把每次
//! 交互拆成「逻辑指针（worker）」：每个 worker 有 id、颜色、所有者标签，按轨迹移动，
//! 并逐帧产出 `Frame`（坐标快照）与 `ClusterEvent`（开始/移动/点击/结束）。
//!
//! # 显示与归属（回答「怎么显示、怎么知道谁在控制」）
//!
//! 1. **终端/日志**：`render_ascii` 把虚拟屏幕压成网格，每个 worker 用一位数字表示，
//!    图例给出 `1 MAIN #ffffff` 这类映射；帧可按间隔打印，形成"多光标动画"。
//! 2. **覆盖层（设计已定，本轮未实现）**：Windows 只有**一个**硬件光标，多光标必须
//!    由置顶小窗逐 agent 绘制（每个 agent 一个自绘胶囊，可点击终止）。消费 `Frame` 即可：按 `worker.color` 取色。
//!    箭头 + 在指针旁画 `owner` 标签 + 半透明轨迹尾。`ClusterEvent` 供事件流/审计。
//! 3. **归属**：`owner` 是唯一真源，UI 不做二次推断；蜂群成员保留 `swarm#k` 编号，
//!    便于从帧数据回溯到具体成员。
//!
//! # 安全
//!
//! 默认 **dry-run**（只产帧与事件，不动鼠标）；`live=true` 才注入，且**点击**必须由
//! 调用方显式开启——避免"演示编排"在用户桌面上误点。

use std::time::Duration;

use crate::desktop_automation::pointer;

/// 移到目标点后、点击前的光标稳定等待（毫秒）。
const CLICK_SETTLE_MS: u64 = 40;
/// 帧率（fps）换算成每帧间隔毫秒数时的每秒毫秒数。
const MILLIS_PER_SECOND: f64 = 1000.0;

/// 谁在控制这个指针。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnerKind {
    Main,
    Expert(String),
    Team(String),
    Subagent(String),
    Swarm(u32),
}

impl OwnerKind {
    /// 覆盖层/图例用的颜色（十六进制，前端可直接消费）。
    pub fn color(&self) -> &'static str {
        match self {
            OwnerKind::Main => "#ffffff",
            OwnerKind::Expert(_) => "#22d3ee",
            OwnerKind::Team(_) => "#f472b6",
            OwnerKind::Subagent(_) => "#fbbf24",
            OwnerKind::Swarm(_) => "#34d399",
        }
    }

    /// 图例标签：`MAIN` / `EXPERT:design` / `TEAM:core` / `SUB:12` / `SWARM#3`。
    pub fn label(&self) -> String {
        match self {
            OwnerKind::Main => "MAIN".to_string(),
            OwnerKind::Expert(n) => format!("EXPERT:{n}"),
            OwnerKind::Team(n) => format!("TEAM:{n}"),
            OwnerKind::Subagent(n) => format!("SUB:{n}"),
            OwnerKind::Swarm(k) => format!("SWARM#{k}"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct PointerWorker {
    pub id: u8,
    pub owner: OwnerKind,
}

impl PointerWorker {
    pub fn color(&self) -> &'static str {
        self.owner.color()
    }
    pub fn label(&self) -> String {
        self.owner.label()
    }
}

/// 解析 `--owners`：逗号分隔，支持 `main` / `expert:<name>` / `team[:<name>]` /
/// `sub:<id>` / `swarm:<n>`（展开 n 个成员）。
pub fn parse_owners(spec: &str) -> Result<Vec<PointerWorker>, String> {
    let mut out: Vec<PointerWorker> = Vec::new();
    let mut push = |owner: OwnerKind| -> Result<(), String> {
        let id = out.len() + 1;
        if id > 9 {
            return Err("同一屏最多 9 个指针（ASCII 单位数字）；覆盖层可放宽到 26".to_string());
        }
        out.push(PointerWorker {
            id: id as u8,
            owner,
        });
        Ok(())
    };
    for raw in spec.split(',') {
        let item = raw.trim();
        if item.is_empty() {
            continue;
        }
        let (head, tail) = match item.split_once(':') {
            Some((h, t)) => (h.trim(), Some(t.trim())),
            None => (item, None),
        };
        match head {
            "main" => push(OwnerKind::Main)?,
            "expert" => {
                let name = tail
                    .filter(|t| !t.is_empty())
                    .ok_or("expert 需要 :<name>")?;
                push(OwnerKind::Expert(name.to_string()))?
            }
            "team" => {
                let name = tail.filter(|t| !t.is_empty()).unwrap_or("core");
                push(OwnerKind::Team(name.to_string()))?
            }
            "sub" | "subagent" => {
                let id = tail.filter(|t| !t.is_empty()).unwrap_or("1");
                push(OwnerKind::Subagent(id.to_string()))?
            }
            "swarm" => {
                let n: u32 = tail
                    .filter(|t| !t.is_empty())
                    .unwrap_or("3")
                    .parse()
                    .map_err(|_| "swarm:<n> 的 n 必须是正整数".to_string())?;
                for k in 1..=n {
                    push(OwnerKind::Swarm(k))?;
                }
            }
            other => {
                return Err(format!(
                    "未知所有者 '{other}'（支持 main/expert:/team/sub:/swarm:）"
                ))
            }
        }
    }
    if out.is_empty() {
        return Err("至少需要一个所有者，例如 --owners main,expert:design,swarm:3".to_string());
    }
    Ok(out)
}

/// 屏幕边界 `(x, y, w, h)`；非 Windows 或注入不可用时退回一个可见的假想屏（仅干跑）。
pub fn bounds_or_default() -> (i32, i32, i32, i32) {
    pointer::bounds().unwrap_or((0, 0, 1920, 1080))
}

/// 确定性锚点：按环形均匀分布在内缩 12% 的矩形里，保证互不重合。
pub fn anchors(bounds: (i32, i32, i32, i32), n: usize) -> Vec<(i32, i32)> {
    let (bx, by, bw, bh) = bounds;
    let cx = bx as f64 + bw as f64 / 2.0;
    let cy = by as f64 + bh as f64 / 2.0;
    let rx = bw as f64 * 0.38;
    let ry = bh as f64 * 0.32;
    (0..n)
        .map(|i| {
            let a = std::f64::consts::TAU * (i as f64) / (n as f64).max(1.0)
                - std::f64::consts::FRAC_PI_2;
            ((cx + rx * a.cos()) as i32, (cy + ry * a.sin()) as i32)
        })
        .collect()
}

/// 平滑插值（smoothstep）：起步与收尾都减速，像人手的移动。
pub fn ease(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 轨迹：从 `from` 到 `to`，共 `ticks` 个采样点（最后一点严格等于 `to`）。
pub fn trajectory(from: (i32, i32), to: (i32, i32), ticks: usize) -> Vec<(i32, i32)> {
    let ticks = ticks.max(1);
    (1..=ticks)
        .map(|i| {
            let t = ease(i as f64 / ticks as f64);
            (
                (from.0 as f64 + (to.0 - from.0) as f64 * t).round() as i32,
                (from.1 as f64 + (to.1 - from.1) as f64 * t).round() as i32,
            )
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClusterEvent {
    Started {
        workers: usize,
    },
    Moved {
        id: u8,
        x: i32,
        y: i32,
        tick: u32,
    },
    Clicked {
        id: u8,
        button: &'static str,
        x: i32,
        y: i32,
    },
    Finished {
        ticks: u32,
        live: bool,
    },
}

#[derive(Debug, Clone)]
pub struct Frame {
    pub tick: u32,
    pub positions: Vec<(u8, i32, i32)>,
}

pub struct ClusterSpec {
    pub workers: Vec<PointerWorker>,
    pub bounds: (i32, i32, i32, i32),
    pub seconds: f64,
    pub fps: u32,
    /// 真实注入硬件光标（默认 false：只产帧/事件）
    pub live: bool,
    /// 允许真实点击（默认 false；必须与 live 同时为真才生效）
    pub clicks: bool,
    /// 显式目标点（`x,y;x,y;...`）：给定时每个 worker 飞向自己的目标，
    /// 而不是环形锚点——这是「让某个 agent 去点某个元素」的执行形态。
    pub targets: Option<Vec<(i32, i32)>>,
}

impl ClusterSpec {
    pub fn ticks(&self) -> u32 {
        ((self.seconds.max(0.2)) * (self.fps.max(1) as f64)).round() as u32
    }
}

/// 执行一次集群编排。返回全部事件（供 CLI/网关/覆盖层消费）。
pub fn run(
    spec: &ClusterSpec,
    mut on_event: impl FnMut(&ClusterEvent),
    mut on_frame: impl FnMut(&Frame),
) -> Result<Vec<ClusterEvent>, String> {
    let n = spec.workers.len();
    if n == 0 {
        return Err("没有指针可编排".to_string());
    }
    let ticks = spec.ticks();
    let anchors_target = match &spec.targets {
        Some(t) if !t.is_empty() => {
            let mut v = t.clone();
            v.truncate(n);
            while v.len() < n {
                v.push(t[t.len() - 1]);
            }
            v
        }
        _ => anchors(spec.bounds, n),
    };
    let mut events = Vec::new();
    let emit = |e: ClusterEvent,
                events: &mut Vec<ClusterEvent>,
                on_event: &mut dyn FnMut(&ClusterEvent)| {
        on_event(&e);
        events.push(e);
    };

    emit(
        ClusterEvent::Started { workers: n },
        &mut events,
        &mut on_event,
    );

    // 起点：沿屏幕底部散开（避免所有指针从同一点冒出，可视化会糊成一团）
    let (bx, _by, bw, bh) = spec.bounds;
    let starts: Vec<(i32, i32)> = (0..n)
        .map(|i| {
            let step = bw as f64 / (n as f64 + 1.0);
            (bx + (step * (i as f64 + 1.0)) as i32, bh * 4 / 5)
        })
        .collect();
    let tracks: Vec<Vec<(i32, i32)>> = (0..n)
        .map(|i| trajectory(starts[i], anchors_target[i], ticks as usize))
        .collect();

    let last = (ticks.saturating_sub(1)) as usize;
    for tick in 0..ticks {
        let mut positions = Vec::with_capacity(n);
        for (i, w) in spec.workers.iter().enumerate() {
            let (x, y) = tracks[i][tick as usize];
            positions.push((w.id, x, y));
            if spec.live {
                pointer::move_to(x, y)?;
            }
            emit(
                ClusterEvent::Moved {
                    id: w.id,
                    x,
                    y,
                    tick,
                },
                &mut events,
                &mut on_event,
            );
        }
        // 点击必须发生在**各自目标点**上：硬件光标只有一个，所以逐个「先移到位、再点」。
        // 旧实现在同一位置连点，三个 agent 的点击全落在最后一个指针处（真实验收时暴露：
        // 页面状态根本没有变化）。选在末帧，保证轨迹已收敛到目标。
        if spec.clicks && tick as usize == last {
            for (i, w) in spec.workers.iter().enumerate() {
                let (cx, cy) = tracks[i][last];
                if spec.live {
                    pointer::move_to(cx, cy)?;
                    std::thread::sleep(Duration::from_millis(CLICK_SETTLE_MS));
                    pointer::click(false, 1)?;
                }
                emit(
                    ClusterEvent::Clicked {
                        id: w.id,
                        button: "left",
                        x: cx,
                        y: cy,
                    },
                    &mut events,
                    &mut on_event,
                );
            }
        }
        on_frame(&Frame { tick, positions });
        if spec.live {
            std::thread::sleep(Duration::from_millis(
                (MILLIS_PER_SECOND / spec.fps.max(1) as f64).round() as u64,
            ));
        }
    }
    emit(
        ClusterEvent::Finished {
            ticks,
            live: spec.live,
        },
        &mut events,
        &mut on_event,
    );
    Ok(events)
}

/// 把一帧压成 ASCII 网格（单位数字 = worker id），并附「谁在控制」图例。
pub fn render_ascii(
    frame: &Frame,
    bounds: (i32, i32, i32, i32),
    cols: usize,
    rows: usize,
    workers: &[PointerWorker],
) -> String {
    let (bx, by, bw, bh) = bounds;
    let cols = cols.max(20);
    let rows = rows.max(8);
    let mut grid = vec![vec!['·'; cols]; rows];
    for (id, x, y) in &frame.positions {
        let cx = (((*x - bx) as f64 / bw.max(1) as f64) * (cols - 1) as f64).round() as isize;
        let cy = (((*y - by) as f64 / bh.max(1) as f64) * (rows - 1) as f64).round() as isize;
        let cx = cx.clamp(0, cols as isize - 1) as usize;
        let cy = cy.clamp(0, rows as isize - 1) as usize;
        grid[cy][cx] = std::char::from_digit((*id as u32) % 10, 10).unwrap_or('?');
    }
    let mut out = String::new();
    out.push('┌');
    out.push_str(&"─".repeat(cols));
    out.push_str("┐\n");
    for row in grid {
        out.push('│');
        out.extend(row);
        out.push_str("│\n");
    }
    out.push('└');
    out.push_str(&"─".repeat(cols));
    out.push_str("┘\n");
    for w in workers {
        out.push_str(&format!("  {} {:<18} {}\n", w.id, w.label(), w.color()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_owners_expands_swarm_and_assigns_ids() {
        let ws = parse_owners("main,expert:design,team,sub:12,swarm:3").unwrap();
        assert_eq!(ws.len(), 7, "1 main + 1 expert + 1 team + 1 sub + 3 swarm");
        assert_eq!(ws[0].id, 1);
        assert_eq!(ws[0].owner, OwnerKind::Main);
        assert_eq!(ws[1].label(), "EXPERT:design");
        assert_eq!(ws[2].label(), "TEAM:core");
        assert_eq!(ws[3].label(), "SUB:12");
        assert_eq!(ws[6].label(), "SWARM#3");
    }

    #[test]
    fn parse_owners_rejects_unknown_and_empty() {
        assert!(parse_owners("robot").is_err());
        assert!(parse_owners("").is_err());
        assert!(parse_owners("expert").is_err(), "expert 缺 name 必须报错");
    }

    #[test]
    fn anchors_are_unique_and_inside_bounds() {
        let b = (0, 0, 1920, 1080);
        let a = anchors(b, 5);
        assert_eq!(a.len(), 5);
        let mut sorted = a.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), 5, "锚点必须互不重合");
        for (x, y) in a {
            assert!(x > 0 && x < 1920 && y > 0 && y < 1080, "越界: {x},{y}");
        }
    }

    #[test]
    fn trajectory_ends_exactly_at_target_and_is_monotonic_eased() {
        let t = trajectory((0, 0), (100, 50), 10);
        assert_eq!(t.len(), 10);
        assert_eq!(t[9], (100, 50), "最后一点必须落在目标");
        assert!(t[0].0 < t[9].0);
        // 平滑：中段步长应大于首段（加速）
        let first = t[1].0 - t[0].0;
        let mid = t[5].0 - t[4].0;
        assert!(mid >= first, "smoothstep 应当先加速：{first} vs {mid}");
    }

    #[test]
    fn ascii_contains_every_id_and_legend() {
        let workers = parse_owners("main,expert:design").unwrap();
        let frame = Frame {
            tick: 0,
            positions: vec![(1, 100, 100), (2, 1600, 900)],
        };
        let art = render_ascii(&frame, (0, 0, 1920, 1080), 60, 16, &workers);
        assert!(art.contains('1') && art.contains('2'));
        assert!(art.contains("MAIN") && art.contains("EXPERT:design"));
        assert!(art.contains("#ffffff") && art.contains("#22d3ee"));
    }

    #[test]
    fn run_dry_emits_started_moved_finished_without_touching_os() {
        let workers = parse_owners("main,swarm:2").unwrap();
        let spec = ClusterSpec {
            workers,
            bounds: (0, 0, 800, 600),
            seconds: 0.3,
            fps: 10,
            live: false,
            clicks: false,
            targets: None,
        };
        let mut frames = 0;
        let events = run(&spec, |_| {}, |_| frames += 1).unwrap();
        assert!(frames > 0, "必须产出帧供可视化");
        assert!(matches!(
            events.first(),
            Some(ClusterEvent::Started { workers: 3 })
        ));
        assert!(matches!(
            events.last(),
            Some(ClusterEvent::Finished { live: false, .. })
        ));
        assert!(
            events
                .iter()
                .filter(|e| matches!(e, ClusterEvent::Moved { .. }))
                .count()
                >= 6
        );
    }
}
