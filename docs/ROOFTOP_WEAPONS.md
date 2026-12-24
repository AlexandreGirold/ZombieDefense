# Rooftop weapons (sg, 2026-12-24; newest, wins over WEAPONS.md and SPEC.md)

In **Zombie Defense**, deploying weapons onto building roofs is separate from activating Special Building powers: Special Building abilities cost **$0** once enclosed in a Safe Zone, whereas mounting physical guns and artillery onto rooftops costs **Cash ($)** during the Planning Phase (`Click` mode or `Drag-Paint` mode). You can place weapons on standard city buildings or on Special Buildings—and if a Special Building has a single-roof buff (*Trade · Reduced Cost*, *Armory · Speed*, or *Armory · Range*), that bonus applies directly to the weapon stationed on its roof.

---

### 1. Inside vs. Outside a Populated Safe Zone (The `+20%` Surcharge & Combat Penalties)

A building counts as **inside** a Safe Zone when the **center point of its footprint** sits within your Safe Zone walls. Dragging a wall corner across an already-placed weapon automatically refunds or charges the 20% difference during planning. However, to get full Safe Zone benefits, the zone must also be **populated** (containing at least **1 civilian**) and **intact** (unbreached):

| Placement Condition | Placement Price | First-Shot Delay at `READY` | Ammunition & Reload Rule |
| :--- | :---: | :---: | :--- |
| **Inside a Populated Safe Zone** | **`1.0×` base price** | **`0 s` extra** (fires immediately) | **Unlimited reloads** while the zone stays intact and populated (except Turrets) |
| **Outside Every Safe Zone** | **`1.2×` base price (`+20%`)** | **`+12 s` setup delay** | **Fixed reload cap** (`10` for guns, `3` for mortars/howitzers, `2` for MLRS, `0` for Turrets) |
| **Inside an Empty Safe Zone** | **`1.0×` base price** | **`+12 s` setup delay** | **Fixed reload cap** (no infinite ammo until civilians enter) |

* **Breach Consequence:** If zombies break any wall segment of a Safe Zone mid-battle, every weapon inside immediately loses unlimited reloads and drops to its fixed outside reload allowance.

---

### 2. Why Prices & Ranges Vary: Footprint Width, Roof Height & `+` Escalation

Three distinct math rules govern why some rooftop weapons have a price range (`$15–$225`), some have a `+` sign (`$75+`, `$400+`), and others stay flat-priced:

1. **Building Footprint Width (`$15–$225` Garrison Formula):**
   Garrisons are the only weapon whose price scales with building size. The engine takes the square root of the building's footprint in square meters as its **width** ($\text{Width} = \sqrt{\text{Area m}^2}$):
   * **Inside Price:** `$15 base + $2.25 per meter of width`, capped at **`$225`** (`$18–$270` outside with the `+20%` surcharge).
   * **Reach:** `30 m base + 2.625 m per meter of width`, capped at **`262.5 m`**.
   * **Why Small Buildings Win:** Every Garrison has identical damage (`5`), fire rate (`20/s`), and magazine size (`180`) regardless of building size. Placing multiple Garrisons on small buildings along a perimeter yields far more total firepower per dollar than paying `$200+` for a single massive building.
2. **Roof Height (`V` — Height View) Extends Reach at Zero Extra Cost:**
   Pressing **`V`** shades taller buildings darker blue. Taller roofs extend outer range without increasing placement price on three weapon families:
   * **Sniper (`$50`):** Adds **`+4.7 m` of outer reach** and **`+1 m` of inner blind spot** per meter of roof height (up to 450 m roof height).
   * **Mortar, Fire Mortar, Gas Mortar & MLRS:** Adds **`+2 m` of outer reach** per meter of roof height (up to 150 m roof height).
   * **Turret, Railgun & Howitzer:** Roof height adds **zero extra range**—place them on convenient low roofs near choke points or safely behind inner walls.
3. **Per-Copy Escalation (`$75+` Mortars & `$400+` Howitzers):**
   Garrisons (for a given building size), Snipers, Turrets, Railguns, Fire Mortars, Gas Mortars, and MLRS keep a flat base price no matter how many you build. In contrast:
   * **Mortar (`$75+`):** Each Mortar already on the map adds **`+$1`** to the next Mortar (`$75`, `$76`, `$77`...).
   * **Howitzer (`$400+`):** Each Howitzer already on the map adds **`+$200`** to the next Howitzer (`$400`, `$600`, `$800`...).
4. **Trade Building Discounts:**
   * **Trade · Budget (Area):** Enclosing a Trade building inside a Safe Zone cuts placement cost by **20%** within `300–750 m` for all rooftop weapons, mines, C4, and Battleships.
   * **Trade · Reduced Cost (Single Roof):** Mounting a weapon directly on that Trade building cuts both its placement price and its upgrade prices by **60%**—ideal for a Howitzer or Level 4 Sniper.

---

### 3. Complete Breakdown of All 9 Rooftop Weapons

| Weapon & Hotkey | Inside Price | Outside Price (`+20%`) | Core Combat Stats | Range & Roof Height Scaling | Reloads & Level 2–4 Upgrades (`F`) |
| :--- | :---: | :---: | :--- | :--- | :--- |
| **Garrison (`1`)** | **`$15–$225`** | **`$18–$270`** | `5` dmg · `20/s` fire rate · single-target | `30–262.5 m` (scales with footprint width) | `180` mag · `6 s` reload (`10` outside)<br>**Upgrades (`½` base quote/lv):** `3× / 6× / 12×` mag |
| **Sniper (`3`)** | **`$50`** | **`$60`** | `80` dmg · `2.5/s` · pierces armor · targets mutants first | `50–400 m` (`30°` cone) + **`4.7 m/m`** height (`+1 m/m` blind spot) | `20` mag · `5 s` reload (`10` outside)<br>**Upgrades (`$100/$150/$300`):** `1.73× / 2.45× / 3.46×` reach |
| **Mortar (`2`)** | **`$75+`**<br>*(+$1/copy)* | **`$90+`** | `10` splash dmg · `5/min` · `40 m` blast radius | `160–600 m` + **`2 m/m`** height (up to 150 m) | `4` mag · `20 s` reload (`3` outside)<br>**Upgrades (`$150/$225/$450`):** `30 / 60 / 120` dmg |
| **Turret (`5`)** | **`$90`** | **`$108`** | `4` dmg · `100/s` burst · single-target | `75 m` fixed (no height/width bonus) | `1,000` mag · **`0` reloads ever**<br>**Upgrades (`$180/$270/$540`):** `3k / 6k / 12k` mag |
| **Gas Mortar** | **`$90`** | **`$108`** | `50 m` stun cloud (`6 s` freeze) · `5/min` | `160–600 m` + **`2 m/m`** height (up to 150 m) | `4` mag · `20 s` reload (`3` outside)<br>**Upgrades (`$180/$270/$540`):** `12 / 24 / 48` mag |
| **Railgun** | **`$100`** | **`$120`** | `10` dmg · `1/s` · pierces full line until hitting wall/edge | `420 m` fixed (`10°` aim cone) | `1` mag · `12 s` reload (`10` outside)<br>**Upgrades (`$200/$300/$600`):** `3 / 6 / 12` mag |
| **Fire Mortar** | **`$120`** | **`$144`** | Ignites `20 m` patch (`8 s` burn) · spreads to parks | `160–600 m` + **`2 m/m`** height (up to 150 m) | `4` mag · `20 s` reload (`3` outside)<br>**Upgrades (`$240/$360/$720`):** `12 / 24 / 48` mag |
| **MLRS** | **`$200`** | **`$240`** | `10` dmg/rocket · `22 m` blast (`18 m` scatter) · `4/s` | `200–900 m` + **`2 m/m`** height (up to 150 m) | `12` mag · `60 s` reload (`2` outside)<br>**Upgrades (`$400/$600/$1,200`):** `30 / 60 / 120` dmg |
| **Howitzer** | **`$400+`**<br>*(+$200/copy)* | **`$480+`** | `50` dmg · `4/min` · `140 m` blast · collapses buildings | `500–6,500 m` fixed (`4 s` flight, no height bonus) | `2` mag · `30 s` reload (`3` outside)<br>**Upgrades (`$800/$1,200/$2,400`):** `150 / 300 / 600` dmg |

---

### 4. Practical Placement Rules

* **Keep Reloading Guns Inside Populated Safe Zones:** Paying `+20%` outside a Safe Zone is usually only worthwhile for **Turrets** (which never reload anyway) or temporary forward Garrisons guarding a bridge choke point.
* **Match Building Geometry to the Weapon:**
  * Put **Garrisons** on **small, low buildings** right beside walls and gates to cover Mortar blind spots cheaply.
  * Put **Snipers**, **Mortars**, **Fire/Gas Mortars**, and **MLRS** on the **tallest roofs (`V`)** inside your Safe Zone to maximize range.
  * Aim **Snipers** and **Railguns** (`Shift + Right-Click` during planning) down straight avenues and river bridges where hordes march single-file.
  * Place **Howitzers** far back inside Safe Zones (ideally on a *Trade · Reduced Cost* roof) so hordes never slip inside their `500 m` inner blind spot, and keep their `140 m` blasts away from explosive **Fuel** stations (`C` view).
