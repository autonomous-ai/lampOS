# Your model drives the lamp

The model runs **on your computer**, in a program that listens to the lamp and asks it to act. Do the
[Set up](README.md#set-up-5-minutes) with its Python line, then `uv pip install scikit-learn`.

Save as `model.py`. This model learns "loud" from a few examples; put yours in its place:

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
            print("loud: nod")
            lamp.call("body/mood", {"gesture": "nod"})
        was_loud = loud
```

Run `python model.py` and make a noise. On `lm sim`, make it from a second terminal:

```sh
lm pub ears/level '{"level_db": -20, "floor_db": -60}' --latest
```

## Packages in a deployed program

`lm deploy` runs your program **on the lamp**, with Python's standard library and `lamp` only. What
you installed on your computer is not there, so `import pandas` crashes it (`lm logs NAME` says so).

- **A small, pure-Python package:** put it in the program's folder, beside `main.py`, and deploy the
  folder: `uv pip install --target myapp six`, then `lm deploy myapp`. At most 5 MiB in all.
- **pandas, numpy, scikit-learn, torch:** too big for that, and built for your computer, not the
  lamp's. Keep the program on your computer, as above.
