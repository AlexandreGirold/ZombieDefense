#!/bin/sh
# Runs Zombie Defense in release mode. Extra arguments go to the game, e.g. ./run.sh --map kotka
cd "$(dirname "$0")" || exit 1

if ! command -v cargo >/dev/null 2>&1; then
  echo "cargo not found. Install Rust with rustup:" >&2
  echo "  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh" >&2
  echo "  . \"\$HOME/.cargo/env\"" >&2
  exit 1
fi

exec cargo run --release -- "$@"
