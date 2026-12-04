set -e
cd ~
command -v uv >/dev/null || [ -x ~/.local/bin/uv ] || curl -LsSf https://astral.sh/uv/install.sh | sh
export PATH=$HOME/.local/bin:$PATH
[ -d lelamp_runtime ] || git clone -q https://github.com/humancomputerlab/lelamp_runtime.git
cd lelamp_runtime; git apply --check /tmp/lelamp-local.patch 2>/dev/null && git apply /tmp/lelamp-local.patch && echo "local patch applied"
export UV_CONCURRENT_DOWNLOADS=1
uv sync 2>&1 --quiet | tail -5
uv run python -c "import lerobot, scservo_sdk; print('lerobot ok')"
echo SETUP-DONE
