"""STRILA local text-to-speech server.

OpenAI-compatible endpoint (POST /v1/audio/speech, WAV 16-bit) over a local model:
  omnivoice  k2-fsa OmniVoice: 600+ languages, voice cloning (Apache 2.0)
  piper      Piper uk_UA voices: fast on a CPU

Voices: preset names, plus any `<name>.wav` (5-15 s of clean speech) with an optional
`<name>.txt` transcript placed in the voices folder (OmniVoice clones them).
"""

import argparse
import io
import json
import os
import threading
import urllib.request
import wave

import numpy as np
import soundfile as sf
import uvicorn
from fastapi import FastAPI, Request
from fastapi.responses import JSONResponse, Response

ap = argparse.ArgumentParser()
ap.add_argument("--engine", default="omnivoice")
ap.add_argument("--port", type=int, default=18765)
ap.add_argument("--data", default=".")
args = ap.parse_args()

VOICES_DIR = os.path.join(args.data, "voices")
MODELS_DIR = os.path.join(args.data, "models")
os.makedirs(VOICES_DIR, exist_ok=True)
os.makedirs(MODELS_DIR, exist_ok=True)

state = {"ready": False, "error": "", "device": ""}
lock = threading.Lock()
engine = None

# sample text for a preset's reference clip (OmniVoice keeps a preset's voice the same by cloning it)
SAMPLE = "Добрий день! Це зразок мого голосу. Я читатиму текст спокійно, чітко й природно."


class OmniEngine:
    # preset voice -> voice-design attributes
    PRESETS = {
        "Olena": "female, middle-aged, moderate pitch",
        "Iryna": "female, young adult, high pitch",
        "Andrii": "male, middle-aged, low pitch",
        "Taras": "male, young adult, moderate pitch",
    }
    RATE = 24000

    def __init__(self):
        import torch
        from omnivoice import OmniVoice

        if torch.cuda.is_available():
            dev, dtype = "cuda:0", torch.float16
        elif getattr(torch.backends, "mps", None) and torch.backends.mps.is_available():
            dev, dtype = "mps", torch.float32
        else:
            dev, dtype = "cpu", torch.float32
        state["device"] = dev
        self.model = OmniVoice.from_pretrained("k2-fsa/OmniVoice", device_map=dev, dtype=dtype)

    def voices(self):
        own = sorted(f[:-4] for f in os.listdir(VOICES_DIR) if f.lower().endswith(".wav"))
        return list(dict.fromkeys(list(self.PRESETS) + own))

    def _ref(self, voice):
        wav = os.path.join(VOICES_DIR, voice + ".wav")
        if not os.path.isfile(wav) and voice in self.PRESETS:
            # first use of a preset: design the voice once and keep it as a reference
            audio = self.model.generate(text=SAMPLE, instruct=self.PRESETS[voice])
            sf.write(wav, np.asarray(audio[0], dtype=np.float32), self.RATE, subtype="PCM_16")
            with open(os.path.join(VOICES_DIR, voice + ".txt"), "w", encoding="utf-8") as f:
                f.write(SAMPLE)
        if not os.path.isfile(wav):
            return None, None
        txt = os.path.join(VOICES_DIR, voice + ".txt")
        text = open(txt, encoding="utf-8").read().strip() if os.path.isfile(txt) else None
        return wav, text

    def synth(self, text, voice, speed):
        voice = voice or "Olena"
        wav, ref_text = self._ref(voice)
        kw = {"speed": speed} if speed and abs(speed - 1.0) > 0.01 else {}
        if wav:
            kw["ref_audio"] = wav
            if ref_text:
                kw["ref_text"] = ref_text
        audio = self.model.generate(text=text, **kw)
        return np.asarray(audio[0], dtype=np.float32), self.RATE


class PiperEngine:
    BASE = "https://huggingface.co/rhasspy/piper-voices/resolve/main/uk/uk_UA/ukrainian_tts/medium/"
    NAME = "uk_UA-ukrainian_tts-medium"

    def __init__(self):
        try:
            from piper_tts import PiperVoice
        except ImportError:
            from piper import PiperVoice

        onnx = os.path.join(MODELS_DIR, self.NAME + ".onnx")
        for ext in (".onnx", ".onnx.json"):
            path = os.path.join(MODELS_DIR, self.NAME + ext)
            if not os.path.isfile(path):
                urllib.request.urlretrieve(self.BASE + self.NAME + ext, path + ".part")
                os.replace(path + ".part", path)
        with open(onnx + ".json", encoding="utf-8") as f:
            self.speakers = json.load(f).get("speaker_id_map", {}) or {}
        self.voice = PiperVoice.load(onnx)
        state["device"] = "cpu"

    def voices(self):
        return list(self.speakers) or ["default"]

    def synth(self, text, voice, speed):
        try:
            from piper_tts import SynthesisConfig
        except ImportError:
            from piper import SynthesisConfig

        sid = self.speakers.get(voice) if voice else None
        cfg = SynthesisConfig(speaker_id=sid, length_scale=1.0 / speed if speed else 1.0)
        buf = io.BytesIO()
        with wave.open(buf, "wb") as wf:
            self.voice.synthesize_wav(text, wf, syn_config=cfg)
        data, rate = sf.read(io.BytesIO(buf.getvalue()), dtype="float32")
        return data, rate


def load():
    global engine
    try:
        engine = OmniEngine() if args.engine == "omnivoice" else PiperEngine()
        state["ready"] = True
    except Exception as e:  # noqa: BLE001 - reported to the app
        state["error"] = f"{type(e).__name__}: {e}"


threading.Thread(target=load, daemon=True).start()
app = FastAPI()


@app.get("/health")
def health():
    return {"engine": args.engine, **state}


@app.get("/v1/models")
def models():
    return {"object": "list", "data": [{"id": args.engine, "object": "model"}]}


@app.get("/v1/voices")
def voices():
    return {"voices": engine.voices() if engine else []}


@app.post("/v1/audio/speech")
async def speech(req: Request):
    body = await req.json()
    text = (body.get("input") or "").strip()
    if not text:
        return JSONResponse({"error": "empty input"}, status_code=400)
    if not state["ready"]:
        return JSONResponse({"error": state["error"] or "model is loading"}, status_code=503)
    with lock:
        audio, rate = engine.synth(text, body.get("voice") or "", float(body.get("speed") or 1.0))
    out = io.BytesIO()
    sf.write(out, np.clip(audio, -1.0, 1.0), rate, format="WAV", subtype="PCM_16")
    return Response(out.getvalue(), media_type="audio/wav")


if __name__ == "__main__":
    uvicorn.run(app, host="127.0.0.1", port=args.port, log_level="warning")
