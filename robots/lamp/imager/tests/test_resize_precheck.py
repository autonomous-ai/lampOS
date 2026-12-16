"""Exercise the V2 filesystem precheck without a device."""

from pathlib import Path
import subprocess

import pytest

ROOT = Path(__file__).resolve().parents[1]


@pytest.mark.parametrize('fsck_exit', [0, 1, 2, 4, 8, 16, 32, 128])
def test_resize_precheck_accepts_only_clean_or_corrected(fsck_exit):
    result = subprocess.run(['bash', '-c', f'''set -euo pipefail
source "{ROOT}/lib/check_ext4.sh"
e2fsck() {{ [ "$1" = -fp ] || exit 99; return {fsck_exit}; }}
prepare_ext4_for_resize fake-part
'''], capture_output=True, text=True)
    assert (result.returncode == 0) == (fsck_exit in (0, 1)), result.stderr
