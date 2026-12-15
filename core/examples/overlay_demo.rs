//! 多智能体悬浮层的**库级**冒烟：不经过 `mouse overlay`（该 CLI 入口已被 trae-agent-layer 下线）。
//!
//! 用途：证明 `desktop_automation::overlay::run` 可以被桌面端卡片坞/其它宿主直接复用，
//! 且自绘胶囊、悬停展开、边框闪烁、热键全停这些能力不依赖 CLI 路由。
//!
//! 用法：
//! ```text
//! cargo run --example overlay_demo -- 8
//! ```
//! 第二个参数是运行秒数（默认 8）。运行期间光标停在任一胶囊上 0.4s 可展开详情；
//! `Ctrl+Shift+X` 全停并闪边框，`Esc` 立即退出。

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use marguerite_core::desktop_automation::overlay::{self, Bubble, SharedBubbles};

const OWNERS: [(&str, (u8, u8, u8)); 3] = [
    ("MAIN", (0x22, 0xd3, 0xee)),
    ("EXPERT:design", (0xf4, 0x72, 0xb6)),
    ("TEAM:core", (0xa3, 0xe6, 0x35)),
];

fn main() {
    let seconds: f32 = std::env::args()
        .nth(1)
        .and_then(|raw| raw.parse::<f32>().ok())
        .unwrap_or(8.0)
        .clamp(1.0, 120.0);

    let shared: SharedBubbles = Arc::new(Mutex::new(Vec::new()));
    let writer = shared.clone();

    let producer = thread::spawn(move || {
        let start = Instant::now();
        // 后 40% 时间不再移动：真实的集群帧在两次移动之间有停顿，
        // 不停顿的话光标永远追不上气泡，悬停根本无法验证（进步复现过）。
        let settle_at = seconds * 0.6;
        while start.elapsed().as_secs_f32() < seconds {
            let t = start.elapsed().as_secs_f32();
            if t > settle_at {
                thread::sleep(Duration::from_millis(50));
                continue;
            }
            let mut frame = Vec::with_capacity(OWNERS.len());
            for (index, (label, rgb)) in OWNERS.iter().enumerate() {
                let phase = t * 0.9 + index as f32 * 1.7;
                frame.push(Bubble {
                    id: (index + 1) as u8,
                    label: (*label).to_string(),
                    rgb: *rgb,
                    x: 320 + index as i32 * 420 + (phase.sin() * 60.0) as i32,
                    y: 320 + index as i32 * 160 + (phase.cos() * 40.0) as i32,
                });
            }
            if let Ok(mut slot) = writer.lock() {
                *slot = frame;
            }
            thread::sleep(Duration::from_millis(16));
        }
    });

    println!(
        "[overlay_demo] 开始：{} 个气泡，{seconds}s（库级调用，不经 CLI）",
        OWNERS.len()
    );
    let drawn = overlay::run(shared, seconds, None);
    let _ = producer.join();

    match drawn {
        Ok(()) => println!("[overlay_demo] ok"),
        Err(error) => {
            eprintln!("[overlay_demo] failed: {error}");
            std::process::exit(1);
        }
    }
}
