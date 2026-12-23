#!/usr/bin/env python3
"""Makes the notification sounds in assets/sounds from plain waves. No recordings are used."""
import math
import pathlib
import random
import struct
import wave

RATE = 44100
OUT = pathlib.Path(__file__).resolve().parent.parent / "assets" / "sounds"


def tone(length, sound):
    return [sound(i / RATE) for i in range(int(RATE * length))]


def mix(*parts):
    """Adds sounds that start at different times: (start in seconds, samples)."""
    out = [0.0] * max(int(at * RATE) + len(s) for at, s in parts)
    for at, samples in parts:
        for i, v in enumerate(samples):
            out[int(at * RATE) + i] += v
    return out


def bell(freq, length, loud=1.0):
    """A small bell: overtones that are a little off and fade sooner than the base tone."""
    overtones = [(1.0, 1.0, 5.0), (2.01, 0.45, 8.0), (3.98, 0.18, 13.0), (5.4, 0.08, 20.0)]
    return tone(length, lambda t: loud * sum(a * math.sin(2 * math.pi * freq * m * t) * math.exp(-d * t) for m, a, d in overtones))


def knock(freq, loud):
    """Wood: a short low tone that falls, with a bit of noise at the start."""
    noise = random.Random(int(freq))
    return tone(0.16, lambda t: loud * (math.sin(2 * math.pi * (freq * t - 260 * t * t)) * math.exp(-34 * t) + 0.25 * noise.uniform(-1, 1) * math.exp(-220 * t)))


def ember(freq, length):
    """Warm and soft: two tones close to each other that swell and fade."""
    def shape(t):
        return min(t / 0.05, 1.0) * math.exp(-4.2 * t)
    return tone(length, lambda t: shape(t) * (math.sin(2 * math.pi * freq * t) + 0.6 * math.sin(2 * math.pi * freq * 1.004 * t) + 0.25 * math.sin(4 * math.pi * freq * t)))


def hop():
    """A jump in an old game: a soft square wave that rises."""
    def at(t):
        phase = 2 * math.pi * (330 * t + 1500 * t * t)
        return (math.sin(phase) + math.sin(3 * phase) / 3 + math.sin(5 * phase) / 9) * math.exp(-9 * t)
    return tone(0.24, at)


SOUNDS = {
    "star": mix((0, bell(1046.5, 0.9, 0.8)), (0.11, bell(1568.0, 1.1)), (0.22, bell(2093.0, 1.2, 0.6))),
    "knock": mix((0, knock(235, 1.0)), (0.17, knock(262, 0.85))),
    "ember": mix((0, ember(293.7, 1.1)), (0.16, ember(440.0, 1.1))),
    "hop": mix((0, hop()), (0.15, [0.8 * v for v in hop()])),
}

OUT.mkdir(parents=True, exist_ok=True)
for name, samples in SOUNDS.items():
    peak = max(abs(v) for v in samples)
    # A hundredth of a second at the end goes to zero, or there would be a click.
    fade = int(RATE * 0.01)
    samples = [0.7 * v / peak * min(1.0, (len(samples) - i) / fade) for i, v in enumerate(samples)]
    with wave.open(str(OUT / f"{name}.wav"), "wb") as f:
        f.setnchannels(1)
        f.setsampwidth(2)
        f.setframerate(RATE)
        f.writeframes(b"".join(struct.pack("<h", int(v * 32767)) for v in samples))
    print(f"{name}.wav  {len(samples) / RATE:.2f} s")
