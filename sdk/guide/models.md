# Your model drives the lamp

The model runs **on your computer**, in a program that listens to the lamp and asks it to act. Do the
[Set up](../README.md#set-up-5-minutes) with its Python line, then `uv pip install scikit-learn`.

Save as `model.py`. This model learns "loud" from a few examples; put yours in its place. (It runs
with `python`, not `pai deploy`: [to run it on the lamp](#run-your-model-on-the-lamp).)

```python
import pai
from sklearn.linear_model import LogisticRegression

# One number in (how far the sound is above the room's floor, in dB), quiet (0) or loud (1) out.
model = LogisticRegression().fit([[0], [3], [6], [20], [30], [40]], [0, 0, 0, 1, 1, 1])

pai.connect()  # the lamp in ROBOT
was_loud = False
with pai.listen("ears/level") as messages:
    for message in messages:
        loud = bool(model.predict([[message["level_db"] - message["floor_db"]]])[0])
        if loud and not was_loud:  # once, as it gets loud
            print("loud: nod", flush=True)  # flush: seen at once in a log file too
            pai.call("body/mood", {"gesture": "nod"})
        was_loud = loud
```

Run `python model.py` and make a noise. The simulated lamp hears your computer. On `pai sim`:

```sh
pai pub ears/level '{"level_db": -20, "floor_db": -60}' --latest
```

The lamp keeps that value (`ears/level` is a *latest* topic, on a real lamp too): a program you start
afterwards gets it at once, and nods before anything new happens. Send a quiet one to clear it:
`pai pub ears/level '{"level_db": -60, "floor_db": -60}' --latest`.

## Packages in a deployed program

`pai deploy` runs your program **on the lamp**, with Python's standard library and `lamp` only. What
you installed on your computer is not there, so `import pandas` crashes it (`pai logs NAME` says so).

- **A small, pure-Python package:** put it in the program's folder, beside `main.py`, and deploy the
  folder: `uv pip install --target myapp six`, then `pai deploy myapp`. At most 5 MiB in all.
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

import pai

numbers = json.loads(Path(__file__).with_name("weights.json").read_text())

pai.connect()
was_loud = False
with pai.listen("ears/level") as messages:
    for message in messages:
        above = message["level_db"] - message["floor_db"]
        loud = numbers["weight"] * above + numbers["bias"] > 0  # what predict() does
        if loud and not was_loud:
            print("loud: nod", flush=True)
            pai.call("body/mood", {"gesture": "nod"})
        was_loud = loud
```

Then `pai deploy loud`, and `pai logs loud -f` shows its lines. (`pai stop loud` ends it.)
**What fits:** whatever you can save as JSON (or pure Python) and compute with the standard library,
within the deploy's 5 MiB: a linear or logistic model, a small decision tree, a lookup table. The lamp
has no numpy, ONNX or torch for your program, so a neural network stays on your computer, which drives
the lamp over the network as `model.py` does.
