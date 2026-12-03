# The clack a wall makes when it is built: two quickly fading wooden tones under a short
# click, written as a small mono WAV the app bundles.
# Run: python3 scripts/wall-sound.py app/assets/sounds/wall.wav
import math
import random
import struct
import sys
import wave

RATE = 44100
LENGTH = 0.22  # seconds

random.seed(7)
samples = []
noise = 0.0
for i in range(int(RATE * LENGTH)):
    t = i / RATE
    # A block of wood: a low body and a brighter overtone, the overtone dying first.
    body = math.sin(2 * math.pi * 410 * t) * math.exp(-t / 0.045)
    knock = 0.55 * math.sin(2 * math.pi * 1180 * t) * math.exp(-t / 0.018)
    # The contact: a few milliseconds of softened noise.
    noise = 0.6 * noise + 0.4 * random.uniform(-1, 1)
    click = 0.5 * noise * math.exp(-t / 0.004)
    attack = min(1.0, t / 0.0015)
    samples.append(0.7 * attack * (body + knock + click))

peak = max(abs(s) for s in samples)
with wave.open(sys.argv[1], "wb") as out:
    out.setnchannels(1)
    out.setsampwidth(2)
    out.setframerate(RATE)
    out.writeframes(b"".join(struct.pack("<h", int(32767 * 0.8 * s / peak)) for s in samples))
