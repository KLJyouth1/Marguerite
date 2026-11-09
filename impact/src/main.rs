use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use marguerite_impact::{render_report, serve, ImpactIndex};

struct Options {
    root: PathBuf,
    cache: PathBuf,
    file: Option<String>,
    name: Option<String>,
    depth: usize,
    rebuild: bool,
    serve: bool,
    refresh_ms: u64,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("marguerite-impact: {error}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<(), String> {
    let Some(options) = parse_args()? else {
        return Ok(());
    };
    if options.serve {
        return serve(
            &options.root,
            &options.cache,
            Duration::from_millis(options.refresh_ms),
        );
    }
    let index = ImpactIndex::build_with_cache(&options.root, &options.cache, options.rebuild)?;
    let report = index.query(
        options.file.as_deref().expect("required file"),
        options.name.as_deref().expect("required name"),
        options.depth,
    )?;
    print!("{}", render_report(&report));
    Ok(())
}

fn parse_args() -> Result<Option<Options>, String> {
    let mut root = PathBuf::from(".");
    let mut cache = None;
    let mut file = None;
    let mut name = None;
    let mut depth = 2usize;
    let mut rebuild = false;
    let mut serve_mode = false;
    let mut refresh_ms = 1000u64;
    let mut args = std::env::args().skip(1);
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "-h" | "--help" => {
                println!(
                    "用法: marguerite-impact --root <仓库目录> --file <相对路径> --name <符号> [--depth 1|2] [--cache <路径>] [--rebuild]\n\
                     常驻: marguerite-impact --serve --root <仓库目录> --cache <路径> [--refresh-ms 1000]\n\
                     请求: 每行一个 {{\"file\":\"路径\",\"name\":\"符号\",\"depth\":2}} JSON\n\
                     示例: cargo run --manifest-path impact/Cargo.toml -- --root . --file core/src/codeintel/search.rs --name search"
                );
                return Ok(None);
            }
            "--root" => root = PathBuf::from(next_value(&mut args, "--root")?),
            "--cache" => cache = Some(PathBuf::from(next_value(&mut args, "--cache")?)),
            "--rebuild" => rebuild = true,
            "--serve" => serve_mode = true,
            "--refresh-ms" => {
                refresh_ms = next_value(&mut args, "--refresh-ms")?
                    .parse()
                    .map_err(|_| "--refresh-ms 必须是非负整数".to_string())?;
            }
            "--file" => file = Some(next_value(&mut args, "--file")?),
            "--name" => name = Some(next_value(&mut args, "--name")?),
            "--depth" => {
                depth = next_value(&mut args, "--depth")?
                    .parse()
                    .map_err(|_| "--depth 必须是 1 或 2".to_string())?;
            }
            unknown => return Err(format!("未知参数 {unknown}；使用 --help 查看用法")),
        }
    }
    if serve_mode && (rebuild || file.is_some() || name.is_some()) {
        return Err("--serve 不接受 --rebuild、--file 或 --name；请先单独建立缓存".to_string());
    }
    if !serve_mode {
        file = Some(file.ok_or_else(|| "缺少 --file；使用 --help 查看用法".to_string())?);
        name = Some(name.ok_or_else(|| "缺少 --name；使用 --help 查看用法".to_string())?);
    }
    let cache = cache.unwrap_or_else(|| root.join(".impact-cache/index.json"));
    Ok(Some(Options {
        root,
        cache,
        file,
        name,
        depth,
        rebuild,
        serve: serve_mode,
        refresh_ms,
    }))
}

fn next_value(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    args.next().ok_or_else(|| format!("{flag} 缺少值"))
}
