# Vehicle and loadout rules

The numbers are sg's (spec Parts 4, 7, 9 and the weapon table of 2026-12-24). All of them can be changed in the
control panel, second page.

## Loadout (Tab)
- Three rows: 7 planning slots (units placed with money), 7 battle slots (skill point cards), 3 perk slots.
  The first two rows are the keys 1-6 and T in their phase. Click an empty slot to choose, drag to swap,
  right-click to go down one level or remove. Locked once you press READY.
- Perks (8, pick 3): Extra Safe Zones (3 more), Quick Deploy (card arrival and landing waits a third shorter),
  Weak Bridges, Hotter Fire (damage x1.5, 25% wider), Gas Blasts, Exploding Officers, Flammable Gas (fire sets
  stun gas alight), Collapse Gas (falling bridges and buildings leave gas). Unlocking by wins is in src/progress.rs.

## Skill points
- Each stage gives a fresh pool from its civilian count: 2 up to about 18,500, then sg's benchmark table,
  and at least 1 more than the stage before. Nothing carries over: not points, not bought cards. The slots
  keep what you chose. The control panel's "Extra skill points" adds to the pool for testing.
- Each further level of a card costs 10% more than the one before (rounded down). A level is one more use
  (cruise: 4 strikes; paratroopers: one more drop of 20). Vehicles bought twice can both be out at once.
- sg's mutator multipliers (No Safe Zones and so on) are not built, because those modes don't exist yet.

## Using
- In battle: number key or button, then click the map. Click a vehicle to select it, click again to move it.
  Shift+Q cycles GUARD, PATROL, PURSUE for the selected vehicle (all, and the paratroopers, if none is selected).
- Battleships are a planning card bought with cash, and need open water.

## Choices made where sg's rules say nothing
- Zombies neither damage nor chase vehicles, so nothing is destroyed.
- Drivers use streets, bridges and gates, never buildings, water or walls. Fliers ignore all of them.
- Ground vehicles appear where you click (bus and medivac after 5 s).
- GUARD fights within 300 m of its post (helicopter: 560 m first, then 2,400 m). PATROL circles the post at 150 m.
- Tank and gunship speeds, APC fire rate and magazine, gun ranges of helicopter and gunship, and the 3 s the
  helicopter takes to swap a load are placeholders. So is its magazine: 200 rounds, 4 loads a sortie
  (about 25 s with targets all the way; the size is from a fan wiki of the reference game). The APC, also from
  fan wikis: a shot every 0.15 s, 3 spare loads swapped in 5 s, then 10 s in a safe zone; its 100 rounds are ours.
- The bus and medivac deliver when full or after loading for a while; the bus takes people into the nearest
  intact zone, or off the map if none is left.
- The tank cannon cannot hit inside 30 m (it still crushes). The gunship only fires into its 390 m circle, which
  stays where you put it (no patrol or pursue); 60 s on station, 30 s away.
- Gas freezes your own officers: no walking, no shooting.
- Seek & Destroy (2 SP): click a garrison. Its crew becomes 10, 30, 60 or 120 police (by garrison level) who
  hunt the horde. The garrison is gone.
- Paratroopers: click and drag a line (right click cancels). A plane flies in from off the map, is over the start
  after 8 s, and drops 20 officers spread along the line, on open ground only.
  They shoot while they glide down (4 s) and cannot be bitten until their feet are on the ground.

## Card waits (2026-12-25, from two fan wikis of the reference game; bus and medivac are the owner's)

Seconds after READY before a card can be called, then seconds to arrive: paratroopers 0/8, bus and medivac
5/5, Seek & Destroy 10, Call to Arms 15, APC 15/10, Demolition and Rally 20, Bulldozer 20/10, Fire Bomb, Gas
and Cruise 30, Helicopter and Tank 30/10, Airstrike, Cluster and Cure 45, Gunship 45/8, Nuke 90. Bomb
arrival times are unchanged. Quick Deploy cuts the first number by a third. A nuke destroys every vehicle
and flyer in its radius. An APC with no intact zone left to load at drives off for good. Tank speed 30 m/s.
