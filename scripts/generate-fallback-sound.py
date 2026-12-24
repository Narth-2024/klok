#!/usr/bin/env python3
"""Generate the embedded Klok fallback/timer chime.

The result is a self-contained, royalty-free stereo WAV: a soft D-major
mallet/bell arpeggio with a short synthetic room tail. It loops cleanly
because the file starts and ends at silence.

Usage:
    python3 scripts/generate-fallback-sound.py \
        crates/infrastructure/assets/fallback-alarm.wav
"""

from __future__ import annotations

import math
import wave
from pathlib import Path

SAMPLE_RATE = 44_100
DURATION_SECONDS = 2.6
PEAK_TARGET = 0.88

# (start_seconds, frequency_hz, amplitude, pan, decay_seconds)
NOTES = [
    (0.00, 587.33, 0.62, -0.20, 0.42),  # D5
    (0.18, 880.00, 0.52, 0.16, 0.40),   # A5
    (0.36, 1174.66, 0.56, 0.00, 0.50),  # D6
    (0.54, 1479.98, 0.20, 0.28, 0.34),  # F#6 (soft sparkle)
    (0.36, 293.66, 0.20, 0.00, 0.62),   # D4 (warm body)
]

# (frequency_ratio, amplitude, decay_scale) for a soft bell/mallet timbre.
PARTIALS = [
    (1.000, 1.00, 1.00),
    (1.003, 0.35, 0.95),  # gentle chorus/detune
    (2.000, 0.20, 0.55),
    (2.760, 0.065, 0.36),  # inharmonic bell colour, kept subtle
    (4.000, 0.030, 0.22),
]


def pan_gains(pan: float) -> tuple[float, float]:
    angle = (pan + 1.0) * math.pi / 4.0
    return math.cos(angle), math.sin(angle)


def add_note(
    left: list[float],
    right: list[float],
    start_s: float,
    freq: float,
    amp: float,
    pan: float,
    decay: float,
) -> None:
    start = int(start_s * SAMPLE_RATE)
    end = min(len(left), start + int(decay * 7.0 * SAMPLE_RATE))
    if start >= end:
        return
    attack_samples = max(1, int(0.007 * SAMPLE_RATE))
    left_gain, right_gain = pan_gains(pan)

    for ratio, partial_amp, decay_scale in PARTIALS:
        partial_freq = freq * ratio
        tau = decay * decay_scale
        # A tiny inter-channel detune widens the chime without harshness.
        left_freq = partial_freq * 0.9996
        right_freq = partial_freq * 1.0004
        left_omega = 2.0 * math.pi * left_freq / SAMPLE_RATE
        right_omega = 2.0 * math.pi * right_freq / SAMPLE_RATE
        partial_gain = amp * partial_amp

        for offset in range(end - start):
            attack = (
                0.5 - 0.5 * math.cos(math.pi * offset / attack_samples)
                if offset < attack_samples
                else 1.0
            )
            t = offset / SAMPLE_RATE
            envelope = attack * math.exp(-t / tau) * partial_gain
            index = start + offset
            left[index] += left_gain * envelope * math.sin(left_omega * offset)
            right[index] += right_gain * envelope * math.sin(right_omega * offset)


def add_reverb(
    dry: list[float],
    delays_samples: list[int],
    feedback: float = 0.68,
    damping: float = 0.35,
    wet_mix: float = 0.20,
) -> None:
    n = len(dry)
    wet = [0.0] * n
    for delay in delays_samples:
        buffer = [0.0] * delay
        index = 0
        lowpassed = 0.0
        for i in range(n):
            delayed = buffer[index]
            lowpassed = delayed * (1.0 - damping) + lowpassed * damping
            buffer[index] = dry[i] + lowpassed * feedback
            wet[i] += delayed
            index += 1
            if index == delay:
                index = 0
    scale = wet_mix / len(delays_samples)
    for i in range(n):
        dry[i] += wet[i] * scale


def render() -> tuple[list[float], list[float]]:
    frames = int(DURATION_SECONDS * SAMPLE_RATE)
    left = [0.0] * frames
    right = [0.0] * frames
    for start_s, freq, amp, pan, decay in NOTES:
        add_note(left, right, start_s, freq, amp, pan, decay)

    # Short stereo room tail. Prime-ish delays avoid metallic ringing.
    add_reverb(left, [1553, 1987, 2341, 2777])
    add_reverb(right, [1601, 2039, 2393, 2833])

    # Guarantee a click-free loop: fade the final 350 ms into silence.
    fade_frames = int(0.35 * SAMPLE_RATE)
    for i in range(max(0, frames - fade_frames), frames):
        fade = (frames - i) / fade_frames
        left[i] *= fade
        right[i] *= fade

    peak = max(max(abs(v) for v in left), max(abs(v) for v in right), 1e-9)
    scale = PEAK_TARGET / peak
    for i in range(frames):
        left[i] *= scale
        right[i] *= scale
    return left, right


def write_wav(path: Path, left: list[float], right: list[float]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with wave.open(str(path), "wb") as output:
        output.setnchannels(2)
        output.setsampwidth(2)
        output.setframerate(SAMPLE_RATE)
        frames = bytearray()
        for l_value, r_value in zip(left, right, strict=True):
            l_int = max(-32768, min(32767, round(l_value * 32767.0)))
            r_int = max(-32768, min(32767, round(r_value * 32767.0)))
            frames += int(l_int).to_bytes(2, "little", signed=True)
            frames += int(r_int).to_bytes(2, "little", signed=True)
        output.writeframes(frames)


def main() -> None:
    import sys

    target = Path(sys.argv[1] if len(sys.argv) > 1 else "crates/infrastructure/assets/fallback-alarm.wav")
    left, right = render()
    write_wav(target, left, right)
    rms = math.sqrt(sum(v * v for v in left) / len(left))
    print(
        f"Wrote {target} ({len(left) / SAMPLE_RATE:.2f}s, {SAMPLE_RATE} Hz stereo, "
        f"peak={PEAK_TARGET:.2f}, left_rms={rms:.3f})"
    )


if __name__ == "__main__":
    main()
