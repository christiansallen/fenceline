# The fanfare when a game ends: four bells rising through a major chord and ringing on
# together, written as a small mono WAV the app bundles.
# Run: python3 scripts/win-sound.py app/assets/sounds/win.wav
import math
import struct
import sys
import wave

RATE = 22050
LENGTH = 1.9  # seconds
# C5, E5, G5, C6, each struck a little after the one before.
NOTES = [(523.25, 0.0), (659.25, 0.11), (783.99, 0.22), (1046.5, 0.33)]


def bell(freq, t):
    # A bell's hum, its strike tone a little above an octave, and a shimmer that fades fast.
    hum = math.sin(2 * math.pi * freq * t) * math.exp(-t / 0.9)
    strike = 0.45 * math.sin(2 * math.pi * freq * 2.01 * t) * math.exp(-t / 0.35)
    shimmer = 0.2 * math.sin(2 * math.pi * freq * 2.76 * t) * math.exp(-t / 0.12)
    attack = min(1.0, t / 0.004)
    return attack * (hum + strike + shimmer)


samples = []
for i in range(int(RATE * LENGTH)):
    t = i / RATE
    total = sum(bell(freq, t - start) for freq, start in NOTES if t >= start)
    # Fade the tail so it never clicks off.
    tail = min(1.0, (LENGTH - t) / 0.3)
    samples.append(total * tail)

peak = max(abs(s) for s in samples)
with wave.open(sys.argv[1], "wb") as out:
    out.setnchannels(1)
    out.setsampwidth(2)
    out.setframerate(RATE)
    out.writeframes(b"".join(struct.pack("<h", int(32767 * 0.8 * s / peak)) for s in samples))
