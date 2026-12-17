# Python setup

The PhysicalAI SDK needs Python 3.10 or newer. `python3 --version` older, as on a stock Mac? Pick one way; each ends
with the same two lines in your project folder, then go back to [step 2](../README.md#1-set-up).

<details>
<summary><b>uv</b> (the start page's way: fetches its own Python)</summary>

```sh
command -v uv >/dev/null || curl -LsSf https://astral.sh/uv/install.sh | sh
. "$HOME/.local/bin/env" 2>/dev/null || true
uv venv --seed --python 3.12 .venv && . .venv/bin/activate
uv pip install physical-ai-sdk==0.1.113rc7
```

</details>

<details>
<summary><b>Miniconda</b></summary>

Mac (Apple silicon); on Linux use `Miniconda3-latest-Linux-x86_64.sh`, on an Intel Mac `...MacOSX-x86_64.sh`.

```sh
curl -fsSLO https://repo.anaconda.com/miniconda/Miniconda3-latest-MacOSX-arm64.sh
bash Miniconda3-latest-MacOSX-arm64.sh -b -p "$HOME/miniconda3"
"$HOME/miniconda3/bin/python" -m venv --clear .venv && . .venv/bin/activate
pip install physical-ai-sdk==0.1.113rc7
```

</details>

<details>
<summary><b>Homebrew</b> (Mac)</summary>

```sh
brew install python@3.12
python3.12 -m venv --clear .venv && . .venv/bin/activate
pip install physical-ai-sdk==0.1.113rc7
```

</details>

<details>
<summary><b>pyenv</b> (builds Python from source: a few minutes)</summary>

It needs a compiler: on a Mac `xcode-select --install`; on Linux your distribution's build tools, as [pyenv lists](https://github.com/pyenv/pyenv/wiki#suggested-build-environment).

```sh
curl -fsSL https://pyenv.run | bash
export PYENV_ROOT="$HOME/.pyenv" PATH="$HOME/.pyenv/bin:$PATH"
pyenv install 3.12
"$(pyenv prefix 3.12)/bin/python" -m venv --clear .venv && . .venv/bin/activate
pip install physical-ai-sdk==0.1.113rc7
```

</details>

<details>
<summary><b>python.org installer</b> (Mac or Windows)</summary>

Download Python 3.12 from [python.org/downloads](https://www.python.org/downloads/) and run the installer. Then:

```sh
python3.12 -m venv --clear .venv && . .venv/bin/activate
pip install physical-ai-sdk==0.1.113rc7
```

On Windows, `. .venv/bin/activate` doesn't work; the folder is `.venv\Scripts`. Not yet tested on a real Windows computer.

Windows PowerShell:

```powershell
py -3.12 -m venv --clear .venv
.venv\Scripts\Activate.ps1
pip install physical-ai-sdk==0.1.113rc7
```

If PowerShell says running scripts is disabled, allow it for this window only, then activate again:

```powershell
Set-ExecutionPolicy -Scope Process -ExecutionPolicy Bypass
```

Windows Command Prompt (cmd.exe):

```bat
py -3.12 -m venv --clear .venv
.venv\Scripts\activate.bat
pip install physical-ai-sdk==0.1.113rc7
```

</details>
