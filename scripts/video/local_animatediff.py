#!/usr/bin/env python3
"""Local, offline-capable text-to-video via AnimateDiff-Lightning.

This script exists because the hosted Seedance/ARK route has no key in this
environment and the SCNet account has no schedulable GPU queue.  It runs on the
local CUDA device, downloads only the three required model snapshots from the
HF mirror configured by ``HF_ENDPOINT`` (default: https://hf-mirror.com), and
writes a real MP4 plus a JSON sidecar with the exact generation parameters.

Usage:
  .venv-video14/Scripts/python.exe scripts/video/local_animatediff.py \
      --prompt "..." --output deliverables/media-1116/ai-series/shots/s01.mp4

The first run downloads roughly 5 GB into ``--models-dir``.  Subsequent runs
reuse the snapshots.
"""
from __future__ import annotations

import argparse
import json
import os
import sys
import time
from pathlib import Path

os.environ.setdefault("HF_ENDPOINT", "https://hf-mirror.com")
os.environ.setdefault("HF_HUB_DISABLE_TELEMETRY", "1")

BASE_MODEL = "emilianJR/epiCRealism"
MOTION_ADAPTER = "guoyww/animatediff-motion-adapter-v1-5-2"
LORA_REPO = "ByteDance/AnimateDiff-Lightning"
LORA_FILE = "animatediff_lightning_4step_diffusers.safetensors"

BASE_PATTERNS = [
    "model_index.json",
    "scheduler/*",
    "text_encoder/*.json",
    "text_encoder/*.safetensors",
    "tokenizer/*",
    "unet/config.json",
    "unet/*.safetensors",
    "vae/config.json",
    "vae/*.safetensors",
    "feature_extractor/*.json",
]
MOTION_PATTERNS = ["config.json", "diffusion_pytorch_model.fp16.safetensors"]


def _snapshot(repo: str, patterns: list[str], models_dir: Path) -> Path:
    from huggingface_hub import snapshot_download

    target = models_dir / repo.replace("/", "--")
    print(f"[models] {repo} -> {target}", flush=True)
    snapshot_download(
        repo_id=repo,
        allow_patterns=patterns,
        local_dir=str(target),
        local_dir_use_symlinks=False,
        resume_download=True,
        max_workers=4,
    )
    return target


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--prompt", required=True)
    ap.add_argument("--negative", default=(
        "blurry, low quality, distorted face, deformed hands, extra fingers, "
        "watermark, text, logo, static image, duplicate frames, flicker"
    ))
    ap.add_argument("--output", required=True)
    ap.add_argument("--models-dir", default=".cache/animatediff-models")
    ap.add_argument("--frames", type=int, default=16)
    ap.add_argument("--width", type=int, default=512)
    ap.add_argument("--height", type=int, default=512)
    ap.add_argument("--steps", type=int, default=4)
    ap.add_argument("--guidance", type=float, default=1.0)
    ap.add_argument("--fps", type=int, default=8)
    ap.add_argument("--seed", type=int, default=20261122)
    ap.add_argument("--offload", choices=["model", "sequential", "none"], default="model")
    ap.add_argument("--download-only", action="store_true")
    args = ap.parse_args()

    import torch
    from diffusers import AnimateDiffPipeline, EulerDiscreteScheduler, MotionAdapter
    from diffusers.utils import export_to_video

    if not torch.cuda.is_available():
        print("[FAIL] CUDA is unavailable; this script refuses to silently fall back to CPU", file=sys.stderr)
        return 2

    models_dir = Path(args.models_dir).resolve()
    models_dir.mkdir(parents=True, exist_ok=True)
    base_dir = _snapshot(BASE_MODEL, BASE_PATTERNS, models_dir)
    motion_dir = _snapshot(MOTION_ADAPTER, MOTION_PATTERNS, models_dir)
    lora_dir = _snapshot(LORA_REPO, [LORA_FILE], models_dir)
    lora_path = lora_dir / LORA_FILE
    if not lora_path.is_file():
        print(f"[FAIL] LoRA missing after download: {lora_path}", file=sys.stderr)
        return 2
    if args.download_only:
        print("[OK] snapshots present")
        return 0

    dtype = torch.float16
    print("[load] motion adapter", flush=True)
    adapter = MotionAdapter.from_pretrained(
        str(motion_dir),
        torch_dtype=dtype,
        variant="fp16",
    )
    # ByteDance's *_diffusers.safetensors files are a full distilled motion
    # module (567 tensors, exactly the MotionAdapter state dict), not a PEFT
    # LoRA.  Loading them through load_lora_weights fails with "Invalid LoRA
    # checkpoint"; load them over the adapter instead.
    print("[load] lightning motion module", flush=True)
    from safetensors.torch import load_file

    lightning_state = load_file(str(lora_path))
    missing, unexpected = adapter.load_state_dict(lightning_state, strict=False)
    if missing or unexpected:
        print(
            f"[FAIL] lightning motion module mismatch: missing={missing[:5]} "
            f"unexpected={unexpected[:5]}",
            file=sys.stderr,
        )
        return 2
    print("[load] base pipeline", flush=True)
    pipe = AnimateDiffPipeline.from_pretrained(
        str(base_dir),
        motion_adapter=adapter,
        torch_dtype=dtype,
        safety_checker=None,
        requires_safety_checker=False,
    )
    pipe.scheduler = EulerDiscreteScheduler.from_config(
        pipe.scheduler.config, timestep_spacing="trailing"
    )
    if args.offload == "sequential":
        pipe.enable_sequential_cpu_offload()
    elif args.offload == "model":
        pipe.enable_model_cpu_offload()
    else:
        pipe.to("cuda")
    pipe.enable_vae_slicing()
    try:
        pipe.enable_vae_tiling()
    except Exception:
        pass

    generator = torch.Generator(device="cpu").manual_seed(args.seed)
    started = time.time()
    print(
        f"[generate] {args.width}x{args.height} frames={args.frames} "
        f"steps={args.steps} guidance={args.guidance} seed={args.seed}",
        flush=True,
    )
    result = pipe(
        prompt=args.prompt,
        negative_prompt=args.negative,
        num_frames=args.frames,
        height=args.height,
        width=args.width,
        num_inference_steps=args.steps,
        guidance_scale=args.guidance,
        generator=generator,
    )
    frames = result.frames[0]
    elapsed = time.time() - started

    output = Path(args.output)
    output.parent.mkdir(parents=True, exist_ok=True)
    export_to_video(frames, str(output), fps=args.fps, macro_block_size=1)
    sidecar = output.with_suffix(".json")
    sidecar.write_text(
        json.dumps(
            {
                "engine": "AnimateDiff-Lightning",
                "base_model": BASE_MODEL,
                "motion_adapter": MOTION_ADAPTER,
                "lightning_motion_module": f"{LORA_REPO}/{LORA_FILE}",
                "prompt": args.prompt,
                "negative_prompt": args.negative,
                "num_frames": args.frames,
                "width": args.width,
                "height": args.height,
                "num_inference_steps": args.steps,
                "guidance_scale": args.guidance,
                "fps": args.fps,
                "seed": args.seed,
                "offload": args.offload,
                "elapsed_seconds": round(elapsed, 2),
                "output": str(output),
                "frames_are_generated_not_interpolated": True,
            },
            ensure_ascii=False,
            indent=2,
        ),
        encoding="utf-8",
    )
    print(f"[OK] {output} ({output.stat().st_size} bytes, {elapsed:.1f}s)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
