"""Exercise the CLI with two committed trees and no dependency on the checkout."""
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

CHECK = Path(__file__).resolve().with_name("check.py")
SRC = "os/crates/voice/src/"
UNIT = "os/deploy/product/lamp-voice.service"
PAGE = "os/docs/switches.md"


class Check(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.git("init", "-q")
        self.commit({PAGE: "# switches\n", SRC + "main.rs": 'const OLD: &str = "LAMP_OLD";'})

    def git(self, *args):
        subprocess.run(["git", *args], cwd=self.root, check=True)

    def commit(self, files):
        for name, text in files.items():
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)
            self.git("add", name)
        self.git("-c", "user.email=test@example.org", "-c", "user.name=Test",
                 "commit", "-qm", "fixture", "--no-gpg-sign")

    def compare(self, files, *rejected):
        self.commit(files)
        result = subprocess.run([sys.executable, "-I", "-B", str(CHECK), "HEAD^", "HEAD"],
                                cwd=self.root, text=True, capture_output=True)
        self.assertEqual(result.returncode, int(bool(rejected)), result.stderr + result.stdout)
        self.assertEqual([s.split("new switch ")[1].split(".")[0]
                          for s in result.stdout.splitlines() if "new switch " in s],
                         sorted(rejected))

    def test_no_exchange_or_unregistered_constant(self):
        self.compare({SRC + "main.rs": 'pub const ENVIRONMENT: &str = "LAMP_NEW";',
                      SRC + "nested/get.rs": 'fn enabled() -> bool { on(crate::ENVIRONMENT) }'},
                     "LAMP_NEW")

    def test_indirect_and_direct(self):
        self.compare({SRC + "more.rs": '''
let a = std::env::var("LAMP_A").as_deref() == Ok("off");
let b = env::var_os("LAMP_B").is_some();
let c = flag("LAMP_C");
let d = var("LAMP_D_PATH")
    .is_ok();
const E: &str = "LAMP_E";
let e = get(E).as_deref() == Some("on");
''', PAGE: "| LAMP_E | x | x | x | x | x | x | x | setting |\n"},
                     "LAMP_A", "LAMP_B", "LAMP_C", "LAMP_D_PATH", "LAMP_E")

    def test_rename_only_and_genuine_additions(self):
        self.compare({SRC + "main.rs": 'let a = flag("PAI_OLD");'})
        self.compare({SRC + "main.rs": 'flag("PAI_OLD"); flag("PAI_NEW"); flag("LAMP_OTHER");'},
                     "PAI_NEW", "LAMP_OTHER")

    def test_updater_names_are_not_migrated(self):
        self.commit({SRC + "main.rs": 'flag("LAMP_UPDATE_AUTO"); flag("LAMP_UPDATE_AUTO_SAY");'})
        self.compare({SRC + "main.rs": 'flag("PAI_UPDATE_AUTO"); flag("PAI_UPDATE_AUTO_SAY");'},
                     "PAI_UPDATE_AUTO")

    def test_both_installed_prefixes(self):
        self.compare({SRC + "more.rs": 'let a = flag("PAI_ONE");',
                      SRC + "run.sh": 'test "$PAI_TWO" = on',
                      "os/deploy/product/pai-voice.service": "Environment=PAI_THREE=off LAMP_FOUR=true"},
                     "PAI_ONE", "PAI_TWO", "PAI_THREE", "LAMP_FOUR")

    def test_renamed_setting_is_a_value_until_read_as_a_switch(self):
        self.compare({PAGE: "| PAI_REGION | country | x | x | x | x | x | x | setting |\n",
                      SRC + "more.rs": 'let region = var("PAI_REGION");'})
        self.compare({SRC + "more.rs": 'let region = on("PAI_REGION");'}, "PAI_REGION")

    def test_shell(self):
        self.compare({SRC + "launch.sh": 'if [ "$LAMP_MODE" = on ]; then run "$LAMP_LOG_DIR"; fi'},
                     "LAMP_MODE")

    def test_units(self):
        self.compare({UNIT: '''Environment=LAMP_OLD=on
Environment="LAMP_ONE=off" LAMP_TWO=true
Environment=LAMP_PHONON_THREADS=1
Environment=LAMP_THREE=0
Environment=LAMP_SYSTEM=/etc/lamp
'''}, "LAMP_ONE", "LAMP_TWO", "LAMP_THREE")

    def test_values_and_test_only_keys(self):
        self.compare({SRC + "main.rs": '''
let dir = var("LAMP_DATA_DIR").map(PathBuf::from);
let port = var("LAMP_WEB_PORT").unwrap().parse::<u16>();
let size = var("LAMP_FRAME_SIZE");
let mind = var("LAMP_MIND");
let pairs = [("LAMP_STATE_DIR", dir), ("LAMP_OLD", "on")];
#[cfg(test)]
mod tests {
    let ignored = on("LAMP_INTERNAL");
}
let region = var("LAMP_REGION");
// var("LAMP_EXAMPLE")
''', PAGE: "| LAMP_REGION | country code | x | x | x | x | x | x | setting |\n",
                      SRC + "tests.rs": 'on("LAMP_TESTS")',
                      SRC + "tests/foo.rs": 'on("LAMP_FOO")',
                      "os/crates/voice/tests/it.rs": 'on("LAMP_IT")'})

    def test_number_defaults_are_values(self):
        self.compare({SRC + "main.rs": """
let port = var("LAMP_HTTP_PORT").unwrap_or_else(|_| "0".into()).parse::<u16>();
let size = var("LAMP_POOL_SIZE").unwrap_or("1").parse::<usize>();
let flag = var("LAMP_MASK_SIZE").as_deref() == Ok("1");
"""}, "LAMP_MASK_SIZE")

    def test_helper_around_setting_constant(self):
        self.compare({SRC + "region.rs": """
const K: &str = "LAMP_REGION";
fn f() -> bool { on(K) }
const PORT: &str = "LAMP_HTTP_PORT";
fn g() -> bool { enabled(
    crate::region::PORT
) }
""", PAGE: "| LAMP_REGION | country code | x | x | x | x | x | x | setting |\n"},
                     "LAMP_REGION", "LAMP_HTTP_PORT")

    def test_setting_becomes_switch(self):
        self.commit({SRC + "main.rs": 'let dir = var("LAMP_DATA_DIR").map(PathBuf::from);'})
        self.compare({SRC + "main.rs": 'let x = var("LAMP_DATA_DIR").as_deref() == Ok("on");'},
                     "LAMP_DATA_DIR")

    def test_unit_turns_setting_into_switch(self):
        self.commit({UNIT: "Environment=LAMP_CACHE_PATH=/cache"})
        self.compare({UNIT: "Environment=LAMP_CACHE_PATH=false"}, "LAMP_CACHE_PATH")

    def test_reintroduction(self):
        self.compare({SRC + "main.rs": "// removed"})
        self.compare({UNIT: "Environment=LAMP_OLD=yes"}, "LAMP_OLD")


if __name__ == "__main__":
    unittest.main()
