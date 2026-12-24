# Blind spots and firing blackouts (sg, 2026-12-24; newest, wins)

In **Zombie Defense**, every weapon and vehicle has specific spatial blind spots, line-of-sight rules, or temporary firing blackouts where it cannot engage targets.

---

### 1. Inner Blind Spots (Minimum-Range Dead Zones)

Artillery, naval guns, snipers, and tanks cannot depress their barrels steeply enough to hit targets right beside them. Any zombie that slips inside a unit's minimum range passes underneath its firing arc untouched:

| Unit | Inner Blind Spot (Cannot Shoot) | Active Firing Range | Tactical Implication |
| :--- | :---: | :---: | :--- |
| **Howitzer** | **`0 – 500 m`** | `500 – 6,500 m` | Largest blind spot in the game; place deep behind inner walls or on distant rooftops. |
| **Battleship** | **`0 – 200 m`** *(from midship)* | `200 – 1,400 m` | Cannot shell shorelines or bridges within 200 m of its hull; moor further offshore. |
| **MLRS** | **`0 – 200 m`** | `200 – 900 m` *(+ roof height)* | Requires close-range Garrisons or Turrets to defend its own perimeter wall. |
| **Mortar / Fire / Gas Mortar** | **`0 – 160 m`** | `160 – 600 m` *(+ roof height)* | Cannot hit zombies chewing on walls within 160 m of its building. |
| **Sniper** | **`0 – 50 m` + `1 m` per meter of roof height** | `50 – 400 m` *(+ `4.7 m/m` height)* | Skyscrapers extend outer reach (up to 450 m roof height) but create a huge blind zone at the building's base (e.g., a 162 m tower has a `212 m` blind spot). |
| **Tank (2 SP)** | **`0 – 30 m`** *(main cannon)* | `30 – 220 m` | Main cannon cannot fire inside 30 m, though the Tank still crushes zombies at `0 m` by driving over them. |

---

### 2. Directional Cones & Line-of-Sight Obstructions

Unlike 360° rooftop guns, directional and line-of-sight weapons have strict geometric zones they cannot cover:

* **Sniper (`30°` Firing Cone):** Can only shoot inside a narrow **`30°` wedge** aimed during planning (`Shift + Right-Click`). Everything outside that cone is a blind spot. Re-aiming a Sniper mid-battle triggers a **7-second firing blackout** while the cone rotates to the new angle.
* **Railgun (`10°` Firing Cone & Building Walls):** Acquires targets only inside a **`10°` cone** up to **`420 m`**, and fires flat ground-level bolts that are physically stopped by **buildings**. It cannot shoot over or through city blocks—any alley or street behind a building is completely shielded from it.
* **Gunship (`390 m` Orbit Circle):** Only fires missile salvos at zombies inside its designated **`390 m` target circle**; hordes outside that ring are ignored until the Gunship is redeployed.

---

### 3. Placement Restrictions & Outer Range Ceilings

* **Battleship Water Footprint (`150 × 18 m`):** Can only be moored in open water wide enough to fit its `150 × 18 m` hull. It cannot be placed in narrow canals, small ponds, or on land, and cannot shoot past **`1,400 m`** unless boosted by an enclosed **Civic · Radio Tower** (`+50%` reach, or `+25%` per extra overlapping tower).
* **Short-Range Perimeter Guns (`0 m` inner blind spot, tight outer ceiling):**
  * **Turret (`5`):** Has no inner blind spot (`0 m`), but cannot shoot anything beyond **`75 m`** (unaffected by roof height or building size).
  * **Garrison (`1`):** Has no inner blind spot (`0 m`), but its outer reach scales strictly with building footprint width (`30 m` base + `2.625 m` per meter of width, capped at **`262.5 m`**). Placing a Garrison on a narrow building leaves nearby intersections out of reach.

---

### 4. Temporary & Conditional Firing Blackouts

Even when targets stand inside a unit's valid range, specific combat conditions prevent units from shooting:

* **12-Second Startup Delay:** Any building-mounted gun placed **outside** a populated Safe Zone (or inside an empty Safe Zone with 0 civilians)—as well as Battleships on open water—cannot fire for the first **`12 seconds`** after pressing `READY`.
* **Stun-Gas Clouds:** Friendly ground officers (Police, Paratroopers, Militia) standing inside a **Gas Mortar (`6 s`)**, **Chemical Mine (`8 s`)**, or **Gas Bomb (`60 s`)** cloud are frozen and stop shooting until the cloud clears.
* **Empty Magazines & Rearming Cycles:**
  * **Turrets** have **0 reloads** and stop shooting permanently once their single magazine (`1,000` rounds at Level 1) runs dry, even inside a Safe Zone.
  * **Weapons outside a populated Safe Zone** (or inside a Safe Zone whose wall has been breached) stop firing permanently once their fixed reload reserve runs out (`10` reloads for Garrisons, Snipers, and Railguns; `3` for Mortars and Howitzers; `2` for MLRS).
  * **Helicopters** stop shooting and fly off-map for **`30 s`** to rearm once dry; **Gunships** leave for **`30 s`** after every `60 s` on station; **APCs** drive back to an intact Safe Zone for **`10 s`** to rearm.
* **Seek & Destroy Garrison Conversion:** Using the **Seek & Destroy** battle card (2 SP) on a Garrison converts its crew into street-roaming Police officers, permanently disabling gunfire from that building.
