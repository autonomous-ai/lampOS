# Your model drives the lamp

The model runs **on your computer**, in a program that listens to the lamp and asks it to act. Do the
[Set up](README.md#set-up-5-minutes) with its Python line, then `uv pip install scikit-learn`.

Save as `model.py`. This model learns "loud" from a few examples; put yours in its place. (It runs
with `python`, not `lm deploy`: [to run it on the lamp](#run-your-model-on-the-lamp).)

```python
import lamp
from sklearn.linear_model import LogisticRegression

# One number in (how far the sound is above the room's floor, in dB), quiet (0) or loud (1) out.
model = LogisticRegression().fit([[0], [3], [6], [20], [30], [40]], [0, 0, 0, 1, 1, 1])

lamp.connect()  # the lamp in LAMP
was_loud = False
with lamp.listen("ears/level") as messages:
    for message in messages:
        loud = bool(model.predict([[message["level_db"] - message["floor_db"]]])[0])
        if loud and not was_loud:  # once, as it gets loud
            print("loud: nod", flush=True)  # flush: seen at once in a log file too
            lamp.call("body/mood", {"gesture": "nod"})
        was_loud = loud
```

Run `python model.py` and make a noise. On `lm sim`, make it from a second terminal:

```sh
lm pub ears/level '{"level_db": -20, "floor_db": -60}' --latest
```

The lamp keeps that value (`ears/level` is a *latest* topic, on a real lamp too): a program you start
afterwards gets it at once, and nods before anything new happens. Send a quiet one to clear it:
`lm pub ears/level '{"level_db": -60, "floor_db": -60}' --latest`.

## Packages in a deployed program

`lm deploy` runs your program **on the lamp**, with Python's standard library and `lamp` only. What
you installed on your computer is not there, so `import pandas` crashes it (`lm logs NAME` says so).

- **A small, pure-Python package:** put it in the program's folder, beside `main.py`, and deploy the
  folder: `uv pip install --target myapp six`, then `lm deploy myapp`. At most 5 MiB in all.
- **pandas, numpy, scikit-learn, torch:** too big for that, and built for your computer, not the
  lamp's. Keep the program on your computer, as above.

## Run your model on the lamp

A small model is a few numbers. Train it on your computer, save the numbers, and let plain Python do
the sum on the lamp. Save as `export.py` and run `python export.py`:

```python
import json
from pathlib import Path

from sklearn.linear_model import LogisticRegression

model = LogisticRegression().fit([[0], [3], [6], [20], [30], [40]], [0, 0, 0, 1, 1, 1])
Path("loud").mkdir(exist_ok=True)
numbers = {"weight": float(model.coef_[0][0]), "bias": float(model.intercept_[0])}
Path("loud/weights.json").write_text(json.dumps(numbers))
```

Run `export.py` first: it makes the `loud/` folder. Then save this in it, as `loud/main.py`:

```python
import json
from pathlib import Path

import lamp

numbers = json.loads(Path(__file__).with_name("weights.json").read_text())

lamp.connect()
was_loud = False
with lamp.listen("ears/level") as messages:
    for message in messages:
        above = message["level_db"] - message["floor_db"]
        loud = numbers["weight"] * above + numbers["bias"] > 0  # what predict() does
        if loud and not was_loud:
            print("loud: nod", flush=True)
            lamp.call("body/mood", {"gesture": "nod"})
        was_loud = loud
```

Then `lm deploy loud`, and `lm logs loud -f` shows its lines. (`lm stop loud` ends it.) 
**What fits:** whatever you can save as JSON (or pure Python) and compute with the standard library,
within the deploy's 5 MiB: a linear or logistic model, a small decision tree, a lookup table. The lamp
has no numpy, ONNX or torch for your program, so a neural network stays on your computer, which drives
the lamp over the network as `model.py` does.

## Make it an app

An [app](ship.md#your-apps-folder) is installed on the lamp and runs by itself. It differs from the
program above in three ways:

- It imports `lampos.ros`, not `lamp`, and connects with `connect_app()`.
- It reads only what the lamp gives apps, and `ears/level` is not in that: this one reads
  `ears/sudden`, a clap or a knock, and takes its peak above the room's floor (`peak_db - floor_db`).
  The program's model learned from the level, a close but different number: for a model that
  matters, train it on `peak_db - floor_db` from `ears/sudden`.
- It brings its numbers in `src/`, beside its code.

Make the folder, with the model's numbers in it:

```sh
mkdir -p loud-app/src && cp loud/weights.json loud-app/src/
```

`loud-app/app.json`:

```json
{"version": "1.0.0", "title": "Loud nod", "runtime": {"name": "python3", "entry": "loud_app"},
 "grants": ["bus", "sound", "body"], "triggers": [], "min_build": 15672}
```

`loud-app/src/loud_app.py`:

```python
import json
from pathlib import Path

import lampos.ros as lamp

numbers = json.loads(Path(__file__).with_name("weights.json").read_text())


def main():
    lamp.connect_app()
    with lamp.listen("ears/sudden") as sounds:
        for sound in sounds:
            above = sound["peak_db"] - sound["floor_db"]
            if numbers["weight"] * above + numbers["bias"] > 0:
                try:
                    lamp.gesture("nod", source="skill:loud-app", priority="skill")
                    print("loud: nod", flush=True)
                except lamp.LampError as refused:  # asleep, or someone is talking with it
                    print(f"no nod: {refused}", flush=True)


if __name__ == "__main__":
    lamp.run(main)
```

### Train it on what the app hears

Those numbers came from made-up examples of the level. To learn from your own sounds as the app will
hear them, save as `train_sudden.py` and run `python train_sudden.py` (it writes the app's numbers):

```python
import json
from pathlib import Path

import lamp
from sklearn.linear_model import LogisticRegression

lamp.connect()
rows, labels = [], []
for label, kind in ((0, "soft taps"), (1, "loud claps")):
    input(f"Press Enter, then make 5 {kind}, one at a time. ")
    with lamp.listen("ears/sudden") as sounds:
        for number, sound in enumerate(sounds, 1):
            rows.append([sound["peak_db"] - sound["floor_db"]])
            labels.append(label)
            print(f"{number}: {rows[-1][0]:.0f} dB above the room")
            if number == 5:
                break
model = LogisticRegression().fit(rows, labels)
numbers = {"weight": float(model.coef_[0][0]), "bias": float(model.intercept_[0])}
Path("loud-app/src/weights.json").write_text(json.dumps(numbers))
print("saved loud-app/src/weights.json")
```

On `lm sim`, make each sound from a second terminal (`-48` for a soft one, `-20` for a loud one):
`lm pub ears/sudden '{"short": true, "peak_db": -20, "floor_db": -60}'`.

### Check, run, push

`lm app check loud-app` reads it, and `lm app pack loud-app` packs it. To run it you need the
[SDK](../sdk/python/README.md#install) too, with the `uv` that Set up installed. Run these in the
clone's folder (where `ls` shows `lampOS/`):

```sh
uv venv --python 3.12 ~/lampos-venv
uv pip install --python ~/lampos-venv/bin/python ./lampOS/sdk/python
~/lampos-venv/bin/lamp app run loud-app
```

`lamp app run loud-app` starts it here and waits: nothing happens until you type a sound it hears,
`ears/sudden {"peak_db": -20, "floor_db": -60}`. From a script, or over `ssh` with no keyboard on
it, pipe the line in:

```sh
(sleep 2; echo 'ears/sudden {"peak_db": -20, "floor_db": -60}'; sleep 5) | ~/lampos-venv/bin/lamp app run loud-app
```

It prints `loud: nod`. `lamp app push loud-app` runs it on your lamp: [can I ship it?](ship.md)
