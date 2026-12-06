#!/usr/bin/env bash
# Regenerate src/lib.rs and device.x from data/*.yaml. For byte-stable output:
#   rustup toolchain install 1.98.0 --profile minimal --component rustfmt
#   cargo +1.98.0 install --git https://github.com/embassy-rs/chiptool --rev f93815b3481d839471cd671407dbb1884ae29c88 --locked
#   rustup run 1.98.0 ./phy6222-pac/gen.sh
# Use --check to compare against the checked-in output instead of replacing it.
set -euo pipefail
cd "$(dirname "$0")"
CHIPTOOL=${CHIPTOOL:-chiptool}
chiptool_rev=f93815b3481d839471cd671407dbb1884ae29c88
if [[ $# -gt 1 || ( $# -eq 1 && $1 != --check ) ]]; then
  echo "usage: $0 [--check]" >&2
  exit 2
fi
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

cat data/phy6222.yaml data/registers/*.yaml > "$tmp/ir.yaml"
"$CHIPTOOL" check --allow-register-overlap "$tmp/ir.yaml"
"$CHIPTOOL" gen-block -i "$tmp/ir.yaml" -o "$tmp/lib.rs"
if ! grep -qF "(generated using chiptool v0.1.0 (${chiptool_rev:0:7} " "$tmp/lib.rs"; then
  echo "expected chiptool revision $chiptool_rev; see gen.sh for install command" >&2
  exit 1
fi

rustfmt --edition 2021 "$tmp/lib.rs"
# The ROM owns the vector table and phy6222-hal is the runtime: no cortex-m-rt.
python3 - "$tmp/lib.rs" <<'PY'
import re, sys
p = sys.argv[1]
s = open(p).read()
s = re.sub(r'#\[cfg\(feature = "rt"\)\]\npub use cortex_m_rt::interrupt;\n', '', s)
open(p, 'w').write(s)
PY
# Generated code: silence lints that do not apply to it.
{ echo '#![allow(clippy::identity_op, clippy::missing_safety_doc)]'; cat "$tmp/lib.rs"; } > "$tmp/generated.rs"

# Unbound interrupts fall back to DefaultHandler.
grep -oE '^\s*- \{ name: [A-Z0-9_]+, value' data/phy6222.yaml \
  | sed -E 's/.*name: ([A-Z0-9_]+).*/PROVIDE(\1 = DefaultHandler);/' > "$tmp/device.x"

if [[ ${1:-} == --check ]]; then
  diff -u src/lib.rs "$tmp/generated.rs"
  diff -u device.x "$tmp/device.x"
else
  cp "$tmp/generated.rs" src/lib.rs
  cp "$tmp/device.x" device.x
fi
