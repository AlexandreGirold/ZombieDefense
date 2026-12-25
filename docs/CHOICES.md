# Choices made where the spec says nothing

- Snipers: any mutant in the cone and range beats a nearer plain zombie.
- Cluster Bombs and Battleship shells hurt bridges only (their damage as structure HP), not walls or buildings,
  so our own automatic fire does not breach safe zones.
- Supply shortens the Battleship's reload like a gun's (by where the hull is moored).
- Corridor width: wheel while dragging, 25 m steps, 50 to 400 m, kept for the next corridor. Cost is $30 + $7 per hectare.
- Giants: a finished mosh pit turns a "Giant mutant share" (0.2, control panel) of its trapped zombies into giants,
  ten to one; the rest mutate as before. HP is 3 x the mutant multiplier (9x by default). Drawn three times as big.
- Drag-paint: mines, chemical mines, C4 and napalm keep half their radius apart while sweeping (single clicks are
  free to stack). Painted upgrade and refund act on units only, one upgrade per unit per sweep, so a sweep never
  refunds walls. Cone guns (sniper, railgun) still drag to aim, so they do not paint.

## Play-test and reference follow-ups (2026-12-24)

- A bitten person turns at once (owner's rule; the panel's "Bitten rise after" is 0). Undefended, half the city now lasts about 13 s on Helsinki 1 and 2 (was 4 s) and 26 s on Paris 1 (was 16 s).
- Stage 1 only: each horde is 40% of the horde size.
- A zombie within twice the panic radius (80 m), seen or not, makes calm people outside zones walk away at calm speed. Burning ground within the panic radius panics them. Orders and Broadcast still come first.
- People who run into a standing wall while fleeing make for the nearest gate, even past zombies.
- The die-out countdown shows from 100 zombies or fewer, after 30 s of battle and 5 s without a bite, so the small opening hordes do not show it.
- All ranges show while placing a gun or ship, or with the Ranges button; otherwise only the unit looked at.
- A gate click up to 15 m from a place that takes one snaps to it. Zones whose sides cross are refused.
- Every battle starts at 1x. The top line reads "CIVILIANS LEFT x% (BEHIND WALLS y%)" in planning and battle.

## Stage 1 population (2026-12-24)

- Stage 1 holds 60,000 people per km2 of its outline, between 10,000 (Helsinki) and 28,000 (the other maps); it was 6,000 everywhere. At 28,000 the stage gives 5 SP (was 2).
- Later stages grow with their land but level off towards 45,000 so they step fast enough: stage 3 is Helsinki 23,348 (was 22,644), Paris 42,205 (was 55,007), Paris North 43,369 (was 96,859).
- Measured over five outbreak layouts, one core of a cloud machine, undefended. Average step ms before -> after: stage 1 0.7-1.1 -> 1.1-4.0; stage 3 Helsinki 2.8 -> 2.9, Paris 9.3 -> 6.9, Paris North 23.0 -> 12.9.
- Seconds until half is lost, stage 1 before -> after: Helsinki 12-17 -> 12-15, Kotka 27-30 -> 24-26, Paris 23-28 -> 19-23, Paris North 24-27 -> 22-23.

## Saved progress (2026-12-24)

- A city screen opens at start (not with `--map`) and on [M] or its button, in planning and after a battle; it replaces cycling through maps. All four cities are open from the start.
- "Unlock everything" is OFF by default (older saves included; wins are kept and count). ON: all weapons, cards, perks and stages. OFF: weapons and cards open by the number of different stages won in any city (table in src/progress.rs; the seven starting guns and Paratroopers, APC, Airstrike and Rally are open from the start). At 4 wins every stage gives +1 skill point, at 8 wins +10% cash. Two-player rounds have everything. Mutated wins do not count. A stage needs the ones before it, and perks unlock in pairs per city (first after stage 1, second after all stages): Helsinki Extra Safe Zones, Quick Deploy; Kotka Weak Bridges, Hotter Fire; Paris Gas Blasts, Exploding Officers; Paris North Flammable Gas, Collapse Gas. Kotka has a single stage, so winning it opens both of its perks.
- Saved: the best score of each won stage (the badge follows from it) and the switch; `~/.config/zombiedefense/progress.conf`, or localStorage `lastblock.progress` on the web. Unknown lines are kept; a save that cannot be read is never overwritten until Reset progress (which keeps the switch).
- Starting a later stage from the city screen starts it fresh: walls, units and unspent cash carry over only through "Next stage". Custom maps record nothing.

## Difficulty modes and mutators

- Picked on the city screen; they apply to the next stage you start there. Mutators combine with each other and with any mode. Mutated wins are saved as "Free Play" and clear and unlock nothing.
- Hardcore and Ultra open after clearing every stage of any city (or with "Unlock everything"). They start at stage 1 only; Retry, New plan or a loss restarts there. Leaving for the city screen drops the run; runs are not saved.
- Adaptive: each loss in a row takes 20% off the crowd (down to 20%), each win in a row adds 20% to the horde (up to 200%), counted per city and saved. A retry keeps the plan's cash and SP; a new plan is paid for the thinner crowd.
- Ultra: our automatic weapons' blasts and fires also kill people inside safe zones and wear down held roofs; helicopter fire kills people within 3 m of its target; gunship shells hurt walls; exploding officers kill people within 10 m. Called strikes, C4 and napalm behave as in Normal. Upgrading a locked unit or wall is still allowed.
- From the Edges: one horde per usual outbreak, rising just inside the stage border.
- Inside the Walls: applies to roof guns (traps and battleships are free); Ready is refused while a gun is outside.
- Landmark City: the map's special buildings are topped up to 4 per km2 with the biggest other footprints.
- Recharging Arsenal: each spent card use returns after 60 s; "unit cost" is placed units and battleships.
- Tough Horde: the usual health ramp times 5, at most 40.
- Not built: map editor, Lua, community features.

## Owner requests (2026-12-24, later)

- A garrison has no 3D model, on the roof or in the placement preview: the coloured building is the garrison. Other guns keep their models.
- A special building counts as enclosed when less than 5% of its outline is outside the zone (ability and live highlight).
- All hordes appear when the battle starts.
- Stage cash is $800 + $3,000 x people / (people + 15,000): $2,753 at 28,000 people (was $4,907). The three numbers are in the P panel; mutator multipliers apply on top.

## Difficulty: thinner crowds (2026-12-24)

- Stages were too hard with the owner's lower cash and all hordes at the start. The lever is the number of people (it sets the size of the horde); smaller first hordes and slower turning did not help (play test 4). Cash formula and instant hordes are unchanged. Replaces the figures under "Stage 1 population".
- Stage 1 holds at most 17,000 people (was 28,000; Helsinki stays 10,000). Later stages level off towards 30,000 (was 45,000). Both in `tuning.rs`.
- Skill points are read off the table as if the crowd were 28/17 bigger, so Paris and Kotka stage 1 keep their 5. With 2, the thinner crowd came out harder than before for a bot that uses cards.
- A stage opened from the city screen (or by New plan) gets the earlier stages' cash grants too.
- Stage 1 bot wins (`src/stage1_bot.rs`, 16 battles a map over two plans): Helsinki 14, Kotka 8 (all with a small zone, none with a big one), Paris 16, Paris North 15. A first version that spent on guns before gates lost far more: gates are what break first.

- The loadout slots (units, cards, perks) are remembered between stages, games and restarts (saved as "loadout"). Card uses are bought again with each stage's own skill points. Two-player rounds neither read nor write it.

## Crowds and hordes back up (owner: "add more than rn")

- Replaces "Difficulty: thinner crowds". Stage 1 holds 90,000 people per km2, from 15,000 (Helsinki) to 52,981. Later stages level off towards 215,161, held to 175,000 for now (`MOST_PEOPLE`): more does not run smoothly on the biggest stages of all of Paris.
- Each outbreak starts with 200 zombies, 40 more per later stage (reference figures from fan sites, unofficial). Stage 1 no longer opens at 40%. At most 150 outbreaks.
- Skill points are read straight off the table again (10 on Paris stage 1). The cash formula is unchanged; bigger crowds pay more.
- Speed: calm people with no order move every fourth step; people move on all cores natively; far out, one dot per spot is drawn.
- Rebalance, without touching cash: zombies hit walls and gates for 8 instead of 12; a first stage over 1 km2 (Kotka) holds 25,000 people (was 17,000 before the bigger crowds). Sites and hordes are unchanged.
- Panicked people run for a gate from 150 m, or 500 m once a wall has stopped them (SPEC part 7).
- What wins Paris stage 1: a small zone round a police station, upgraded gates, mortars on the roofs (bot style 5 in `src/stage1_bot.rs`).

## Drivers on a fallen bridge or under a felled tower

- They move to the closest street (our choice; the owner gave no rule).

## Pause between explosions on a wall (2026-12-25)

- A wall cell hurt by an exploding zombie ignores other explosions for 10 s (5 s still lost Paris 6). Our rule: nine or ten at once broke a wall of any level. The owner's numbers (10% per explosion, 40% share, a pit every 15 s, 150 pulled) are unchanged.
- Special buildings are fixed per city (owner's rule): chosen once, one stage ring at a time, so a later stage only adds new ones. The player may still swap a building's ability within its class for one round.
- Mortars, howitzers and MLRS start a battle up to 1.5 s out of step (rate and reload unchanged). Call to Arms and militia draw at random from their circle.
- Crowds and hordes cut by about 22% on every map and stage (owner: "reduce a bit"; it lagged).
- A frame spends at most 30 ms stepping the battle (was 60): a slow battle clock rather than a choppy picture.
- In the biggest hordes (over 60,000) zombies take half as many, longer steps, and on the largest maps paths refresh a little later.
- A big battle's step is computed a quarter at a time over several frames: same battle, smoother picture.
