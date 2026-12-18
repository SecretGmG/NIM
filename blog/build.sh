#!/bin/sh
# Builds the blog into blog/dist: the engine as WebAssembly, then the page.
#
#   sh blog/build.sh             everything
#   sh blog/build.sh --page      only the page (reuses dist/pkg from a previous build)
#
# Needs: rustup target add wasm32-unknown-unknown
#        cargo install wasm-bindgen-cli --version <the wasm-bindgen version in Cargo.lock> --locked
#        npm ci (in blog/)
set -eu

blog=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$blog")
# BLOG_DIST and CARGO_TARGET_DIR may point elsewhere (see README.md).
dist=${BLOG_DIST:-$blog/dist}

if [ "${1:-}" != "--page" ]; then
    want=$(grep -A1 '^name = "wasm-bindgen"$' "$root/Cargo.lock" | sed -n 's/^version = "\(.*\)"$/\1/p')
    have=$(wasm-bindgen --version 2>/dev/null | cut -d' ' -f2 || true)
    if [ "$have" != "$want" ]; then
        echo "wasm-bindgen CLI $want is needed (found: ${have:-none}):" >&2
        echo "  cargo install wasm-bindgen-cli --version $want --locked" >&2
        exit 1
    fi

    # A separate target directory, so desktop builds in target/ are not disturbed.
    # Fat LTO and one codegen unit make the module smaller and faster; the
    # workspace's release profile is left as it is for native builds.
    export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target/web}"
    # Panic messages carry source paths; keep the builder's home directory
    # out of the published module.
    export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=~ --remap-path-prefix=$root=."
    CARGO_PROFILE_RELEASE_LTO=fat \
    CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 \
    CARGO_PROFILE_RELEASE_DEBUG=false \
        cargo build --manifest-path "$root/Cargo.toml" -p nim_web \
            --target wasm32-unknown-unknown --release

    rm -rf "$dist/pkg"
    wasm-bindgen --target web --out-dir "$dist/pkg" \
        "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/nim_web.wasm"
    # Optional: shrink further if binaryen is installed.
    if command -v wasm-opt >/dev/null 2>&1; then
        wasm-opt -O3 --enable-bulk-memory --enable-nontrapping-float-to-int \
            "$dist/pkg/nim_web_bg.wasm" -o "$dist/pkg/nim_web_bg.wasm"
    fi
fi

if [ ! -d "$blog/node_modules" ]; then
    (cd "$blog" && npm ci --no-audit --no-fund)
fi
node "$blog/build.mjs"
