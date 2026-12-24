//! The loadout screen [Tab] and the hint that points at it, in the HUD's style.

use crate::sim::{Card, VKind, MAX_LEVEL};
use crate::ui::{button, panel, text, Button, DIM, INK};
use crate::{Action, App};
use macroquad::prelude::*;

const ROW: f32 = 34.0;

fn rect() -> Rect {
    let h = Card::ALL.len() as f32 * ROW + 120.0;
    Rect::new((screen_width() - 820.0) * 0.5, ((screen_height() - h) * 0.5).max(0.0), 820.0, h)
}

pub fn buttons(app: &App) -> Vec<Button> {
    let r = rect();
    let mut out = Vec::new();
    for (i, c) in Card::ALL.into_iter().enumerate() {
        let y = r.y + 62.0 + i as f32 * ROW;
        let g = &app.game;
        let price = if g.level(c) >= MAX_LEVEL { "max".into() } else { format!("{} SP", g.card_cost(c)) };
        out.push(button(r.x + 630.0, y, 34.0, ROW - 5.0, " -", "", Action::Sell(c), false));
        out.push(button(r.x + 674.0, y, 130.0, ROW - 5.0, "+ Buy", price, Action::Buy(c), g.sp >= g.card_cost(c)));
    }
    out.push(button(r.x + r.w - 196.0, r.y + r.h - 44.0, 180.0, 32.0, "[Tab] Close", "", Action::Loadout, true));
    out
}

pub fn screen(app: &App) {
    let (g, r) = (&app.game, rect());
    draw_rectangle(0.0, 0.0, screen_width(), screen_height(), Color::new(0.0, 0.0, 0.0, 0.55));
    panel(r);
    draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.0, GOLD);
    text("LOADOUT", r.x + 16.0, r.y + 32.0, 28.0, GOLD);
    text(&format!("{} SP LEFT", g.sp), r.x + 180.0, r.y + 32.0, 24.0, INK);
    text("bought cards can be refunded until READY", r.x + 400.0, r.y + 31.0, 17.0, DIM);
    for (i, c) in Card::ALL.into_iter().enumerate() {
        let y = r.y + 83.0 + i as f32 * ROW;
        let owned = g.level(c) > 0;
        text(c.name(), r.x + 16.0, y, 20.0, if owned { GOLD } else { INK });
        text(c.about(), r.x + 172.0, y, 17.0, DIM);
        if owned {
            let have = match c {
                Card::Paratroopers => format!("{} men", g.tune.para_officers * g.level(c) as u32),
                _ => format!("x{}", g.uses_left(c)),
            };
            text(&have, r.x + 540.0, y, 18.0, INK);
        }
    }
    text("Leftover points carry to the next stage.", r.x + 16.0, r.y + r.h - 22.0, 17.0, DIM);
}

/// "NEW: ..." while the player can afford a vehicle or troops and owns none.
pub fn hint(app: &App) -> Option<(Card, Rect)> {
    let g = &app.game;
    if app.hint_closed || !g.owned().is_empty() {
        return None;
    }
    let pick = [Card::Vehicle(VKind::Apc), Card::Vehicle(VKind::Tank), Card::Paratroopers].into_iter().find(|&c| g.card_cost(c) <= g.sp)?;
    Some((pick, Rect::new(8.0, 52.0, 330.0, 50.0)))
}

pub fn draw_hint(app: &App) {
    let Some((card, r)) = hint(app) else { return };
    panel(r);
    draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.0, GOLD);
    text(&format!("NEW: {}", card.name()), r.x + 8.0, r.y + 19.0, 18.0, GOLD);
    text(&format!("Buy {} in the LOADOUT (Tab)", card.name()), r.x + 8.0, r.y + 40.0, 18.0, INK);
}
