# Zombie Defense: full brief

> **Balance (2026-12-24):** hunting police left the walls and Paris stage 1 got much harder for the test bot (about 17% saved against 37% guarding). Foot units fire every 0.25 s, the fastest that stays near the reference game (about 1.1 s) and the owner's "a bit faster". The bot still wins Paris 1 in 11 runs of 12, with fewer saved than at 0.1 s. A police station keeps the owner's 1 officer every 2 s, up to 100.

> **Owner request (2026-12-25):** police, paratroopers and militia back away slowly while firing as zombies get closer (our numbers: from 25 m, at 4 m/s; a zombie behind a standing wall does not move them).

> **Owner request (2026-12-24):** foot soldiers hunt zombies however far away. Police and paratroopers now start on Pursue (Guard is the choice), militia always hunt, and every foot unit fires every 0.35 s instead of 0.5 s (our number; I found none published for the reference game). Hunters now go for the nearest zombie first and stop about 40 m short, because going past the besiegers made Paris much harder for the test bot.

> **Owner request (2026-12-24):** police on Pursue leave the safe zone and hunt. Officers, paratroopers and Seek & Destroy use gates both ways (zombies still have to break them), close to about 40 m. Police told to Guard again walk back inside.

> **Owner request (2026-12-24):** gates are big and easy to see, and each is upgraded on its own, only when the player presses Upgrade (click the gate, or the F tool). Upgrading a zone's walls leaves its gates as they are. Gate health by level 1-4 is the wall's: 1,200 / 3,600 / 7,200 / 14,400 a cell. Upgrades cost $50, $100, $200 (our numbers). The opening is still 9 m wide.

> **Owner request (2026-12-24):** calm civilians not under Broadcast, a corridor or a hold just stroll (also during planning, on screen only) and run when zombies come; those within 60 m of a gate walk to it. A corridor or hold follower keeps the order until arriving or panicking. When a zone is breached, its people run by its gates or holes to the nearest intact zone, a few the wrong way.
>
> **Owner decision (2026-12-24):** a red circle marks a breached stretch of wall, and any gate or wall section at 25% health or less (a tuning value), one circle per damaged stretch.
>
> **Owner decision (2026-12-24):** when 100 or fewer zombies are left and nobody has been infected for 60 seconds (both tuning values), the stragglers die out over a few seconds, stuck or not. This adds to the stalled-horde countdown.
>
> **Owner decision (2026-12-24):** outbreak places are random on every try and hidden during planning (a panel switch can show them); rings appear once the battle starts. This replaces the visible, layout-tied outbreak rings below.
>
> **Owner decision (2026-12-24):** outbreaks start inside the city, well away from the stage boundary (distance is a tuning value). Map-edge waves are off (not built).
>
> **Owner decision (2026-12-24):** bigger stage area means more separate hordes (3 per km², at least 3, both tuning values), spread apart.
>
> **Owner decision (2026-12-24):** area weapons target the thickest crowd in range, favouring spots near safe zones, with some randomness. Our blasts never kill people inside an intact safe zone but do kill them outside (only the nuke ignores zones); single-target guns never hurt civilians.
>
> **Owner decision (2026-12-24):** shells take time to land (longer when farther), hit where they were aimed, and friendly fire is judged on landing. Shells are fast and guns do not aim ahead; show the shell and a faint landing mark.
>
> **Owner decision (2026-12-24):** no co-op for now. Do not build or prepare for the 4-player co-op in Part 10.

make it run on linux (mint) for now 

Try to make it not to slow i am on a laptop without gpu (cpu amd ryzon 7400 with 16 gb of ram)
For example for path finding, maybe each zombie doesn't pathfind to the nearest survuvor, only 1 of the hord and the rest follow him somehow. If no zombies arround then it pathfinds itslef. 

play test it, take screenshot, mesure perfomance

Good luck, remeber to delegate and use ponytail on light plugin

**[INTRODUCTION — THE PREMISE & REAL-WORLD URBAN SIMULATION]**

**Zombie Defense** is a top-down, real-time-with-pause tactical horde-defense strategy game built on real-world urban geography. Every map across its **13 official campaigns** (65 stages total, scaling from **26.59 km²** in Chicago up to **159.25 km²** in New York City) and its built-in custom city generator is constructed from open geospatial datasets—including OpenStreetMap, Overture Maps, TomTom, Microsoft, and GeoNames.

Streets, narrow alleys, skyscrapers, public parks, rivers, harbors, and bridges behave like their real-world counterparts. You command a municipal military response on a strict budget of **Cash ($)** and **Skill Points (SP)**. Unlike incremental tower-defense games, there is no passive stat grinding between runs: victory depends on urban geometry, sightlines, choke points, upgrades, and demolition. Every civilian left unprotected who gets bitten converts into another zombie added to the horde—meaning every life you save simultaneously raises your score and shrinks the enemy army.

---

**[PART 1 — THE TWO-PHASE GAME LOOP, SCORING & DIFFICULTY MODES]**

Every scenario runs in two distinct phases:

1. **The Planning Phase (Frozen Time):**
   You survey the city from above while civilians stand in neighborhood clusters and glowing red **outbreak rings** mark every spot where initial infections will erupt. Before starting, you draw Safe Zones, install gates, deploy rooftop units and street traps, assign special building abilities, draw evacuation corridors or hold zones, upgrade your defenses, and equip battle cards in the Loadout (`Tab`). Clicking **Refund All** returns 100% of spent cash so you can redesign freely before starting.
2. **The Battle Phase (Live Simulation):**
   Pressing **READY** (`Space`) launches the outbreak. Zombies spawn at the outbreak rings and fan out street by street. You can pause at any millisecond (`Space`) to aim strikes or change vehicle orders, and switch speed between `1/2x`, `1x`, `2x`, `4x`, and solo `8x` (`F1`–`F4`, or `8x` in Settings → Gameplay).

**Win Condition, 7-Tier Badge Ladder & Difficulty Modes:**
* **How You Win:** Eliminate all zombies on the map. (If surviving zombies become permanently stranded on an island with destroyed bridges and zero reachable targets, the **stalled-horde cleanup countdown** automatically ends the battle and awards a win once at least **4%** of civilians survive.)
* **Scoring:** Your score equals the exact percentage of starting map civilians still alive when the battle ends—not how much territory you walled off. Civilians armed into Militia fighters leave your saved count.
* **7-Tier Badge Ladder:** Every stage requires **4%** survival for a **Bronze** win, while higher badges scale from Stage 1 through Stage 6+ (with **Ruby II** and **Ruby III** sub-ranks earned every +5% above Ruby):

| Badge Tier | Stage 1 Target | Stage 2 Target | Stage 3 Target | Stage 4 Target | Stage 5 Target | Stage 6+ Target |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: |
| **Bronze (Win)** | 4% | 4% | 4% | 4% | 4% | 4% |
| **Silver** | 8% | 9% | 11% | 12% | 13% | 15% |
| **Gold** | 17% | 20% | 22% | 25% | 28% | 30% |
| **Diamond** | 25% | 29% | 33% | 37% | 41% | 45% |
| **Sapphire** | 30% | 35% | 40% | 44% | 49% | 54% |
| **Emerald** | 35% | 41% | 46% | 52% | 57% | 63% |
| **Ruby** | 40% | 46% | 53% | 59% | 66% | 72% |

* **Difficulty Modes (Normal, Hardcore & Ultra Hardcore):**
  * **Normal (Fixed or Adaptive):** Fixed keeps starting crowds and outbreaks identical across retries (`R`). Adaptive thins crowds after consecutive losses (down to 20%) and increases outbreak size after consecutive wins (up to 200%) without changing badge targets.
  * **Hardcore:** Unlocked across all cities after beating any campaign. Losing or retrying wipes the entire city run back to Stage 1, and Adaptive assist is disabled.
  * **Ultra Hardcore:** Wipes runs back to Stage 1 on defeat, **locks placements from previous stages** so they can no longer be refunded or reshaped, enables **autonomous friendly fire** (Mortars, Battleships, Tanks, Helicopters, Gunships, Mines, Oil Slicks, and Exploding Officers kill civilians and friendly officers), and causes autonomous blasts to damage occupied buildings.

**Essential Controls & Overlays:**
* `Space` — Start battle (`READY`) or Tactical Pause | `Tab` — Open Loadout | `R` — Retry stage (Normal)
* `B` — Safe Zone | `Z` — Standalone Wall | `G` — Gate | `Q` — Evac Corridor | `E` — Hold Zone
* `C` — **Classes View** (special buildings) | `V` — **Height View** (roof heights) | `Shift + C` — **Ranges View**
* `1`–`6`, `T` — Select deploy slots | `F` — Upgrade Unit (Click or Paint mode) | `X` — Refund placement
* `Shift + Q` — Cycle vehicle/paratrooper behavior (`PURSUE`, `GUARD`, `PATROL`) | `Shift + RMB` — Re-aim Sniper/Railgun cone
* `Alt + Drag` or `Alt + W/A/S/D` — Tilt and rotate 3D camera

---

**[PART 2 — STARTING MONEY, BUDGETS & CARRYOVER ECONOMY]**

Starting money for each stage is calculated from the map's starting civilian population and caps just below **$7,000**:

$$\text{Starting Cash} = \$1,000 + \$6,000 \times \frac{\text{Civilians}}{\text{Civilians} + 15,000}$$

Every stage grants a **$1,000 base allowance** plus up to **$6,000** along a diminishing curve (rounded to the nearest dollar). Even massive late-game maps with roughly 500,000 civilians grant around **$6,825** in fresh stage cash—shifting late-campaign scaling toward Skill Points (SP) rather than larger cash grants.

| City Map (Stage 1) | Starting Civilians | Starting Money | Starting SP |
| :--- | :---: | :---: | :---: |
| **Miami** | 5,547 | ~$2,620 | 2 SP |
| **Boston** | 8,142 | $3,111 | 2 SP |
| **Chicago** | 8,316 | $3,140 | 2 SP |
| **Nuremberg** | 26,842 | $4,849 | 4 SP |
| **Amsterdam** | 28,339 | $4,923 | 5 SP |
| **Paris** | 52,981 | $5,676 | 10 SP |
| **Barcelona** | 54,941 | $5,713 | 11 SP |

* **Stage-to-Stage Carryover & Refunds:** Clearing a stage keeps your placed walls and units intact and adds any **unspent leftover cash** directly onto the next stage's cash grant. During planning, dragging a Safe Zone corner can temporarily push cash below $0, so your balance must return to $0 or higher before pressing `READY`.
* **Mode Modifiers:** Free Play Mutators adjust stage money grants (**Inside the Walls** `+10%`, **Swimmer Season** `+15%`, **Tough Horde** `+35%`, **Landmark City** `-35%`), while **Sandbox Mode** provides unlimited money.

---

**[PART 3 — HOW SAFE ZONES WORK & WHY YOU CANNOT WALL THE ENTIRE MAP]**

Safe Zones (`B`) form the core of your perimeter. Click at least three corner vertices around dense blocks (`Enter` or clicking the first corner closes the loop; `Backspace` undoes a corner; right-clicking a wall adds a vertex; dragging corners reshapes the zone).

**What an Intact Safe Zone Does:**
1. **Blocks Zombie Spawns:** Zombies never spawn inside an intact Safe Zone.
2. **Grants Unlimited Ammunition Reloads:** Units stationed inside an intact, **populated** Safe Zone (at least 1 civilian inside) receive **unlimited reloads** (Turrets are the sole exception). The instant zombies breach any wall cell of that zone, unlimited reloads cut off across that entire region.
3. **Unlocks Special Buildings:** Special buildings enclosed inside an intact Safe Zone unlock their area and active powers.
4. **Spans Rivers & Canals:** Safe Zone walls extend across water, preventing **Swimmer** zombies from swimming underneath your perimeter into your base.

**Safe Zone Cost Formula & Standalone Walls (`Z`):**
* **Exact Cost Math:** Every new Safe Zone charges **$100 base + $0.75 per 2 m of wall outline + $0.50 × √(enclosed land in m²)**. Touching Safe Zones pay shared walls once and share one zone slot; zones within 10 m share a single land charge; edges over water pay wall length, while water adds **$0** to land area.
* **Standalone Plain Walls (`Z`):** Cost **$25 + $0.75 per 2 m** (capped at 300 m on Stage 1, plus 100 m per subsequent stage). They do not consume a Safe Zone slot and accept gates—making them ideal for plugging alleys or double-walling bridges—but they do not grant unlimited reloads.

**Why You Cannot Wall the Entire Map (The 6 Hard Constraints):**
1. **Hard `MAX COVERAGE` Land Cap:** Look at the top HUD (`MAX COVERAGE: X% OF Y%`). Total walled land is capped at **30% of stage land** on small maps (1 km² or less), scaling down to just **12% of stage land** on huge maps (159 km² or more, such as New York City Stage 11). If your walls exceed the cap, outlines turn red and `READY` is locked.
2. **Hard Safe Zone Slot Cap:** You begin Stage 1 with **4 Safe Zone slots** (+1 slot per stage, plus **+3 extra slots** via Boston's *Extra Safe Zones* Home Perk).
3. **Maximum Single-Wall Length:** Individual straight wall segments cannot exceed a hard length cap.
4. **Finite Cash vs. Perimeter Scaling:** Stage budgets cap below **~$7,000**, whereas stretching walls around empty blocks drains your cash and leaves walls unguarded.
5. **Building-Wall Integration & Footprint Thresholds:**
   * **Buildings Are Indestructible by Zombies:** Zombies smash constructed walls and gates, **not** standard buildings. Routing Safe Zone edges directly through or along solid city buildings eliminates wall segments, saves money, and cuts breach points.
   * **Center-Point Rule (Guns) vs. 100% Footprint Rule (Special Buildings):** A building counts as inside a Safe Zone for unit reloads when its **center point** sits inside the walls, whereas a **Special Building** must have **100% of its footprint** enclosed inside the walls to activate its area aura.
6. **Outbreak Rings & Map-Edge Waves:** Red outbreak rings spawn inside city districts, and large stages send waves from the map's outer edges. Even on custom geospatial maps, the engine only auto-walls empty, unloaded terrain squares **800 meters or wider**, leaving the entire playable street grid open.

**Advanced Perimeter Geometry:**
* **Nested ("Castle") Zones:** Place a small inner Safe Zone inside a larger outer Safe Zone connected by internal gates. If the outer wall breaks, civilians flee through the inner gate and your inner artillery keeps unlimited reloads.
* **Bait Zones:** Wrap a small forward Safe Zone around a **Broadcast** building and a **Militia** or **Airlift** building to pull crowds off exposed streets, slow hordes early, and either airlift civilians out or trigger a Militia counterattack on breach.

---

**[PART 4 — UPGRADING UNITS, WALLS & BATTLE CARDS]**

Almost every defensive layer in **Zombie Defense** can be upgraded—either during the Planning Phase using **Cash ($)** or in the Loadout (`Tab`) using **Skill Points (SP)**.

**1. Upgrading Building Weapons (Levels 1 to 4 — Hotkey `F`):**
During planning, select any placed building weapon (or press `F` in Click or Drag-Paint mode) and click **Level Up** to advance it from **Level 1** up to **Level 4**.
* **Pricing Rule:**
  * **Garrisons** cost **½ of that building's base quote** per upgrade level (e.g., $19 per level for a $37 Garrison; $46 per level for a $91 Garrison).
  * **All other building guns** (Sniper, Turret, Railgun, Mortar, Fire Mortar, Gas Mortar, MLRS, Howitzer) cost **2× base price for Level 2**, **3× base price for Level 3**, and **6× base price for Level 4** (including the +20% surcharge if placed outside a Safe Zone).

| Weapon | Base Price | Level 2 / 3 / 4 Upgrade Costs | What Upgrading Improves (Lv 2 → Lv 3 → Lv 4) |
| :--- | :---: | :---: | :--- |
| **Garrison (`1`)** | $15–$225 | ½ base quote each level | **Magazine Size:** `180` → `3×` (540) → `6×` (1,080) → `12×` (2,160) |
| **Sniper (`3`)** | $50 | $100 / $150 / $300 | **Outer Reach:** `1×` → `1.73×` → `2.45×` → `3.46×` (including roof bonus) |
| **Turret (`5`)** | $90 | $180 / $270 / $540 | **Single Magazine:** `1,000` → `3×` (3,000) → `6×` (6,000) → `12×` (12,000); still 0 reloads |
| **Railgun** | $100 | $200 / $300 / $600 | **Magazine Size:** `1` → `3×` → `6×` → `12×` |
| **Mortar (`2`)** | $75 (+$1/copy) | $150 / $225 / $450 | **Damage per Shell:** `10` → `3×` (30) → `6×` (60) → `12×` (120) |
| **Fire Mortar** | $120 | $240 / $360 / $720 | **Magazine Size:** `4` → `3×` (12) → `6×` (24) → `12×` (48) |
| **Gas Mortar** | $90 | $180 / $270 / $540 | **Magazine Size:** `4` → `3×` (12) → `6×` (24) → `12×` (48) |
| **MLRS** | $200 | $400 / $600 / $1,200 | **Damage per Rocket:** `10` → `3×` (30) → `6×` (60) → `12×` (120) |
| **Howitzer** | $400 (+$200/copy) | $800 / $1,200 / $2,400 | **Damage per Shell:** `50` → `3×` (150) → `6×` (300) → `12×` (600) |

* **Hidden Upgrade Synergy (*Seek & Destroy*):** Using the **Seek & Destroy** battle card (2 SP) converts a Garrison's crew into street-roaming Police officers—spawning **10 officers (Lv 1)**, **30 officers (Lv 2)**, **60 officers (Lv 3)**, or **120 officers (Lv 4)**.
* **Upgrade Strategy (More Guns vs. Upgrades):** Buying a second Garrison gives **+100% immediate DPS** and covers new wall angles, whereas upgrading a Garrison twice for the same money only grants **~50% sustained uptime** via larger magazines. Prioritize horizontal gun coverage first, then upgrade **Mortars, MLRS, and Howitzers** (which gain `3×/6×/12×` damage) or **Snipers** covering long bridges.

**2. Upgrading Safe Zone Walls (Levels 1 to 4):**
Click an entire Safe Zone (or click one individual wall face) and press **Upgrade** (`C` / Fortify) to multiply wall cell durability:
* **Level 1:** 1,200 HP per wall cell
* **Level 2:** 3,600 HP per wall cell (3× durability)
* **Level 3:** 7,200 HP per wall cell (6× durability)
* **Level 4:** 14,400 HP per wall cell (12× durability)

**3. Upgrading Battle Cards in Loadout (`Tab`):**
In the Loadout menu, you can buy multiple levels of the same battle card. Level 1 costs the card's base SP price, and each additional level costs **+10% more SP** than the previous level (rounded down). Upgrading multiplies the card's **uses/charges** or **officer count** (for example, Level 2 Paratroopers drops 40 officers; Level 2 Cruise Missile grants 8 precision strikes).

---

**[PART 5 — DESTROYING BRIDGES & BUILDINGS (DEMOLITION MECHANICS)]**

Unlike Safe Zone walls—which zombies can bite through—**bridges and buildings follow strict structural destruction rules** that you can exploit to reshape the battlefield.

**1. Bridge Destruction & River Chokepoints:**
* **Bridge Structural Health:** Hovering over or clicking any bridge displays its **Structure Health** in the top-right panel (e.g., 1,342 HP on a major river crossing, or 520 HP on Venice spans; double bridges like Venice's southern crossing share one combined health bar).
* **How Bridges Break:** Zombies do not damage bridges themselves—*you* demolish them using heavy explosive ordnance:
  * **C4 ($500):** Placed on the bridge deck during planning and triggered via **Detonate** (available 15 seconds after READY). Deals massive structural damage across a **160 m blast radius**. Crucially, **stacked C4 charges add their damage together without destroying one another**, and remaining charges stay armed even if a blast sinks the bridge beneath them.
  * **Airstrike (2 SP):** Drops 6 bombs (200 damage each, 140 m blast radius). Dragging an Airstrike cleanly across a span—or pairing it with Venice's **Weak Bridges** Home Perk (which starts bridges at **28% HP**)—demolishes most bridges in a single pass.
  * **Cruise Missile (2 SP, 4 uses), Cluster Bomb (2 SP), Howitzers & Battleships:** All deal heavy structural damage to bridges.
  * **Fuel / Gas Station Explosions:** Detonating a roadside Fuel building deals **100 HP damage** to every bridge span, wall cell, and building within **55–350 m**.
  * *What Doesn't Work:* **Controlled Demolition** cannot target bridges directly, and toppling a neighboring skyscraper onto a bridge leaves the span intact.
* **What Happens When a Bridge Collapses:**
  1. Every zombie and civilian standing on the bridge plunges into the water and **drowns immediately**.
  2. That navigation link is severed permanently—rerouting all non-swimming hordes across the city toward whichever bridge you left standing as your fortified kill zone.
  3. If every surviving zombie on the map becomes trapped on an island with zero intact bridges and no reachable targets, the **stalled-horde countdown** ends the stage early in a win (as long as at least 4% of civilians survived).
  4. *Watch for Swimmers:* Hot-pink **Swimmer** mutations ignore water barriers and swim across rivers to reach shorelines, so keep at least one gun covering waterfront walls.

**2. Building Destruction, Collapse Damage & Controlled Demolition:**
* **Zombies Cannot Break Buildings:** Standard city buildings act as permanent barriers against zombie hordes.
* **How Buildings Collapse:** Heavy explosive ordnance—including **Airstrikes**, **Cruise Missiles**, **C4**, **Howitzer** shells, **Fuel / Gas Station chain blasts**, and **The Nuke** (40,000 building damage at ground zero, 800 at the 1,980 m edge)—can reduce a building's structural HP to zero and bring it down. (Outside **Ultra Hardcore**, autonomous weapons like standard Mortars, Gunships, and Mines spare buildings holding your units; in Ultra Hardcore, autonomous blasts wear down occupied buildings too.)
* **Controlled Demolition (1 SP — 3 Uses, Ready at 20 s):** Lets you deliberately topple any tall building (**minimum 60 m roof height**) along a dragged direction onto the street—crushing hordes beneath the falling tower and physically obstructing narrow roads. Paired with New York City's **Collapse Gas** Home Perk, every falling building releases a stun-gas cloud where it lands.
* **Collateral Effects of Collapse:** When a building falls, any rooftop weapon or Special Building inside it is destroyed, and falling rubble kills civilians caught underneath (counting as friendly-fire casualties in Hardcore and Ultra Hardcore).

---

**[PART 6 — SPECIAL BUILDINGS (ALL 7 CLASSES & ALL 15 ABILITIES)]**

Press `C` during planning to open **Classes View**, which color-codes real-world landmarks into **7 Special Building Classes** with **15 abilities**. Up to **2 special buildings per 1,000 m × 1,000 m cell** are active (largest footprints first), and area radii scale linearly with stage land area between **1 km²** and **159 km²**. Area abilities require **100% of the building's footprint** inside an intact Safe Zone.

| Class & Color | Ability | Exact Effect, Numbers & Radius | Strategic Caveats & Best Uses |
| :--- | :--- | :--- | :--- |
| **Civic** (Blue)<br>*11 types: govt offices, town halls, police stations, schools* | **Broadcast** | Calls calm outside civilians within **600–1,500 m** toward accessible gates at **23.4 m/s** (free once enclosed). | Overrides panic! Requires an open gate in reach or crowds stall outside walls. |
| **Civic** (Blue) | **Radio Tower** | Increases firing range of planning units in **650–1,625 m** (Battleships included) by **+50%** (**+25%** per extra tower). | Pair with Snipers, Mortars, Howitzers, or Battleships to cover multiple bridges. |
| **Civic** (Blue) | **Police** | Spawns **1 officer every 2 s** (cap **100**, 85% accuracy) to guard attacked walls, or toggle **Pursue** to hunt map-wide. | Overrun stations stop spawning officers. |
| **Civic** (Blue) | **Militia** | When the zone breaches, arms **35%** of civilians within **250–625 m** as fighters (4 dmg, 70% accuracy). | **Warning:** Armed civilians leave your saved count—avoid on Diamond/Ruby runs! |
| **Armory** (Pink)<br>*9 types: armories, gun shops, sporting goods* | **Supply** | Boosts reload speed by **+30%** (**+15%** per extra Supply) within **600–1,500 m**. | Planning-phase units only; Turrets never reload. |
| **Armory** (Pink) | **Command Post** | Boosts fire rate by **+25%** (**+12.5%** per extra Command Post) within **650–1,625 m**. | Planning-phase guns only; battle cards need **Rally**. |
| **Armory** (Pink) | **Speed** *(Roof)* | Grants **+60% fire rate** exclusively to the gun stationed on that roof. | Strongest on a high-volume weapon like a Turret or Howitzer. |
| **Armory** (Pink) | **Range** *(Roof)* | Grants **+40% firing range** exclusively to the gun stationed on that roof. | Pairs well with tall roofs for Sniper or Mortar reach. |
| **Trade** (Yellow)<br>*16 types: supermarkets, malls, grocery stores, banks* | **Budget** | Cuts placement cost by **20%** within **300–750 m** for Garrisons, Snipers, Mortars, Turrets, Mines, C4, and Battleships. | Stacking per-unit price increases on artillery still apply. |
| **Trade** (Yellow) | **Reduced Cost** *(Roof)* | Cuts placement AND upgrade cost by **60%** for the single unit stationed on that roof. | Best for discounted Howitzers or Level 4 Snipers. |
| **Trade** (Yellow) | **Repair** | Heals all intact Safe Zone wall cells within **200–500 m** at **40 HP/s** (**+20 HP/s** per extra Repair). | Only heals standing walls; do not expect it to rebuild already-breached cells. |
| **Rescue: Medic** (Green)<br>*5 types: hospitals, clinics, urgent care* | **Medic** | Officers (Police, Paratroopers, Militia) within **400–1,000 m** survive their **first zombie bite** (killing the biting zombie instead). | Triggers once per officer per battle; pairs well with Police and Paratroopers. |
| **Rescue: Airlift** (Green)<br>*Helipads & aviation hubs* | **Airlift** | Flies **5 civilians every 1 s** (300/min) out of the zone from within **200–500 m**, permanently banking them as saved. | Even if the zone falls later, airlifted civilians stay permanently saved. |
| **Rescue: Evacuate** (Green)<br>*4 types: airports, train & subway hubs* | **Evacuate** | Evacuates **5 civilians every 1 s** (300/min) from within **200–500 m**, permanently banking them as saved. | High-value anchor for downtown transit hubs; pair with Broadcast or Hold zones. |
| **Fuel** (Hazard)<br>*10 types: gas stations, propane, chemical & power plants* | **Explosive** | Detonates **0.5 s** after any blast or fire touches it (even outside Safe Zones), dealing **100 HP damage** across **55 m + 4 m/m width** (up to **350 m**). | Instantly kills civilians and officers in blast radius and damages walls/bridges—keep crowds and artillery blasts clear! |

---

**[PART 7 — CIVILIAN MOVEMENT, GATES (`G`), EVAC CORRIDORS (`Q`) & HOLD ZONES (`E`)]**

Unassisted civilians lose the footrace: zombies sprint at **26 m/s (±12 m/s)**, whereas calm civilians walk at **3 m/s** and panicked civilians flee at roughly **13 m/s** (only 15% outrun the slowest zombie).

**1. Gates (`G` — $50) & Autonomous Gate Detection:**
* Click any unbroken Safe Zone wall at least **20 m long** to place a **$50 Gate (`G`)**. Gates are one-way for civilians: outside crowds enter freely, while walls keep sheltered civilians inside. Zombies chew through gates like standard wall cells (same HP).
* Without Broadcast, Corridors, or Holds, outside civilians walk into an intact gate on their own only within strict street distances:
  * **Calm Civilians:** Walk in on their own within **60 m** (measured along streets).
  * **Panicked Civilians:** Sprint toward an intact gate within **150 m**, unless that route leads back toward zombies.
  * **Fleeing & Blocked Civilians:** Route up to **500 m** around intervening buildings or walls on the side facing a gate.

**2. Evac Corridors (`Q` — $30 base + $7 per hectare):**
* **How It Works:** Press `Q`, click inside a civilian crowd, and drag toward a Safe Zone gate (scroll the mouse wheel *while dragging* to adjust strip width; default is **150 m**).
* **Mechanics:** Every **calm civilian** inside the strip walks along real streets (turning at corners and crossing walkable bridges—avoiding solid buildings and water) toward the **arrowhead** at running speed (**~13 m/s**) before zombies arrive.
* **Rules:** Land the arrowhead **directly onto a standing gate** (or inside an active Broadcast ring), draw from the crowd toward the gate (not backwards), and remember that panic breaks corridor formation and corridors provide no physical cover.

**3. Hold Zones (`E` — $3.20 per meter of radius):**
* **How It Works:** Drag outward from a center point to set an inner circle (up to **200 m radius**), which projects an outer pull ring **4× that radius** (e.g., a 50 m inner Hold costs $160 and pulls calm civilians from 200 m away).
* **Mechanics:** Calm civilians in the outer ring walk along streets and through gates into the inner circle and wait there until they panic. Place Holds **inside** large Safe Zones to pull crowds away from outer walls (protecting them from Explosive zombies) or pack them tightly inside an **Airlift** or **Evacuate** radius.

**4. Strict 5-Tier Civilian Override Hierarchy:**
1. **Intact Safe Zone Walls (Highest):** Sheltered civilians stay inside; neither Broadcast nor Corridors can pull them back out through a gate.
2. **Panic (1 Zombie or Nearby Fire):** Overrides Corridors and Hold Zones—civilians scatter away from the threat.
3. **Broadcast (`23.4 m/s`):** Overrides panic for outside civilians inside its 600–1,500 m ring, pulling them at maximum sprint speed toward an accessible gate.
4. **Evac Corridor (`Q`):** Overrides Hold Zones where they overlap.
5. **Hold Zone (`E`):** Gathers calm civilians when no higher-priority signal applies.

**5. Mobile Extraction Vehicles:**
* **Security Bus (3 SP — Ready 5 s, Arrival 5 s):** Drives at **60 m/s** along streets, passes through friendly gates, picks up **400 civilians per trip** (15 m pickup radius), and delivers them to an intact Safe Zone (or off the map edge as saved if every zone falls).
* **Medivac (3 SP — Ready 5 s, Arrival 5 s):** Flies at **180 m/s** ignoring walls and water, lures stranded civilians within **120 m** (60 m pickup radius), evacuates **200 civilians per trip**, and can only be downed by a Nuke.

---

**[PART 8 — ZOMBIE PATHFINDING AI, HP SCALING & MUTATIONS]**

* **Street-Graph Navigation & Aggro Priority:**
  1. **Exposed Targets First:** Base zombies (**26 m/s**) navigate streets, plazas, parks, and bridges while treating buildings and intact Safe Zone walls as solid obstacles. They lock onto nearby civilians, officers, or vehicles first, converting every bitten civilian into a new zombie.
  * *Owner's change (2026-12-24), replaces the order below:* zombies go for the closest human even when that person is inside a safe zone, attacking through a gate first, then a wall.
  2. **Shortest-Path Wall & Gate Assault:** When no exposed targets are reachable, zombies pathfind along the shortest street route to the nearest intact Safe Zone wall or gate. Up to **60 zombies within 16 m** push front-row biters to chew walls up to **4× faster**.
  3. **Mosh Pit Gravity Pulls:** Starting after Stage 1, every 15 seconds a **Mosh Pit** can spawn in open streets (at least **80 m** from any Safe Zone wall, max 4 active). It overrides normal pathfinding within **50 m**, pulling up to **150 zombies** into a glowing red ring for a **10-second countdown**.
  4. **Deterministic Spawn Shifting:** Zombie spawn clusters inside red outbreak rings are deterministically tied to your layout. Moving a wall corner, adding a gate, or placing a Garrison shifts spawn positions on restart (`R`).
* **Horde HP Scaling:** Zombies stay at **1 HP for the first 60 seconds**, then gain **+3 HP per minute** up to **30 HP**. After 2 minutes 20 seconds, base Garrisons (5 damage) no longer kill in one shot.
* **Mutations (3× Base Horde HP, up to 90 HP):** If a 10-second Mosh Pit completes unbroken, trapped zombies mutate into:
  1. **Explosive (Purple Glow, ~40%):** Detonates on touching a Safe Zone wall, dealing **10% max HP damage** to every wall cell and gate in range plus **200 damage** to buildings within 9 m.
  2. **Shielded (Yellow Glow, ~20%):** Subtracts a flat **3 damage** from every incoming hit (cutting Turrets to 1 damage and Garrisons to 2 damage). Countered by armor-piercing Snipers, Mortars, Fire, and Helicopters.
  3. **Swimmer (Hot Pink, ~40%):** Swims across rivers, canals, and harbors to bypass blown bridges, though Safe Zone walls over water still block them.
  4. **Giants (9× HP):** Massive merged zombies formed from 10 zombies combining into one high-health juggernaut.

---

**[PART 9 — COMPLETE ROSTER: ALL 16 PLANNING UNITS & ALL 19 BATTLE CARDS]**

**16 Planning Units (`Cash $` — Supports Drag-Paint Mode):**
*Note: Building units placed outside a populated Safe Zone cost **1.2× base price**, wait **+12 seconds** after READY before firing, and carry fixed reload caps.*
* **Guns (4):** **Garrison (`1`, $15–$225)** (5 dmg, 20/s, up to 262.5 m reach by footprint, 180 mag, 6 s reload, 10 outside reloads); **Sniper (`3`, $50)** (80 dmg, 2.5/s, 30° cone, 50–400 m + 4.7 m/m roof height, prioritizes mutants); **Turret (`5`, $90)** (4 dmg, 100/s, 75 m range, 1,000 mag, **0 reloads**); **Railgun ($100)** (10 dmg, 1/s, 420 m range, 10° cone, pierces lines until hitting a building/edge).
* **Artillery (6):** **Mortar (`2`, $75, +$1/copy)** (10 dmg, 5/min, 160–600 m + 2 m/m roof height, 40 m blast); **Fire Mortar ($120)** (20 m fire radius, 8 s burn, ignites parks); **Gas Mortar ($90)** (50 m stun cloud for 6 s—also freezes civilians/officers inside); **MLRS ($200)** (12-rocket volley at 4/s, 10 dmg, 22 m blast, 60 s reload); **Howitzer ($400, +$200/copy)** (50 dmg, 4/min, 500–6,500 m range, 140 m blast, collapses buildings); **Battleship ($750, +$550/copy)** (150×18 m hull on water, 200–1,400 m range, 12-shell salvos at 0.5 s/shot, 10 dmg, 50 m blast, unlimited reloads).
* **Traps & Explosives (6):** **Mine Field ($15)** (3 s fuse within 3 m, 40 dmg across 65 m, survives fire); **Spike Strip ($1/cell)** (4×4 m cells, slows zombies to **40% speed** while civilians/officers move at full speed); **C4 ($500)** (Detonate from 15 s, 200 dmg across 160 m, demolishes bridges/walls); **Chemical Mine ($10)** (3 s fuse, 8 s stun across 45 m); **Oil Slick ($1/cell)** (4×4 m cells, fire spreads at 100 m/s for 12 s); **Napalm Drum ($100)** (Detonate to burn 40 m for 20 s).

**19 Battle Cards (`Tab` — Skill Points):**
* **Infantry & Support:** **Paratroopers (1 SP)** (20 officers, 5 dmg, 120 m range, 100% acc; toggle *Guard* vs. *Pursue*); **Call to Arms (2 SP)** (enlists 5% of civilians in 150 m circle as Militia—4 dmg, 70% acc, removes them from saved count); **Rally (2 SP)** (+50% fire rate for guns in 200 m for 10 s); **Seek & Destroy (2 SP)** (converts a Lv 1–4 Garrison into 10/30/60/120 street Police officers); **Security Bus (3 SP)**; **Medivac (3 SP)**.
* **Vehicles (`Shift + Q` Orders: `PURSUE` / `GUARD` / `PATROL`):** **Helicopter (2 SP)** (50 shots/s, 10 dmg, 560 m inner / 2,400 m guard, 30 s off-map rearm); **APC (3 SP)** (4 guns, 10 dmg, 160 m range, 45 m/s, rearms at intact Safe Zone); **Tank (2 SP)** (60 dmg, 30 m blast, 30–220 m range, 12 shells, 15 s on-site reload, crushes zombies); **Gunship (3 SP)** (orbits 390 m for 60 s firing 12-missile salvos of 60 dmg every 6 s, 30 s resupply, spares walls/civilians outside Ultra Hardcore); **Bulldozer (3 SP)** (30 m/s, 5 m crush path).
* **Ordnance & Superweapons (Manual Aim Kills Civilians):** **Air Strike (2 SP)** (6 bombs × 200 dmg, 140 m blast); **Cruise Missile (2 SP, 4 uses)** (100 dmg, 56 m blast, 2.5 s impact); **Cluster Bomb (2 SP)** (72 bombs × 40 dmg, 22 m blast); **Fire Bomb (1 SP)** (30 bombs, 48 m fire, 40 s burn); **Gas Bomb (1 SP)** (350 m stun cloud for 60 s); **Controlled Demolition (1 SP, 3 uses)**; **The Cure (5 SP)** (contagious ash pathogen across 20 m for 10 s); **Nuke (15 SP)** (1,980 m shockwave, 45 s impact).

---

**[PART 10 — ALL 13 CAMPAIGN CITIES, 8 HOME PERKS, MUTATORS & 4-PLAYER CO-OP]**

Boston and Miami are open on a new save; clearing either unlocks Chicago and Venice, progressing through all **13 cities**:

| Campaign City | Stages | Land (km²) | Civilians (Stage 1 → Final) | Unlocked Home Perk (3-Slot Loadout) |
| :--- | :---: | :---: | :---: | :--- |
| **1. Boston, MA** | 5 | 67.33 | 8,128 → 211,128 | **Extra Safe Zones:** Adds **+3** Safe Zone slots |
| **2. Miami, FL** | 5 | 72.76 | 5,547 → 223,953 | **Quick Deploy:** Cuts initial battle-card wait by **33%** |
| **3. Chicago, IL** | 4 | 26.59 | 8,316 → 86,827 | *None* |
| **4. Venice, Italy** | 4 | 81.75 | 18,339 → 206,079 | **Weak Bridges:** Bridges start at **28% HP** |
| **5. San Francisco, CA** | 5 | 117.82 | 6,188 → 213,952 | **Hotter Fire:** Fires spread faster and deal more damage |
| **6. Detroit, MI** | 5 | 104.94 | 32,982 → 283,680 | **Gas Blasts:** Adds stun gas to explosions (except Nuke) |
| **7. Capitol Hill, DC** | 4 | 61.64 | 57,460 → 203,151 | **Exploding Officers:** Bitten officers explode without hurting civilians |
| **8. Seattle, WA** | 5 | 65.82 | 16,079 → 208,732 | **Flammable Gas:** Fire ignites stun-gas clouds |
| **9. Amsterdam, NL** | 5 | 64.12 | 28,339 → 210,477 | *None* |
| **10. Nuremberg, DE** | 4 | 63.67 | 26,842 → 199,127 | *None* |
| **11. Barcelona, ES** | 4 | 157.87 | 54,941 → 498,561 | *None* |
| **12. Paris, FR** | 4 | 68.48 | 52,981 → 215,161 | *None* |
| **13. New York City** | 11 | 159.25 | 2,626 → 513,674 | **Collapse Gas:** Falling buildings release stun gas where they land |

* **7 Built-in Mutators (Free Play — Separate Unranked Save):** *From the Edges* (waves enter from map borders only), *Inside the Walls* (guns only inside Safe Zones, +10% cash), *Landmark City* (4 special buildings/km², -35% cash), *No Safe Zones* (+25% SP), *Recharging Arsenal* (abilities recharge after cooldown, +40% unit cost), *Swimmer Season* (3× swimmer rate, +15% cash), and *Tough Horde* (5–40 HP zombies, +35% cash).
* **4-Player Online Co-op:** Up to four players (`P1` blue, `P2` orange, `P3` white, `P4` crimson) defend cities together in-app with automatic custom and community map transfers. Hosts toggle between **Shared Ownership** (one shared cash/SP pool and shared wall/unit editing) and **Split Ownership** (separate per-player budgets and locked placements viewable via Ownership view).

---

**[PART 11 — HOW TO ADD, CREATE, EDIT & SHARE CUSTOM MAPS IN THE APP]**

Everything required to browse community cities, generate real-world maps, sculpt custom layouts, build custom units, and share maps is available directly inside the **Zombie Defense** app.

1. **Download Community Maps in the In-App Map Hub:** Browse and download community cities without leaving the app.
Open the **Community Maps** browser directly from the **Zombie Defense** main menu, filter by **Maps** (or **Mutators**), and select **Download** on any city you want to add. Launch **Free Play** inside the app and search for your added map—or invite co-op friends directly, as in-app lobbies automatically sync custom and community maps to every player.

2. **Generate Any Real-World City or Postal Code:** Requires an internet connection to fetch geospatial map tiles.
From the startup menu inside the app, select **Create Custom Map** and enter any city name, town, district (for example, `"Paris France"` or `"Tokyo"`), or US/European postal code, plus two optional cross streets. The app queries its geospatial database (OpenStreetMap and Overture Maps) to build real roads, water bodies, parks, building footprints, heights, and special building classes, then opens the city directly in the built-in **Map Editor**.

3. **Expand and Sculpt Geometry in the In-App Map Editor:** Hotkeys 1–9, 0, K, and M switch editing tools.
Click the `+` squares along the border with **Expand Map** to pull in adjacent neighborhoods. Edit geometry using **Standard/Custom/Round Building** (`2`, `3`), split structures with **Slice** (`K`), fuse overlapping blocks with **Merge Overlapping** (`Ctrl + E`), connect islands with **Road** (`4`) and **Bridge** (`5`), paint **Water** (`6`), **Park/Terrain** (`7` — sand, dirt, clay, paving, snow, asphalt), and **No-Civ** exclusion areas (`8`), or overlay a local **Reference Image** (`0`) to trace custom layouts.

4. **Configure Stages, Outbreak Rules, and Budgets:** Each stage ring must contain the previous stage's play area.
Open **Map Settings** inside the editor to set crowd density, ground/building color presets, and welcome text. Then select **Stages** (`9`) to draw concentric playable boundaries for multi-level progression. For each stage, tune starting Cash, Skill Points, allowed outbreak zones, no-outbreak zones, and directional zombie waves spawning from the map edge.

5. **Build Custom Units and Rules in the In-App Mutator Editor:** Press Ctrl + M to open the built-in Mutator Editor.
To bundle custom units or balance overrides with your map, open the built-in **Mutator Editor** (`Ctrl + M`) directly in the app to adjust global values, script custom behaviors in **Lua 5.4**, or design up to **64 custom units** (based on Mortars, Turrets, Snipers, Battleships, APCs, Tanks, Helicopters, Bulldozers, Buses, or Medivacs) with custom PNG sprites and WAV sound effects, then test them live in the **Try It** sandbox tab.

6. **Publish and Share Your Map Directly in the App:**
Save your finished map in the editor, open **My Maps** (or **My Mutators**) inside the **Zombie Defense** app, select your project, and click **Publish** with a preview thumbnail, rating, and description so solo and 4-player co-op commanders can add and play it directly in-app.
