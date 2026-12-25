"""What the sounds and the music of the kits are made with.

Each piece of `sound` and `music` has an `art/make.py` that calls this. It cuts, cleans, layers and levels recordings,
makes what nobody has recorded, closes loops, writes Ogg files, and measures all of them, because nobody here can listen.

    SOUNDS=<folder with the unpacked packs> python3 kits/sound/steps/art/make.py

needs `numpy` and `soundfile`. The packs are named in each `make.py`, and their pages in `kit.toml`.
"""
import glob
import json
import os
import re
import sys
import wave

import numpy as np
import soundfile

RATE = 48000
SOURCES = os.environ.get("SOUNDS", "")
KITS = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", ".."))
TAU = 2 * np.pi


# ---- Reading -------------------------------------------------------------------------------------------------------


def find(pattern):
    """All files below SOURCES whose path fits, in the order of their names. A number in it counts as a number."""
    if not hasattr(find, "all"):
        files = glob.glob(os.path.join(SOURCES, "**", "*.*"), recursive=True)
        find.all = [f for f in files if f.lower().endswith((".wav", ".ogg", ".mp3")) and "/." not in os.path.relpath(f, SOURCES)]
        find.used = set()
    number = lambda f: [int(p) if p.isdigit() else p for p in re.split(r"(\d+)", f)]
    found = sorted((f for f in find.all if re.search(pattern, os.path.relpath(f, SOURCES))), key=number)
    if not found:
        sys.exit(f"no file fits {pattern!r}")
    return found


def load(pattern, start=0, end=None, mono=True, rate=RATE):
    """One recording, or the part between two seconds of it, as samples from -1 to 1."""
    file = pattern if os.path.isabs(pattern) else find(pattern)[0]
    own = soundfile.info(file).samplerate
    stop = None if end is None else int(end * own)
    x, own = soundfile.read(file, always_2d=True, dtype="float64", start=int(start * own), stop=stop)
    find.used.add(os.path.relpath(file, SOURCES))
    x = one(x) if mono else x[:, :2]
    return resample(x, own, rate)


def one(x):
    """One channel. Where the two would cancel each other, the louder of them."""
    if x.ndim == 1:
        return x
    middle = x.mean(1)
    if (middle**2).mean() < 0.3 * (x**2).mean():
        return x[:, np.argmax((x**2).sum(0))]
    return middle


def resample(x, old, new):
    """All of it at another rate. `old` larger than `new` with the same rate afterwards is a higher pitch."""
    if old == new:
        return x
    # Zeros keep the end from coming in at the beginning.
    pad = min(2048, len(x))
    n = fast(len(x) + 2 * pad)
    m = max(1, round(n * new / old))
    whole = np.zeros((n,) + x.shape[1:])
    whole[pad : pad + len(x)] = x
    s = np.fft.rfft(whole, axis=0)
    out = np.zeros((m // 2 + 1,) + x.shape[1:], complex)
    k = min(len(s), len(out))
    out[:k] = s[:k]
    y = np.fft.irfft(out, m, axis=0) * m / n
    a = round(pad * m / n)
    return y[a : a + max(1, round(len(x) * m / n))]


def turned(x, rate_in, rate_out):
    """The same for a loop, whose end is its beginning."""
    n, m = len(x), round(len(x) * rate_out / rate_in)
    s = np.fft.rfft(x, axis=0)
    out = np.zeros((m // 2 + 1,) + x.shape[1:], complex)
    k = min(len(s), len(out))
    out[:k] = s[:k]
    return np.fft.irfft(out, m, axis=0) * m / n


def fast(n):
    """The next length that the transform is quick with."""
    best = 1 << int(np.ceil(np.log2(max(n, 2))))
    for a in (3, 5, 9, 15):
        k = a << max(0, int(np.ceil(np.log2(n / a))))
        best = min(best, k) if k >= n else best
    return best


def pitch(x, tones):
    """Higher and shorter by so many semitones, or lower and longer."""
    return resample(x, RATE, RATE / 2 ** (tones / 12))


# ---- Cleaning ------------------------------------------------------------------------------------------------------


def answer(x, curve, rate=RATE):
    """Filter with a curve of the frequency, which may be complex. `x` is as long afterwards."""
    n = fast(len(x) + rate // 2)
    s = curve(np.fft.rfftfreq(n, 1 / rate))
    s = s if x.ndim == 1 else s[:, None]
    return np.fft.irfft(np.fft.rfft(x, n, axis=0) * s, n, axis=0)[: len(x)]


def high(x, hz, order=2, rate=RATE):
    """Only what is above. Causal, so nothing is heard before it happens."""
    return answer(x, lambda f: butter(1j * f / hz, order, True), rate)


def low(x, hz, order=2, rate=RATE):
    return answer(x, lambda f: butter(1j * f / hz, order, False), rate)


def band(x, a, b, order=2):
    return low(high(x, a, order), b, order)


def butter(s, order, above):
    out = np.ones_like(s)
    for k in range(order // 2):
        q = 2 * np.cos(np.pi * (2 * k + 1) / (2 * order))
        out = out * (s * s if above else 1) / (s * s + q * s + 1)
    if order % 2:
        out = out * (s if above else 1) / (s + 1)
    return out


def tone(x, hz, db, wide=1.0):
    """Louder or quieter around one frequency. `wide` is in octaves."""
    g = 10 ** (db / 20)
    q = 1 / (2 * np.sinh(np.log(2) / 2 * wide))
    a = np.sqrt(g)
    return answer(x, lambda f: (lambda s: (s * s + s * a / q + 1) / (s * s + s / (a * q) + 1))(1j * f / hz))


def shelf(x, hz, db):
    """Louder or quieter from here on up."""
    g = 10 ** (db / 20)
    return answer(x, lambda f: (lambda s: (g * s + 1) / (s + 1))(1j * f / hz / np.sqrt(1 / g)))


def quiet(x, seconds, strength=1.0, floor=0.06):
    """Take the hiss of the recorder away. `seconds` is a range of `x` in which only that is heard."""
    size, hop = 1024, 256
    window = np.hanning(size + 1)[:-1]
    pad = np.pad(x, (size, size + hop))
    count = (len(pad) - size) // hop
    frames = np.stack([pad[i * hop : i * hop + size] * window for i in range(count)])
    s = np.fft.rfft(frames, axis=1)
    p = np.abs(s) ** 2
    a, b = (int((t * RATE + size) / hop) for t in seconds)
    noise = p[max(0, a) : max(a + 2, b)].mean(0) * strength * 2.0
    gain = np.clip(1 - noise / (p + 1e-20), floor**2, 1) ** 0.5
    # Single holes in time and frequency would twitter.
    for axis, wide in ((0, 5), (1, 5)):
        k = np.hanning(wide + 2)[1:-1]
        k /= k.sum()
        gain = np.apply_along_axis(lambda v: np.convolve(np.pad(v, wide // 2, "edge"), k, "valid"), axis, gain)
    y = np.zeros(len(pad))
    norm = np.zeros(len(pad))
    back = np.fft.irfft(s * gain, size, axis=1) * window
    for i in range(count):
        y[i * hop : i * hop + size] += back[i]
        norm[i * hop : i * hop + size] += window**2
    return (y / np.maximum(norm, 1e-6))[size : size + len(x)]


def trim(x, start=-22, end=-50, before=0.0015, fade=0.02, longest=None):
    """From where it is heard to where it is not any more, in decibels below its loudest moment."""
    e = envelope(x, 0.001)
    top = e.max()
    loud = np.nonzero(e > top * 10 ** (start / 20))[0]
    a = max(0, loud[0] - int(before * RATE))
    rest = np.nonzero(envelope(x, 0.01) > top * 10 ** (end / 20))[0]
    b = min(len(x), rest[-1] + int(0.01 * RATE))
    if longest:
        b = min(b, a + int(longest * RATE))
    return ends(x[a:b], before, fade)


def bit(pattern, start=0, end=None, tones=0, above=40, below=None, longest=None, since=-22, till=-46):
    """A layer: a part of a recording from its first moment on, higher by `tones`, with a peak of 0 decibels."""
    x = high(load(pattern, start, end), above)
    x = low(x, below) if below else x
    x = pitch(x, tones) if tones else x
    return norm(trim(x, since, till, 0.0015, 0.03, longest))


def ends(x, first=0.001, last=0.02):
    """Neither end may click."""
    x = x.copy()
    n, m = (min(len(x) // 2, max(1, int(s * RATE))) for s in (first, last))
    rise = 0.5 - 0.5 * np.cos(np.linspace(0, np.pi, n))
    fall = np.cos(np.linspace(0, np.pi / 2, m)) ** 2
    if x.ndim == 2:
        rise, fall = rise[:, None], fall[:, None]
    x[:n] *= rise
    x[-m:] *= fall
    return x


def envelope(x, seconds, rate=RATE):
    """The loudness of the moment, over so many seconds."""
    k = max(1, int(seconds * rate))
    p = np.abs(x) if x.ndim == 1 else np.abs(x).max(1)
    c = np.cumsum(np.pad(p**2, (k // 2 + 1, k)))
    return np.sqrt(np.maximum(c[k:] - c[:-k], 0)[: len(p)] / k)


# ---- Putting together ----------------------------------------------------------------------------------------------


def db(value):
    return 10 ** (value / 20)


def mix(*parts):
    """Layers: each a sound, or one with its volume in decibels and the seconds after which it comes."""
    parts = [(p + (0, 0))[:3] if isinstance(p, tuple) else (p, 0, 0) for p in parts]
    out = np.zeros(max(len(x) + int(at * RATE) for x, _, at in parts))
    for x, volume, at in parts:
        i = int(at * RATE)
        out[i : i + len(x)] += x * db(volume)
    return out


def norm(x, peak=0.0):
    """As loud that its highest sample has so many decibels."""
    return x * db(peak) / (np.abs(x).max() + 1e-12)


def shape(x, points):
    """Volume over time: `[(0, 1), (0.1, 0)]`, straight in between."""
    t, v = zip(*points)
    return x * np.interp(np.arange(len(x)) / RATE, t, v)


def fall(x, seconds, after=0.0):
    """Dies away, to a third in so many seconds."""
    t = np.arange(len(x)) / RATE
    return x * np.exp(-np.maximum(t - after, 0) / seconds)


def squeeze(x, drive):
    """Louder and denser without higher peaks, as from a full tape."""
    return np.tanh(x * drive) / np.tanh(drive)


def limit(x, ceiling, look=0.0015, back=0.05, rate=RATE):
    """No sample above so many decibels, without a bend in the wave: the volume goes down before the peak comes."""
    top = db(ceiling)
    p = np.abs(x) if x.ndim == 1 else np.abs(x).max(1)
    need = np.minimum(1, top / np.maximum(p, 1e-9))
    if need.min() >= 1:
        return x
    k = max(1, int(look * rate))
    # The lowest of the next moments, then smooth.
    pad = np.pad(need, (0, k), constant_values=1)
    least = pad[: len(need)].copy()
    for i in range(1, k + 1):
        np.minimum(least, pad[i : i + len(need)], out=least)
    slow = np.exp(-1 / (back * rate))
    gain = np.empty_like(least)
    g = 1.0
    for i, want in enumerate(least):
        g = want if want < g else want + (g - want) * slow
        gain[i] = g
    ramp = np.ones(k) / k
    gain = np.minimum(np.convolve(np.pad(gain, (k - 1, 0), constant_values=1), ramp, "valid"), 1)
    gain = np.minimum(gain, np.minimum(1, top / np.maximum(p, 1e-9)))
    return x * (gain if x.ndim == 1 else gain[:, None])


# ---- Making what nobody has recorded -------------------------------------------------------------------------------


class Dice:
    """Chance that is the same in each run."""

    def __init__(self, seed):
        self.own = np.random.default_rng(seed)

    def noise(self, seconds):
        return self.own.standard_normal(int(seconds * RATE)) * 0.3

    def near(self, value, part=0.1):
        """About as much."""
        return value * (1 + part * self.own.uniform(-1, 1))

    def between(self, a, b):
        return self.own.uniform(a, b)


def seconds(n):
    return np.arange(int(n * RATE)) / RATE


def sweep(t, points, shape="sine"):
    """A tone whose pitch goes through these points of time and hertz."""
    when, hz = zip(*points)
    f = np.exp(np.interp(t, when, np.log(hz)))
    phase = np.cumsum(f) / RATE
    if shape == "saw":
        return 2 * (phase % 1) - 1
    return np.sin(TAU * phase)


def rings(t, partials, dice=None):
    """Something that was hit: partials of hertz, volume, and seconds in which each dies away."""
    out = np.zeros_like(t)
    for hz, volume, long in partials:
        hz, long = (dice.near(hz, 0.012), dice.near(long, 0.15)) if dice else (hz, long)
        phase = dice.between(0, TAU) if dice else 0
        out += volume * np.sin(TAU * hz * t + phase) * np.exp(-t / long)
    return out * np.minimum(1, t / 0.0004)


def moving(noise, points, wide=0.6):
    """Noise through a filter that moves through these points of time and hertz: something that flies, a gust."""
    size, hop = 1024, 128
    window = np.hanning(size + 1)[:-1]
    pad = np.pad(noise, (size, size))
    when, hz = zip(*points)
    f = np.maximum(np.fft.rfftfreq(size, 1 / RATE), 1)
    out = np.zeros(len(pad))
    for i in range(0, len(pad) - size, hop):
        middle = np.exp(np.interp((i - size / 2) / RATE, when, np.log(hz)))
        curve = np.exp(-0.5 * (np.log2(f / middle) / wide) ** 2)
        out[i : i + size] += np.fft.irfft(np.fft.rfft(pad[i : i + size] * window) * curve, size) * window
    return out[size : size + len(noise)] / 3.0


def echo(x, seconds, bright=4000, volume=-18, dice=None, first=0.012):
    """A small place around it: what comes back from there, already in the file. Only for shots, which are out of doors."""
    dice = dice or Dice(5)
    tail = dice.noise(seconds * 2.2)
    t = np.arange(len(tail)) / RATE
    tail = low(tail * np.exp(-t / seconds * 3) * np.minimum(1, t / 0.01), bright)
    n = fast(len(x) + len(tail))
    wet = np.fft.irfft(np.fft.rfft(x, n) * np.fft.rfft(tail, n), n)[: len(x) + len(tail)]
    return mix(x, (wet / (np.sqrt((tail**2).sum()) + 1e-12), volume, first))


# ---- Loudness ------------------------------------------------------------------------------------------------------


def weigh(x, rate=RATE):
    """As the ear weighs it, ITU-R BS.1770."""

    def curve(f):
        z = np.exp(-1j * TAU * np.minimum(f, 23900) / 48000)
        a = (1.53512485958697 - 2.69169618940638 * z + 1.19839281085285 * z**2) / (
            1 - 1.69065929318241 * z + 0.73248077421585 * z**2
        )
        return a * (1 - 2 * z + z**2) / (1 - 1.99004745483398 * z + 0.99007225036621 * z**2)

    return answer(x, curve, rate)


def loud(x, window=0.1, rate=RATE):
    """LUFS of the loudest moment. `None` for that of the whole. A place with one channel comes out of both sides."""
    k = weigh(x if x.ndim == 1 or x.shape[1] == 2 else x[:, 0], rate) ** 2
    k = 2 * k if k.ndim == 1 else k.sum(1)
    if window is None:
        # Without the quiet parts.
        n = int(0.4 * rate)
        if len(k) < 2 * n:
            return -0.691 + 10 * np.log10(k.mean() + 1e-14)
        c = np.cumsum(np.pad(k, (1, 0)))
        blocks = (c[n:] - c[:-n])[:: n // 4] / n
        kept = blocks[blocks > 10 ** (-7)]
        kept = kept[kept > kept.mean() / 10] if len(kept) else blocks
        return -0.691 + 10 * np.log10(kept.mean() + 1e-14)
    n = int(window * rate)
    c = np.cumsum(np.pad(k, (1, n)))
    return -0.691 + 10 * np.log10(max((c[n:] - c[:-n]).max() / n, 1e-14))


# ---- Loops ---------------------------------------------------------------------------------------------------------


def loop(x, long, over=1.5):
    """A loop of `long` seconds from a longer recording: its end goes over into what lies before its beginning."""
    n, k = int(long * RATE), int(over * RATE)
    if len(x) < n + k:
        sys.exit(f"{len(x) / RATE:.2f} s are too short for a loop of {long} s and {over} s to go over")
    y = x[k : k + n].copy()
    t = np.linspace(0, np.pi / 2, k)
    t = t if x.ndim == 1 else t[:, None]
    y[-k:] = y[-k:] * np.cos(t) + x[:k] * np.sin(t)
    return y


def seam(x, long=0.004, rate=RATE):
    """Take the step out of a loop that was cut hard: the last milliseconds go over into the mirrored beginning, so that
    the last sample leads to the first one."""
    k = max(8, int(long * rate))
    y = x.copy()
    before = 2 * x[0] - x[1 : k + 1][::-1]
    # The mirrored part leads to the first sample, but may be far from it when the beginning is loud.
    t = (np.arange(1, k + 1) / k) if x.ndim == 1 else (np.arange(1, k + 1) / k)[:, None]
    w = t * t * (3 - 2 * t)
    y[-k:] = x[-k:] * (1 - w) + before * w
    return y


def calm_seam(x, rate=RATE):
    """The same loop begun at its quietest moment, where nobody hears what a file does to its ends. Only for sounds that
    have no beginning."""
    y = np.abs(x) if x.ndim == 1 else np.abs(x).max(1)
    k = int(0.02 * rate)
    c = np.cumsum(np.concatenate([y[-k:], y, y[:k]]) ** 2)
    energy = c[2 * k :] - c[: -2 * k]
    around = np.argsort(energy[: len(y)])[: max(1, len(y) // 200)]
    slope = np.abs(np.roll(y, 1)) + y
    return np.roll(x, -around[np.argmin(slope[around])], axis=0)


def step(x):
    """How large the step over the seam is: beside those that the sound has itself, and in decibels below full."""
    y = x if x.ndim == 2 else x[:, None]
    own = np.abs(np.diff(y, axis=0)).max(1)
    over = np.abs(y[0] - y[-1]).max()
    return over / (np.percentile(own, 99.9) + 1e-9), 20 * np.log10(over + 1e-6)


# ---- Writing and measuring -----------------------------------------------------------------------------------------

MADE = []


def write(piece, name, x, quality=0.4, rate=RATE, kind="shot", top=-1.0):
    """`kits/<piece>/assets/<name>.ogg`. What comes back out of the Ogg file is measured, not what went in."""
    file = os.path.join(KITS, piece, "assets", name + ".ogg")
    os.makedirs(os.path.dirname(file), exist_ok=True)
    y = x if x.ndim == 2 else x[:, None]
    for _ in range(4):
        with soundfile.SoundFile(
            file, "w", samplerate=rate, channels=y.shape[1], format="OGG", subtype="VORBIS", compression_level=1 - quality
        ) as out:
            # All at once is too much for the library.
            for i in range(0, len(y), 4096):
                out.write(y[i : i + 4096])
        back, _ = soundfile.read(file, always_2d=True, dtype="float64")
        over = np.abs(back).max() / db(top)
        if over <= 1:
            break
        y = y / (over * 1.01)
    # The number of a stream is by chance, and a file should only change when its sound does.
    renumber(file)
    MADE.append((piece, name, kind, rate, len(y), back))
    return back


def renumber(file):
    """The same serial number and check sums in each run."""
    data = bytearray(open(file, "rb").read())
    at = 0
    while at < len(data):
        assert data[at : at + 4] == b"OggS"
        count = data[at + 26]
        size = 27 + count + sum(data[at + 27 : at + 27 + count])
        data[at + 14 : at + 18] = b"\x01\0\0\0"
        data[at + 22 : at + 26] = b"\0\0\0\0"
        data[at + 22 : at + 26] = crc(data[at : at + size]).to_bytes(4, "little")
        at += size
    open(file, "wb").write(data)


def crc(data):
    if not hasattr(crc, "table"):
        table = []
        for i in range(256):
            r = i << 24
            for _ in range(8):
                r = ((r << 1) ^ 0x04C11DB7) & 0xFFFFFFFF if r & 0x80000000 else (r << 1) & 0xFFFFFFFF
            table.append(r)
        crc.table = table
    r = 0
    for b in data:
        r = ((r << 8) & 0xFFFFFFFF) ^ crc.table[((r >> 24) ^ b) & 0xFF]
    return r


def takes(piece, name, sounds, level, peak=-3.0, quality=0.4, window=0.1):
    """Several takes of one sound, all as loud: `name-1.ogg`, `name-2.ogg` and so on. A peak above `peak` gives way, so
    that eight of them at once are still no noise."""
    sounds = sounds if isinstance(sounds, list) else [sounds]
    # One with sharp peaks cannot be as loud as the others. Then none of them is louder than that one.
    reached = [loud(at_level(x, level, peak, window), window) for x in sounds]
    level = min(reached + [level])
    for i, x in enumerate(sounds):
        write(piece, f"{name}-{i + 1}", at_level(x, level, peak, window), quality)


def at_level(x, level, peak, window=0.1, most=5.0):
    """So loud, with peaks that give way by `most` decibels and no more."""
    x = x * db(level - loud(x, window))
    over = 20 * np.log10(np.abs(x).max() + 1e-9) - peak
    if over > most:
        x = x * db(most - over)
        level -= over - most
    for _ in range(3):
        x = limit(x, peak)
        x = x * db(min(level - loud(x, window), 1.5))
    return limit(x, peak)


def start_of(x, rate, below=-20):
    """Seconds until it is heard: 20 decibels below its loudest moment."""
    e = envelope(x, 0.002, rate)
    return np.nonzero(e > e.max() * db(below))[0][0] / rate


def report(only=None, file=None):
    """A line for each file, and what is wrong. The numbers are those of the finished files."""
    groups = {}
    lines, wrong = [], []
    for piece, name, kind, rate, count, x in MADE:
        window = 0.1 if kind == "shot" else None
        own = loud(x, window, rate)
        peak = 20 * np.log10(np.abs(x).max() + 1e-9)
        first = start_of(x, rate) * 1000
        s = np.abs(np.fft.rfft(one(x))) ** 2
        f = np.fft.rfftfreq(len(x), 1 / rate)
        middle = (f * s).sum() / s.sum()
        size = os.path.getsize(os.path.join(KITS, piece, "assets", name + ".ogg"))
        line = f"{name:44} {len(x) / rate:7.2f} s {own:6.1f} LUFS {peak:6.1f} dB {first:5.1f} ms {middle:6.0f} Hz {size / 1000:7.1f} KB"
        if kind == "loop":
            times, below = step(x)
            line += f"  seam {times:4.2f} x, {below:.0f} dB"
            if times > 1 and below > -50:
                wrong.append(f"{name}: a step of {below:.0f} dB over the seam")
        lines.append(line)
        if len(x) != count:
            wrong.append(f"{name}: {len(x)} samples instead of {count}")
        if peak > -0.5:
            wrong.append(f"{name}: a peak of {peak:.1f} dB")
        if kind == "shot":
            groups.setdefault(name.rsplit("-", 1)[0], []).append(own)
            edge = np.abs(x[0]).max(), np.abs(x[-1]).max()
            if max(edge) > 0.08:
                wrong.append(f"{name}: begins or ends with a click, {edge}")
    for name, all_of_it in groups.items():
        if max(all_of_it) - min(all_of_it) > 1.5:
            wrong.append(f"{name}: takes differ by {max(all_of_it) - min(all_of_it):.1f} dB")
    text = "\n".join(lines + [f"{sum(os.path.getsize(os.path.join(KITS, p, 'assets', n + '.ogg')) for p, n, *_ in MADE) / 1e6:.2f} MB in {len(MADE)} files"])
    print(text)
    print("\n".join(["wrong:"] + wrong) if wrong else "nothing is wrong")
    if os.environ.get("USED"):
        with open(os.environ["USED"], "a") as out:
            out.write("\n".join(sorted(find.used)) + "\n")


# ---- Music ---------------------------------------------------------------------------------------------------------

SONG = 44100


def song(pattern):
    """A finished loop of music as it is, at its own rate, with its seam closed."""
    file = find(pattern)[0]
    find.used.add(os.path.relpath(file, SOURCES))
    x, rate = soundfile.read(file, always_2d=True, dtype="float64")
    assert rate == SONG, file
    return seam(x, 0.004, SONG)


def layer(piece, name, x, level, quality=0.3, peak=-1.5):
    """A file of a piece of music: so loud as a whole, and no sample more or less."""
    x = x * db(level - loud(x, None, SONG))
    x = limit(np.concatenate([x[-SONG:], x, x[:SONG]]), peak, back=0.12, rate=SONG)[SONG:-SONG]
    write(piece, "music/" + name, x, quality, SONG, "loop", peak + 0.7)


def notes(x, rate):
    """How much of each of the twelve notes is in it."""
    x = one(x)
    n = 1 << 15
    s = sum(np.abs(np.fft.rfft(x[i : i + n] * np.hanning(len(x[i : i + n])), n)) for i in range(0, max(1, len(x) - n // 2), n // 2))
    f = np.fft.rfftfreq(n, 1 / rate)
    k = (f > 80) & (f < 2500)
    out = np.bincount((np.round(12 * np.log2(f[k] / 440)) % 12).astype(int), s[k], 12)
    return (out - out.mean()) / out.std()


def sting(piece, name, pattern, song, level=-11.5, quality=0.35):
    """A short tune for this piece: as many half tones higher or lower as it takes to have the same notes."""
    x = trim(high(load(pattern), 60), -30, -46, 0.002, 0.25)
    want, own = notes(song, SONG), notes(x, RATE)
    tones = max(range(-5, 6), key=lambda k: (np.roll(own, k) * want).sum() - 0.12 * abs(k))
    x = resample(pitch(x, tones), RATE, SONG)
    x = x * db(level - loud(x, 0.1, SONG))
    write(piece, "music/" + name, limit(x, -2.0, rate=SONG), quality, SONG, "sting", -1.3)
    print(f"{name}: {tones:+d}, notes agree by {(np.roll(own, tones) * want).mean():.2f}")


def stings(piece, name, song, instrument, lost="defeated"):
    """The three that every piece has: something is found, won, lost."""
    for what, tune in (("found", "chime_positive"), ("won", "level_complete"), ("lost", lost)):
        sting(piece, f"{name}-{what}", f"Musical Effects/{instrument}_{tune}", song)


# ---- Choosing ------------------------------------------------------------------------------------------------------


def parts(pattern, gap=0.2, below=-34, least=0.05, pad=(0.02, 0.05), mono=True):
    """The single takes in a long recording: `(from, to)` in seconds of each, by the silence between them."""
    file = pattern if os.path.isabs(pattern) else find(pattern)[0]
    x = load(file, mono=mono)
    e = envelope(x, 0.01)
    on = np.nonzero(e > np.percentile(e, 99.9) * db(below))[0]
    breaks = np.nonzero(np.diff(on) > gap * RATE)[0]
    firsts = np.r_[on[0], on[breaks + 1]]
    lasts = np.r_[on[breaks], on[-1]]
    return [(max(0, a / RATE - pad[0]), b / RATE + pad[1]) for a, b in zip(firsts, lasts) if (b - a) / RATE > least]


def nature(x):
    """How long, how bright, how sudden a sound is, to compare takes."""
    e = envelope(x, 0.005)
    long = (e > e.max() * 0.1).sum() / RATE
    s = np.abs(np.fft.rfft(x, fast(len(x)))) ** 2
    f = np.linspace(0, RATE / 2, len(s))
    bright = np.exp((np.log(f[1:] + 20) * s[1:]).sum() / s[1:].sum())
    crest = np.abs(x).max() / np.sqrt((x**2).mean() + 1e-12)
    return np.array([np.log(long), np.log(bright), np.log(crest)])


def alike(sounds, count):
    """Those that are nearest to the middle of all, so that no take stands out."""
    if len(sounds) <= count:
        return sounds
    a = np.array([nature(x) for x in sounds])
    a = (a - np.median(a, 0)) / (a.std(0) + 1e-6)
    best = sorted(np.argsort((a**2).sum(1))[:count])
    return [sounds[i] for i in best]
