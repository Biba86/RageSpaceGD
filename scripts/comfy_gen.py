#!/usr/bin/env python3
"""comfy_gen.py — RageSpace-Bildzyklus über die lokale ComfyUI-API.

Ablauf (wie bestellt): VRAM freimachen -> Prompt abschicken -> auf
Fertig stellen -> Ergebnisbild an --out kopieren. Modelle lädt
ComfyUI beim nächsten Bedarf selbst nach (kein manuelles Reload nötig).

Nutzung:
  python3 scripts/comfy_gen.py --prompt "..." --out zielpfad.png
  python3 scripts/comfy_gen.py --prompt-file p.txt --out x.png --seed 7

Optionen:
  --host HOST:PORT     ComfyUI-Adresse (Default 127.0.0.1:8188)
  --seed N             0 = zufällig (Default); sonst fester Seed
  --steps N            Defaultschritte 50 (MOSS-Empfehlung >= 50)
  --guidance F         Prompt-Folge 3.0 (MOSS empfiehlt 3-6)
  --aspect W:H         Default 2:1 (Equirectangular)
  --resolution 1K|2K   Default 2K
  --no-free            VRAM-Free-Schritt überspringen
  --timeout SEK        Max Wartezeit (Default 900)

Why: Die ComfyUI-Queue läuft serverseitig; Polling über /history ist
robuster als WebSocket für Einmal-Bilder. /view liefert die Images
unabhängig vom Output-Verzeichnis-Setup.
"""
import argparse
import json
import sys
import time
import urllib.error
import urllib.request
from urllib.parse import quote

NEGATIVE = ("planet, sun, lens flare, text, watermark, horizon, ground, "
            "blurry, low quality, cartoon, illustration, painting, "
            "spacecraft, oversized stars")


def api(host: str, path: str, payload=None) -> dict:
    url = "http://" + host + path
    data = json.dumps(payload).encode() if payload is not None else None
    req = urllib.request.Request(url, data=data,
                                 headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=30) as resp:
        return json.loads(resp.read())


def fetch_image(host: str, filename: str, subfolder: str) -> bytes:
    path = ("/view?filename=" + quote(filename) + "&subfolder=" +
            quote(subfolder or "") + "&type=output")
    req = urllib.request.Request("http://" + host + path)
    with urllib.request.urlopen(req, timeout=120) as resp:
        return resp.read()


def main() -> int:
    ap = argparse.ArgumentParser(description="ComfyUI-Bildzyklus für RageSpace")
    ap.add_argument("--host", default="127.0.0.1:8188")
    ap.add_argument("--prompt", default="")
    ap.add_argument("--prompt-file", default="")
    ap.add_argument("--out", required=True)
    ap.add_argument("--seed", type=int, default=0)
    ap.add_argument("--steps", type=int, default=50)
    ap.add_argument("--guidance", type=float, default=3.0)
    ap.add_argument("--aspect", default="2:1")
    ap.add_argument("--resolution", default="2K", choices=["1K", "2K"])
    ap.add_argument("--no-free", action="store_true")
    ap.add_argument("--timeout", type=int, default=900)
    args = ap.parse_args()

    prompt = args.prompt
    if args.prompt_file:
        with open(args.prompt_file) as f:
            prompt = f.read().strip()
    if not prompt:
        print("FEHLER: --prompt oder --prompt-file fehlt", file=sys.stderr)
        return 2

    # Schritt 1: VRAM freiräumen (geladene Modelle entladen).
    if not args.no_free:
        try:
            api(args.host, "/free", {"unload_models": True, "free_memory": True})
            print("VRAM: Modelle entladen (free_memory).")
        except Exception as e:  # noqa: BLE001 — Free ist Best-Effort
            print("Warnung: /free fehlgeschlagen:", e)

    # Schritt 2: API-Workflow (MOSS; UI-Variante: docs/comfy/moss_panorama_equirect.json).
    seed = args.seed if args.seed > 0 else int(time.time()) % 2147483647
    workflow = {"prompt": {
        "2": {"class_type": "MossImageNode", "inputs": {
            "prompt": prompt,
            "model": "MOSS-Image-SFT-1.0",
            "aspect_ratio": args.aspect,
            "resolution": args.resolution,
            "negative_prompt": NEGATIVE,
            "prompt_enhance": False,
            "seed": seed,
            "guidance_scale": args.guidance,
            "steps": args.steps,
            "watermark": False,
        }},
        "3": {"class_type": "SaveImage", "inputs": {
            "filename_prefix": "ragespace_comfy_gen",
            "images": ["2", 0],
        }},
    }}
    try:
        resp = api(args.host, "/prompt", workflow)
    except urllib.error.HTTPError as e:
        print("FEHLER /prompt:", e.code, e.read().decode()[:400], file=sys.stderr)
        return 1
    prompt_id = resp["prompt_id"]
    print("Generiere: prompt_id", prompt_id, "| seed", seed, "|",
          args.aspect, args.resolution, args.steps, "Steps", flush=True)

    # Schritt 3: auf Fertigstellung polllen.
    deadline = time.time() + args.timeout
    entry = {}
    while time.time() < deadline:
        time.sleep(4)
        try:
            hist = api(args.host, "/history/" + prompt_id)
        except Exception:  # noqa: BLE001 — Eintrag noch nicht da, weiter warten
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
                    print("FEHLER im Workflow:", msg[1].get("node_type"), "-",
                          msg[1].get("exception_message"), file=sys.stderr)
            return 1
    else:
        print("FEHLER: Timeout nach", args.timeout, "s", file=sys.stderr)
        return 1

    # Schritt 4: Ergebnisbild holen und an --out legen.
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
          str(seed) + "). Modelle werden beim nächsten Bedarf automatisch nachgeladen.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
