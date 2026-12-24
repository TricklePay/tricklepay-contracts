#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

echo "Measured resource budget values:"
cargo test --locked -p tricklepay-stream create_stream_resource_budget_stays_within_ceiling -- --nocapture
