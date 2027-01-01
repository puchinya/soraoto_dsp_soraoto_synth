#!/usr/bin/env python3
"""The noise audit finds what was put into a sound, at the right time, and nothing in a clean one: `python3 tools/test_analyze_samples.py`."""
import io
import json
import math
import struct
import tempfile
import wave
from contextlib import redirect_stdout
from pathlib import Path

from analyze_samples import analyze_file

RATE = 48000


def listen(change, struck=False):
    """A held note of 220 Hz from 0.2 s to 1.8 s, changed sample by sample."""
    x = []
    for i in range(int(2.6 * RATE)):
        t = i / RATE
        shape = min(1.0, max(0.0, (t - 0.2) / 0.05)) * min(1.0, max(0.0, (1.85 - t) / 0.05))
        x.append(change(i, t, 0.2 * shape * (math.sin(math.tau * 220 * t) + 0.3 * math.sin(math.tau * 440 * t))))
    with tempfile.TemporaryDirectory() as folder:
        path = Path(folder) / "a.wav"
        with wave.open(str(path), "wb") as w:
            w.setnchannels(2), w.setsampwidth(2), w.setframerate(RATE)
            w.writeframes(b"".join(struct.pack("<hh", *[round(32767 * max(-1.0, min(1.0, v)))] * 2) for v in x))
        path.with_suffix(".json").write_text(json.dumps({"struck": struck, "notes": [[0.2, 1.6, 57]]}))
        text = io.StringIO()
        with redirect_stdout(text):
            good = analyze_file(str(path), strict=True)
    return good, text.getvalue()


good, text = listen(lambda i, t, v: v)
assert good and "OK" in text, text
good, text = listen(lambda i, t, v: v + (0.05 if i == RATE else 0.0))
assert not good and "STEP " in text and " 1.000 s" in text and "+800 ms from the start of note 57" in text and "STEP: single click" in text and "worst in the note" in text, text
good, text = listen(lambda i, t, v: 1.0 if 0.5 <= t < 0.501 else v)
assert not good and "CLIP " in text and " 0.495 s" in text, text
good, text = listen(lambda i, t, v: v + (0.1 * math.sin(math.tau * 14000 * t) if 1.2 <= t < 1.3 else 0.0))
assert not good and "HI10K " in text and "  1.2" in text and "HI10K: burst" in text, text
good, text = listen(lambda i, t, v: v + 0.1 * v / 0.26 * math.sin(math.tau * 6000 * t))
assert not good and "goes on" in text, text
good, text = listen(lambda i, t, v: v + (0.1 if i == int(1.8 * RATE) + 48 else 0.0))
assert not good and "worst at the release" in text, text
print("PASS the noise audit finds a click, clipping and a whistle where they are")
