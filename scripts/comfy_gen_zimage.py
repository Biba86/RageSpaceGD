#!/usr/bin/env python3
"""comfy_gen_zimage.py — Z-Image-Turbo-Bildzyklus über die lokale ComfyUI-API.

Login-frei, komplett lokal: z_image_turbo_bf16 + qwen_3_4b + ae.safetensors.

Nutzung:
  python3 scripts/comfy_gen_zimage.py --prompt "..." --out zielpfad.png
  python3 scripts/comfy_gen_zimage.py --prompt-file p.txt --out x.png --seed 7
"""
import argparse
import json
import sys
import time
import urllib.error
import urllib.request
from urllib.parse import quote


def api(host: str, path: str, payload=None) -> dict:
    url = "http://" + host + path
    data = json.dumps(payload).encode() if payload is not None else None
    req = urllib.request.Request(url, data=data,
                                 headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=30) as resp:
        body = resp.read()
        return json.loads(body) if body else {}


def fetch_image(host: str, filename: str, subfolder: str) -> bytes:
    path = ("/view?filename=" + quote(filename) + "&subfolder=" +
            quote(subfolder or "") + "&type=output")
    req = urllib.request.Request("http://" + host + path)
    with urllib.request.urlopen(req, timeout=120) as resp:
        return resp.read()


def main() -> int:
    ap = argparse.ArgumentParser(description="Z-Image-Turbo-Bildzyklus für RageSpace")
    ap.add_argument("--host", default="127.0.0.1:8188")
    ap.add_argument("--prompt", default="")
    ap.add_argument("--prompt-file", default="")
    ap.add_argument("--out", required=True)
    ap.add_argument("--seed", type=int, default=0)
    ap.add_argument("--steps", type=int, default=8)
    ap.add_argument("--cfg", type=float, default=1.0)
    ap.add_argument("--width", type=int, default=2048)
    ap.add_argument("--height", type=int, default=1024)
    ap.add_argument("--no-free", action="store_true")
    ap.add_argument("--upscale4x", action="store_true",
                    help="Real-ESRGAN x4 hinter der Generierung (2048x1024 -> 8192x4096)")
    ap.add_argument("--timeout", type=int, default=600)
    args = ap.parse_args()

    prompt = args.prompt
    if args.prompt_file:
        with open(args.prompt_file) as f:
            prompt = f.read().strip()
    if not prompt:
        print("FEHLER: --prompt oder --prompt-file fehlt", file=sys.stderr)
        return 2

    # Schritt 1: VRAM freiräumen (Best-Effort).
    if not args.no_free:
        try:
            api(args.host, "/free", {"unload_models": True, "free_memory": True})
            print("VRAM: Modelle entladen.")
        except Exception:  # noqa: BLE001
            pass  # /free ist optional

    # Schritt 2: API-Workflow für Z-Image-Turbo.
    seed = args.seed if args.seed > 0 else int(time.time()) % 2147483647
    workflow = {"prompt": {
        "1": {"class_type": "UNETLoader", "inputs": {
            "unet_name": "z_image_turbo_bf16.safetensors",
            "weight_dtype": "default",
        }},
        "2": {"class_type": "CLIPLoader", "inputs": {
            "clip_name": "qwen_3_4b.safetensors",
            "type": "stable_diffusion",
        }},
        "3": {"class_type": "CLIPTextEncode", "inputs": {
            "text": prompt,
            "clip": ["2", 0],
        }},
        "4": {"class_type": "EmptyLatentImage", "inputs": {
            "width": args.width,
            "height": args.height,
            "batch_size": 1,
        }},
        "5": {"class_type": "KSampler", "inputs": {
            "seed": seed,
            "steps": args.steps,
            "cfg": args.cfg,
            "sampler_name": "euler",
            "scheduler": "normal",
            "denoise": 1.0,
            "model": ["1", 0],
            "positive": ["3", 0],
            "negative": ["3", 0],
            "latent_image": ["4", 0],
        }},
        "8": {"class_type": "VAELoader", "inputs": {
            "vae_name": "ae.safetensors",
        }},
        "6": {"class_type": "VAEDecode", "inputs": {
            "samples": ["5", 0],
            "vae": ["8", 0],
        }},
    }}
    # Optional: Real-ESRGAN x4 als letzter Schritt (Skybox braucht 8192x4096).
    upscale_node = "6"
    if args.upscale4x:
        workflow["prompt"]["9"] = {"class_type": "UpscaleModelLoader", "inputs": {
            "model_name": "RealESRGAN_x4plus.safetensors",
        }}
        workflow["prompt"]["10"] = {"class_type": "ImageUpscaleWithModel", "inputs": {
            "upscale_model": ["9", 0],
            "image": ["6", 0],
        }}
        upscale_node = "10"
    workflow["prompt"]["7"] = {"class_type": "SaveImage", "inputs": {
        "filename_prefix": "ragespace_zimage",
        "images": [upscale_node, 0],
    }}
    try:
        resp = api(args.host, "/prompt", workflow)
    except urllib.error.HTTPError as e:
        print("FEHLER /prompt:", e.code, e.read().decode()[:400], file=sys.stderr)
        return 1
    prompt_id = resp["prompt_id"]
    print("Generiere: prompt_id", prompt_id, "| seed", seed, "|",
          args.width, "x", args.height, "|", args.steps, "Steps | cfg", args.cfg, flush=True)

    # Schritt 3: Auf Fertigstellung polllen.
    deadline = time.time() + args.timeout
    entry = {}
    while time.time() < deadline:
        time.sleep(3)
        try:
            hist = api(args.host, "/history/" + prompt_id)
        except Exception:  # noqa: BLE001
            continue
        if prompt_id not in hist:
            continue
        entry = hist[prompt_id]
        status = entry.get("status", {})
        if status.get("status_str") == "success" or status.get("completed") is True:
            break
        if status.get("status_str") == "error":
            for msg in status.get("messages", []):
                if msg and msg[0] == "execution_error":
                    print("FEHLER:", msg[1].get("node_type"), "-",
                          msg[1].get("exception_message"), file=sys.stderr)
            return 1
    else:
        print("FEHLER: Timeout nach", args.timeout, "s", file=sys.stderr)
        return 1

    # Schritt 4: Ergebnisbild holen.
    images = []
    for out in entry.get("outputs", {}).values():
        images.extend(out.get("images", []))
    if not images:
        print("FEHLER: keine Bilder in der History", file=sys.stderr)
        return 1
    img = images[0]
    blob = fetch_image(args.host, img["filename"], img.get("subfolder", ""))
    with open(args.out, "wb") as f:
        f.write(blob)
    print("FERTIG:", args.out, "(" + str(len(blob) // 1024) + " KB, seed " +
          str(seed) + ").")
    return 0


if __name__ == "__main__":
    sys.exit(main())
