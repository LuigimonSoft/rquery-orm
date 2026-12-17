"""Compare the published macro with the checked-in pre-SQLite baseline."""
import difflib
import hashlib
import io
import subprocess
import tarfile
import urllib.request

VERSION = "1.0.0"
CHECKSUM = "35fa352f2bebc092e6d0ba10acb560d442ac30c53101b64f65308000e4758310"
BASE = "120162dd86276557a0af65d5577dda58d33c55d1"

url = f"https://static.crates.io/crates/rquery-orm-macros/rquery-orm-macros-{VERSION}.crate"
with urllib.request.urlopen(url, timeout=60) as response:
    archive = response.read()
if hashlib.sha256(archive).hexdigest() != CHECKSUM:
    raise RuntimeError("Published macro archive checksum mismatch")
with tarfile.open(fileobj=io.BytesIO(archive), mode="r:gz") as package:
    member = package.extractfile(f"rquery-orm-macros-{VERSION}/src/lib.rs")
    if member is None:
        raise RuntimeError("Published macro source missing")
    published = member.read().decode("utf-8")
baseline = subprocess.check_output(
    ["git", "show", f"{BASE}:rquery-orm-macros/src/lib.rs"], text=True
)
diff = "".join(difflib.unified_diff(
    published.splitlines(keepends=True), baseline.splitlines(keepends=True),
    fromfile="crates.io 1.0.0", tofile="checked-in baseline"
))
if diff:
    print(diff)
    raise RuntimeError("Published macro source differs from the reviewed baseline")
print("Published macro source and checked-in baseline are identical.")
