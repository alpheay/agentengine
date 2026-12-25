# Makes assets/sounds/flight: `python3 sounds.py`, in this folder, with numpy and soundfile. Everything is computed, and
# every part of a loop goes a whole number of times into it, so that nobody hears where it begins again.
import numpy as np
import soundfile

RATE = 32000


def noise(seconds, shape, seed):
    """Noise whose loudness at each frequency is `shape`."""
    n = int(RATE * seconds)
    hertz = np.fft.rfftfreq(n, 1 / RATE)
    random = np.random.default_rng(seed)
    wave = np.fft.irfft(shape(hertz) * np.exp(2j * np.pi * random.random(len(hertz))), n)
    return wave / np.sqrt(np.mean(wave**2))


def bump(hertz, middle, width):
    """One octave has a width of 1."""
    return np.exp(-((np.log2(np.maximum(hertz, 1) / middle) / width) ** 2)) / np.sqrt(np.maximum(hertz, 20))


def tone(seconds, hertz, sway=0.0, turns=1, phase=0.0):
    t = np.arange(int(RATE * seconds)) / RATE
    hertz = round(hertz * seconds) / seconds
    return np.sin(2 * np.pi * hertz * t + sway * np.sin(2 * np.pi * turns * t / seconds) + phase)


def write(name, wave, loud):
    wave = np.tanh(wave / np.sqrt(np.mean(wave**2)) * 0.45) * loud
    soundfile.write(f"../assets/sounds/flight/{name}.ogg", wave, RATE, format="OGG", subtype="VORBIS", compression_level=0.6)


# A jet: a deep roar, air that hisses, and a turbine that sings quietly.
long = 3.0
roar = noise(long, lambda f: bump(f, 95, 1.1) + 0.55 * bump(f, 420, 1.2) + 0.4 * bump(f, 2300, 1.0), 1)
slow = 1 + 0.12 * noise(long, lambda f: (f > 0) * (f < 7.0), 2)
sing = sum(tone(long, f, 1.5, k, k) * a for k, (f, a) in enumerate([(311, 1), (466, 0.6), (934, 0.45), (1397, 0.2)], 1))
write("jet", roar * slow + 0.11 * sing, 0.8)

# A drone: four rotors that are not quite as fast as each other, with the blades as overtones.
long = 2.0
whole = np.zeros(int(RATE * long))
for rotor, hertz in enumerate([88, 91.5, 94, 97.5]):
    for k in range(1, 34):
        loud = (1.5 if k % 2 == 0 else 1) / k**0.85 * np.exp(-k / 16)
        whole += loud * tone(long, hertz * k, 0.25 * k**0.5, 1 + rotor, 2.4 * k * (rotor + 1) + k * k)
air = noise(long, lambda f: bump(f, 1500, 1.0), 3)
write("drone", whole / np.sqrt(np.mean(whole**2)) + 0.28 * air, 0.7)
