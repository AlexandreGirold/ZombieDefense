# Last Block

A top-down horde-defense strategy game on real city maps, written in Rust with [macroquad](https://macroquad.rs/) 0.4. You defend civilians against a growing zombie horde; the streets, parks and rivers come from OpenStreetMap data. Work in progress. The full design brief is `docs/SPEC.md`.

## Install (Linux Mint)

1. Install Rust with rustup (not the apt package):

        curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
        . "$HOME/.cargo/env"

2. Install the system packages macroquad needs to build and run on Linux:

        sudo apt install build-essential pkg-config libx11-dev libxi-dev libgl1-mesa-dev libasound2-dev

## Run

    ./run.sh

This runs `cargo run --release` from the project folder. Extra arguments are passed to the game. To pick a map:

    ./run.sh --map kotka

Built-in maps: `paris` (default, all of Paris inside the city limits in 6 stages), `helsinki`, `kotka`; `--map` also takes the path of a `.map` file. [M] opens the city screen: progress per city, stage choice, unlock switch and reset.

Pictures and drawing cost of the vehicle models (`src/models.rs`): `./run.sh --models DIR`

Pictures and frame times of the growth from stage to stage, and of the whole-map view: `./run.sh --map helsinki --growth DIR`

## Two players

One player defends, the other runs the zombies, each on their own computer on the same network.

    ./build-web.sh --features coop
    python3 web/dist-coop/last-block-two-players.py

That one file holds the host program and the game, so it can be copied anywhere. It opens the game on the host computer and prints a second address for the other player; both press TWO PLAYERS. The normal build (without `--features coop`) has no two-player menu or network code. Rules and numbers: `docs/TWO_PLAYER.md`.

## Test

    cargo test --release

## Import another city

Maps are built from OpenStreetMap extracts by `tools/import_osm`. See the comment at the top of `tools/import_osm/src/main.rs` for how to get a `.pbf` file for a city and how to run the importer.

## Map data

Map data © OpenStreetMap contributors, ODbL.
