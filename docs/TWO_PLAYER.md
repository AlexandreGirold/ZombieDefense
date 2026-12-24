# Two players

One player defends with the normal tools. The other runs the zombies.

## Winning
- A round is 5 minutes. The zombies win the round as soon as fewer than 40% of the people are safe or alive.
  The defender wins if the clock runs out above that, or the horde is wiped out.
  On Helsinki the goal is higher (stage 1: 66%, stage 2: 78%, stage 3: 60%): the guns there always finish
  the horde off, so what counts is how many people it took with it.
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
Against a player the zombies are slower (3 to 7 m/s), the bitten lie 14 s before rising, hordes start
small (8, at least 40 in total). The control panel, pause, speed, retry and the next stage are off.

Bot matches (`CARD=11 cargo test --release balance -- --ignored --nocapture`, a walls-and-guns defender
that fire-bombs the thickest knot of zombies) on stage 1: the defender wins about 4 of 12 on Paris, 10 of
12 on Kotka, 3 of 6 on Paris North and 6 of 12 on Helsinki. The other cards did far worse for the bot.
Stages 2 and 3 are measured on Helsinki only. Two people have not tried it yet.

## How it connects
Both browsers run the same simulation and only orders travel (`src/versus.rs`). `tools/host.py` serves the
game and passes the lines on; it answers private addresses only, two players only, with a 6-digit code.
The host's game is the clock, so keep its window visible. A player who changed the page could see the
other side's plan.
