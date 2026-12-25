# Two players

One player defends with the normal tools. The other runs the zombies.

## Winning
- A round is 5 minutes. The zombies win as soon as the share of people safe or alive falls below the goal;
  the defender wins if the clock runs out above it, or the horde is wiped out.
- The goal depends on the city and stage (1 / 2 / 3 and later): Paris 26, 93, 98%; Helsinki 66, 31, 40%;
  Kotka 93%.
- Every city starts with 3 hordes in this mode, whatever its size.
- Two rounds, sides swapped. More rounds won takes the match. At one each, the higher share saved by a
  defence that held wins; if both defences fell, the one that lasted longer. A lost or slow connection
  stops the clock 10 s ahead until the other side is back.

## The zombie player
- Before the battle: places the hordes (hidden from the defender; a safe zone on the spot moves them) and
  picks 2 perks: Thick Hide (+30% health), Gnaw (walls fall 75% faster), Contagion (every 4th bite raises
  two), Big Start (hordes 50% larger). Does not see the defender's plan until the battle starts.
- Brains: 60 to start, 1 a second, 1 per 20 bites, 200 at most.
- Rally (free, 6 s cooldown): drag from zombies within 60 m to a place. They still chase anyone they see.
- Mutate plain zombies: Swimmers 20, Exploders 30, Shielded 30, Runners 20 (1.6x speed), Screamer 40
  (draws in people within 30 m), Giant 50 (eats 10).
- Powers (20 s cooldown each): Confusion 50, Scream that lures 60, Frenzy 30, Miasma that stops guns 60.
- Every mutation and power shows a ring to both players for 3 s before it takes effect.

## Pacing
Against a player the zombies are slow (1 to 2.5 m/s), the bitten turn at once, hordes start small (6, at
least 40 in total). The control panel, pause, speed, retry and the next stage are off.

The goals come from bot matches (`CARD=11 cargo test --release balance -- --ignored --nocapture`, a
walls-and-guns defender that fire-bombs the thickest knot of zombies). Paris stages 4 to 6 are not
measured. Two people have not tried these numbers.

## How it connects
Both browsers run the same simulation and only orders travel (`src/versus.rs`). `tools/host.py` serves the
game and passes the lines on; it answers private addresses only, two players only, with a 6-digit code.
The host's game is the clock, so keep its window visible. A player who changed the page could see the
other side's plan.
