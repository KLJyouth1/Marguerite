use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{json, Value};

use crate::{ImpactIndex, ImpactReport};

pub struct ResidentIndex {
    root: PathBuf,
    cache_path: PathBuf,
    index: ImpactIndex,
    last_refresh: Instant,
    refresh_interval: Duration,
    cache_loads: usize,
}

struct QueryOutcome {
    report: ImpactReport,
    refreshed: bool,
    query_us: u128,
}

impl ResidentIndex {
    pub fn load(
        root: &Path,
        cache_path: &Path,
        refresh_interval: Duration,
    ) -> Result<Self, String> {
        let root = root
            .canonicalize()
            .map_err(|error| format!("无法读取仓库根目录 {}: {error}", root.display()))?;
        let index = ImpactIndex::load_cached(&root, cache_path)?;
        Ok(Self {
            root: root.to_path_buf(),
            cache_path: cache_path.to_path_buf(),
            index,
            last_refresh: Instant::now(),
            refresh_interval,
            cache_loads: 1,
        })
    }

    pub fn query(&mut self, file: &str, name: &str, depth: usize) -> Result<ImpactReport, String> {
        Ok(self.query_outcome(file, name, depth)?.report)
    }

    fn query_outcome(
        &mut self,
        file: &str,
        name: &str,
        depth: usize,
    ) -> Result<QueryOutcome, String> {
        let started = Instant::now();
        let mut refreshed = false;
        if self.last_refresh.elapsed() >= self.refresh_interval {
            self.index.refresh_from_disk(&self.root, &self.cache_path)?;
            self.last_refresh = Instant::now();
            refreshed = true;
        }
        let report = self.index.query(file, name, depth)?;
        Ok(QueryOutcome {
            report,
            refreshed,
            query_us: started.elapsed().as_micros(),
        })
    }

    pub fn graph_fingerprint(&self) -> String {
        self.index.graph_fingerprint()
    }

    pub fn cache_load_count(&self) -> usize {
        self.cache_loads
    }
}

#[derive(Deserialize)]
struct QueryRequest {
    file: String,
    name: String,
    #[serde(default = "default_depth")]
    depth: usize,
}

fn default_depth() -> usize {
    2
}

pub fn serve(root: &Path, cache_path: &Path, refresh_interval: Duration) -> Result<(), String> {
    let started = Instant::now();
    let mut resident = ResidentIndex::load(root, cache_path, refresh_interval)?;
    let cache_load_ms = started.elapsed().as_millis();
    let ready = json!({
        "type": "ready",
        "pid": std::process::id(),
        "cache_load_ms": cache_load_ms,
        "cache_loads": resident.cache_load_count(),
        "refresh_interval_ms": refresh_interval.as_millis(),
        "graph_fingerprint": resident.graph_fingerprint(),
    });
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    write_message(&mut stdout, &ready)?;
    for line in stdin.lock().lines() {
        let line = line.map_err(|error| format!("读取查询请求失败: {error}"))?;
        if line.trim().is_empty() {
            continue;
        }
        let started = Instant::now();
        let response = match serde_json::from_str::<QueryRequest>(&line) {
            Ok(request) => {
                match resident.query_outcome(&request.file, &request.name, request.depth) {
                    Ok(outcome) => json!({
                        "ok": true,
                        "refreshed": outcome.refreshed,
                        "query_us": outcome.query_us,
                        "report": outcome.report,
                    }),
                    Err(error) => json!({
                        "ok": false,
                        "refreshed": false,
                        "query_us": started.elapsed().as_micros(),
                        "error": error,
                    }),
                }
            }
            Err(error) => json!({
                "ok": false,
                "refreshed": false,
                "query_us": started.elapsed().as_micros(),
                "error": format!("请求 JSON 无效: {error}"),
            }),
        };
        write_message(&mut stdout, &response)?;
    }
    Ok(())
}

fn write_message(stdout: &mut impl Write, value: &Value) -> Result<(), String> {
    serde_json::to_writer(&mut *stdout, value)
        .map_err(|error| format!("序列化响应失败: {error}"))?;
    stdout
        .write_all(b"\n")
        .map_err(|error| format!("写入响应失败: {error}"))?;
    stdout
        .flush()
        .map_err(|error| format!("刷新响应失败: {error}"))
}
