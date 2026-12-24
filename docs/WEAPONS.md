# Weapon figures (sg, 2026-12-24). Where this differs from SPEC.md, this wins.

In **Zombie Defense**, blast radii and reload mechanics are split across three distinct categories: building-mounted defenses (plus the Battleship), mobile vehicles and aircraft, and single-use ordnance, traps, and explosive buildings.

---

### 1. Building-Mounted Weapons & Naval Artillery
Building-mounted weapons receive **unlimited reloads** only while inside an **intact, populated Safe Zone** (at least 1 civilian inside). If a wall breaches—or if a unit is placed outside or inside an empty zone—it drops to its fixed outside reload cap.

| Unit | Blast / Area Radius | Magazine Size | Reload Time | Reload Limit (Inside vs. Outside Safe Zone) |
| :--- | :---: | :---: | :---: | :--- |
| **Garrison (`1`)** | **0 m** *(single-target)* | 180 *(540 / 1,080 / 2,160 at Lv 2–4)* | **6 s** | Unlimited inside / **10 reloads** outside |
| **Sniper (`3`)** | **0 m** *(single-target)* | 20 | **5 s** | Unlimited inside / **10 reloads** outside |
| **Turret (`5`)** | **0 m** *(single-target)* | 1,000 *(3k / 6k / 12k at Lv 2–4)* | **Never reloads** | **0 reloads** anywhere (even inside Safe Zones) |
| **Railgun** | **0 m** *(line-piercing bolt)* | 1 *(3 / 6 / 12 at Lv 2–4)* | **12 s** | Unlimited inside / **10 reloads** outside |
| **Mortar (`2`)** | **40 m** | 4 | **20 s** | Unlimited inside / **3 reloads** outside |
| **Fire Mortar** | **20 m** *(burns 8 s)* | 4 *(12 / 24 / 48 at Lv 2–4)* | **20 s** | Unlimited inside / **3 reloads** outside |
| **Gas Mortar** | **50 m** *(stuns 6 s)* | 4 *(12 / 24 / 48 at Lv 2–4)* | **20 s** | Unlimited inside / **3 reloads** outside |
| **MLRS** | **22 m** *(per rocket; 18 m scatter)* | 12 *(fired at 4/s)* | **60 s** | Unlimited inside / **2 reloads** outside |
| **Howitzer** | **140 m** | 2 | **30 s** | Unlimited inside / **3 reloads** outside |
| **Battleship** *(water)* | **50 m** *(per shell)* | 12 *(fired at 1 per 0.5 s)* | **10 s** | **Unlimited reloads** on open water |

---

### 2. Vehicles & Aircraft (Battle Cards)
Mobile combat vehicles do not consume Safe Zone ammo slots; instead, each follows its own field-reload or off-map rearming cycle.

| Vehicle / Aircraft | Blast / Area Radius | Firing Pattern & Capacity | Reload / Rearm Time |
| :--- | :---: | :--- | :--- |
| **Tank (2 SP)** | **30 m** *(60 dmg/shell)* | 12-shell magazine (1 shell per 2 s) + track crush | **15 s on-site reload** (reloads where it stands, unlimited times) |
| **Gunship (3 SP)** | **35 m** *(per missile)* | 12-missile salvos every **6 s** during a 60 s orbit | **6 s** between salvos; flies off-map for **30 s** to rearm after 60 s |
| **Helicopter (2 SP)** | **0 m** *(single-target gatling)* | 50 shots/s across starting mag + 3 internal reloads | Flies off-map for **30 s** to rearm once dry, then returns |
| **APC (3 SP)** | **0 m** *(4 machine guns)* | Fires continuously while patrolling/pursuing | Drives to an intact Safe Zone for **10 s** to rearm when empty |
| **Bulldozer (3 SP)** | **5 m** *(crush width)* | Physical ramming at 30 m/s | **No reload** (continuous until destroyed) |
| **Security Bus / Medivac** | **0 m** *(unarmed transports)* | 400 seats (Bus) / 200 seats (Medivac) | **No reload** (continuous shuttle runs) |

---

### 3. Airstrikes, Explosives, Traps & Special Buildings
These weapons and environmental hazards are single-use per charge or detonation rather than magazine-fed.

| Weapon / Hazard | Blast / Effect Radius | Fuse / Impact Delay | Uses & Reload / Cooldown Behavior |
| :--- | :---: | :---: | :--- |
| **Nuke (15 SP)** | **1,980 m** | 45 s impact delay | **1 use** per level (single-use superweapon) |
| **Fuel Building** *(Gas/Chemical)* | **55 m + 4 m/m width** *(max **350 m**)* | 0.5 s fuse on blast/fire hit | **1 detonation** per building (100 HP damage to all targets/bridges) |
| **Gas Bomb (1 SP)** | **350 m** *(60 s stun cloud)* | 10 s arrival | **1 use** per level |
| **C4 ($500)** | **160 m** *(200 dmg)* | Manual Detonate *(after 15 s)* | **1 detonation** per placed charge |
| **Airstrike (2 SP)** | **140 m** *(per bomb; 6 bombs)* | 15 s arrival | **1 pass** per level |
| **Mine Field ($15)** | **65 m** *(40 dmg)* | 3 s fuse *(3 m trigger)* | **1 detonation** per placed mine (immune to fire) |
| **Cruise Missile (2 SP)** | **56 m** *(100 dmg)* | 2.5 s impact | **4 charges** per level |
| **Fire Bomb (1 SP)** | **48 m** *(per bomb; 30 bombs, 40 s burn)* | 12 s arrival | **1 pass** per level |
| **Chemical Mine ($10)** | **45 m** *(8 s stun cloud)* | 3 s fuse *(3 m trigger)* | **1 detonation** per placed mine |
| **Napalm Drum ($100)** | **40 m** *(20 s burn)* | Manual Detonate | **1 detonation** per placed drum |
| **Cluster Bomb (2 SP)** | **22 m** *(per bomb; 72 bombs)* | 12 s arrival | **1 pass** per level |
| **The Cure (5 SP)** | **20 m** *(10 s cloud, 5 m spread)* | 12 s arrival | **1 use** per level |
| **Oil Slick / Spike Strip** | **4 × 4 m per cell** *(no blast)* | Instant on ignition / contact | **1 burn (12 s)** for Oil Slick / **Persistent** 40% slow for Spike Strip |

---

### Key Reload & Cooldown Modifiers
* **Armory · Supply (Special Building):** Enclosing an Armory building inside a Safe Zone and selecting **Supply** boosts reload speed by **+30%** (**+15%** per extra overlapping Supply building) within **600–1,500 m** for all planning-phase guns and artillery.
* **Outside-Zone Penalty:** Any building-mounted gun placed outside a populated Safe Zone suffers a **+12-second delay** before firing its first shot after pressing `READY`, in addition to losing unlimited reloads.
* **Recharging Arsenal (Mutator):** In Free Play, enabling the **Recharging Arsenal** mutator allows spent battle cards (such as Airstrikes, Cruise Missiles, and Bombs) to regain their charges automatically once their cooldown timer finishes.
