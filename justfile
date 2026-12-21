# Leonida Atlas. `mise install` gets the tools; `just` lists the commands.

default:
    @just --list

# Everything CI checks: format, lint, tests, the wasm builds and the data pipeline.
check: fmt-check lint test wasm pipeline

fmt-check:
    cargo fmt --all --check

lint:
    cargo gc clippy --workspace --all-targets -- -D warnings
    cargo gc clippy -p atlas-app -p atlas-worker --lib --target wasm32-unknown-unknown -- -D warnings

test:
    cargo gc test --workspace

# The browser and Worker crates build for wasm32.
wasm:
    cargo gc build -p atlas-app -p atlas-worker --lib --target wasm32-unknown-unknown --release

# The Bun data pipeline: types, lint and data tests.
pipeline:
    bun run pipeline:check

# Rebuild the committed 3D world tiles (needs .cache from `bun run data:fetch`).
world:
    bun run world:build

# The whole static site in dist/: prerendered pages, discovery, downloads, data, the app, the 3D world.
dist:
    test -f data/world/3d/world.json || just world
    rm -rf dist && mkdir -p dist
    cargo gc run --release -p atlas-site -- --data data --out dist
    crates/atlas-app/web.sh --data

# A fast unoptimized app build into an existing dist/.
dev:
    crates/atlas-app/web.sh --dev

# dist/ plus the Worker, locally (port 8792; 8787 and 8791 are taken on this machine).
serve: dist
    bunx wrangler dev --port 8792

# Build and deploy to gta.phall.io. The dry run builds the Worker so its size is checked before upload.
deploy: dist
    bunx wrangler deploy --dry-run
    crates/atlas-worker/size-check.sh
    bunx wrangler deploy
