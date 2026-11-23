#!/bin/sh
# Build ursinectl from vendor/ursine (tag v0.48.0) inside the machine box.
# One change to the copy in the box, never to the repository: the error branch also prints the
# wire error code on its own line (`code: Invalid`), which the stock binary drops. Every other
# byte of output and the exit codes stay as shipped; `verify-patch.sh` checks that on a sample.
set -eu
cd /job/src/vendor/ursine
grep -q 'code: {:?}' src/ursinectl/src/main.rs || sed -i 's|eprintln!("error: {}", error.message);|eprintln!("code: {:?}", error.code);\n            eprintln!("error: {}", error.message);|' src/ursinectl/src/main.rs
grep -q 'code: {:?}' src/ursinectl/src/main.rs
cargo build --release -p ursinectl 2>&1 | tail -5
install -m 755 artifacts/target/release/ursinectl /usr/local/bin/ursinectl
