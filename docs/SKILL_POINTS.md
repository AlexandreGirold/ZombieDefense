# Skill points (sg, 2026-12-24)

In **Zombie Defense**, a stage's starting **Skill Points (SP)** are calculated from its **seeded starting civilian population**, governed by a **2 SP minimum floor**, a diminishing population curve, and a **+1 SP per-stage minimum step**.

### 1. The Four Rules Governing Starting SP

1. **Minimum Floor of 2 SP (`≤ ~18,500` Civilians):**
   Every stage starts with a floor of **2 SP**. Any opening map or small district with roughly 18,500 or fewer civilians receives **2 SP**—whether it holds 2,600 civilians or 18,300 civilians.
2. **Diminishing Population Scaling Curve (`> ~18,500` Civilians):**
   Above roughly 18,500–19,000 civilians, SP rises steadily with starting civilian count along a diminishing curve. Unlike Cash—which uses `$1,000 + $6,000 × Civilians / (Civilians + 15,000)` and plateaus just under `$7,000`—SP continues climbing into the 50+ range on massive metropolitan maps:
   * **20,000 – 75,000 civilians:** Gains roughly **1 SP per ~4,500–5,500 civilians**.
   * **100,000 – 220,000 civilians:** Gains roughly **1 SP per ~7,500–9,500 civilians**.
   * **450,000 – 500,000+ civilians:** Gains roughly **1 SP per ~13,000–17,000 civilians**.
3. **Zero Carryover & Guaranteed `+1 SP` Stage Progression:**
   * **Fresh Pool Each Stage:** Unspent SP never rolls over when you clear a stage; each stage calculates a fresh SP pool from its new total population.
   * **`+1 SP` Minimum Stage Rise:** In multi-stage campaigns and custom maps, each subsequent stage grants **at least +1 SP more** than the previous stage—even if expanding the outer boundary adds very few civilians (for example, expanding from 214,789 to 215,161 civilians still increases the grant from **31 SP** to **32 SP**).
4. **Difficulty, Mutator & Editor Modifiers:**
   * **Adaptive Difficulty:** Because Adaptive difficulty thins starting civilian crowds after consecutive losses (down to 20% of normal), reducing the seeded crowd also lowers the population-based SP calculation.
   * **No Safe Zones Mutator (`+25%`):** In Free Play, multiplies the stage's calculated SP grant by **1.25×**.
   * **Map Editor (`Stages` Tool):** Leaving stage budgets on **Auto** derives SP from the stage's playable land area and crowd density, though custom map creators can override it with a manual SP number.

---

### 2. Verified Population-to-SP Scaling Benchmarks

Comparing starting civilians against both starting Cash and starting SP illustrates how Cash flattens early while SP keeps scaling:

| Campaign Stage Benchmark | Starting Civilians | Starting Cash | Starting SP |
| :--- | :---: | :---: | :---: |
| **New York City — Stage 1** | 2,626 | $1,894 | **2 SP** |
| **San Francisco — Stage 1** | 6,188 | $2,752 | **2 SP** |
| **Boston — Stage 1** | 8,142 | $3,111 | **2 SP** |
| **Venice — Stage 1** | 18,339 | $4,300 | **2 SP** |
| **San Francisco — Stage 2** | 19,600 | $4,399 | **3 SP** |
| **Nuremberg — Stage 1** | 26,842 | $4,849 | **4 SP** |
| **Amsterdam — Stage 1** | 28,339 | $4,923 | **5 SP** |
| **Venice — Stage 2** | 41,043 | $5,394 | **8 SP** |
| **Paris — Stage 1** | 52,981 | $5,676 | **10 SP** |
| **Barcelona — Stage 1** | 54,941 | $5,713 | **11 SP** |
| **Amsterdam — Stage 2** | 61,143 | $5,818 | **12 SP** |
| **San Francisco — Stage 3** | 71,861 | $5,964 | **14 SP** |
| **Paris — Stage 2** | 122,591 | $6,346 | **21 SP** |
| **San Francisco — Stage 4** | 161,782 | $6,491 | **26 SP** |
| **Barcelona — Stage 2** | 183,154 | $6,546 | **28 SP** |
| **Venice — Stage 4** | 206,079 | $6,593 | **31 SP** |
| **Paris — Stage 4** | 215,161 | $6,609 | **32 SP** |
| **Barcelona — Stage 3** | 446,346 | $6,805 | **50 SP** |
| **Barcelona — Stage 4** | 497,291 | $6,824 | **53 SP** |

---

### 3. How SP Spending Is Calculated (`+10%` Level-Stacking Formula)

Once your stage SP pool is calculated, buying multiple levels of the same battle card in the **Loadout (`Tab`)** follows an escalating step formula:

$$\text{Next Level SP Cost} = \lfloor \text{Previous Level Cost} \times 1.10 \rfloor$$

* **Level 1** costs the card's listed base price (between **1 SP** and **15 SP**).
* **Each extra level** adds **+10%** over the previous level's cost (rounded down) and multiplies the card's total charges or deployed unit count by the level bought (for example, a 2 SP card costs `2 SP` at Level 1, `2 SP` at Level 2, `2 SP` at Level 3, and `2 SP` at Level 4 because `floor(2 × 1.1) = 2`, whereas a 10 SP allocation scales up once base cost reaches 10+).
