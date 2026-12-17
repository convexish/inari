//! Table geometry in logical units. The unzoomed window determines placement.
//! A pinch changes only the camera, never the number or positions of cards.
use super::{CARD_H, CARD_W, H, HAND_GAP, MAIN_X, OPP_Y, Rect, STRIP_GAP, Vec2, W, vec2};

const STRIP_H: f32 = STRIP_GAP + 18.;
const ROW_GAP: f32 = STRIP_H + 8.;
const CONTROLS_H: f32 = 6. + 158. + 8.;
const MIN_LOG_H: f32 = 108.;

pub(super) struct HandGrid {
    pub rows: usize,
    pub columns: usize,
    pub card: Vec2,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Layout {
    pub size: Vec2,
    pub middle: Rect,
    pub own_y: f32,
    pub hand: Rect,
    pub choices: Rect,
    pub comparison: Rect,
    pub tabs: Rect,
    pub log: Rect,
    pub popup: Rect,
    board_h: f32,
    wrapped: bool,
}

impl Layout {
    /// Use window points so a high-DPI display gets the same arrangement.
    pub fn new(window: Vec2) -> Self {
        let aspect = (window.x / window.y.max(1.)).clamp(0.4, 4.);
        // A full-width supply needs 1416 units even with every expansion.
        // Move the sidebar down beside the hand on smaller or taller screens.
        let compact = aspect < 1.7 || (window.x < 1500. && aspect < 1.88);
        let min_w = if compact { 1436. } else { 1798. };
        // On wide screens share extra space between the table and sidebar.
        // At least 838 units vertically leaves room for one full hand row.
        let w = if compact {
            min_w
        } else {
            W * (aspect * H / W).sqrt()
        }
        .max(min_w)
        .max(aspect * 838.);
        let h = w / aspect;
        let side_w = if compact {
            392.
        } else {
            (392. + (w - W) * 0.5).clamp(350., 580.).min(w - 1448.)
        };
        let left_w = w - side_w - 32.;
        let board_w = if compact { w - 20. } else { left_w };

        // Preserve the reference board at 1840 x 960. Split additional
        // height between the two boards and hand until card width limits it.
        let stacked = h >= 1250.;
        let table_bottom = if stacked { 1080. } else { h };
        let extra = (table_bottom - if compact { 838. } else { H }).max(0.);
        let single_h = (163. + extra * 0.25).min((board_w - 4. * 20.) / 5. * CARD_H / CARD_W);

        // Wrap only if all four rows and a hand of the same height fit
        // above the controls and log, with at least 15% larger board cards.
        let supply_h = 100.;
        let between_boards = STRIP_H + supply_h + 6.;
        let overhead = OPP_Y + between_boards + 3. * ROW_GAP + CONTROLS_H + 170.;
        let wrapped_h = ((h - overhead) / 5.).min((board_w - 2. * 24.) / 3. * CARD_H / CARD_W);
        let wrapped = wrapped_h >= single_h * 1.15;
        let (board_h, board_span) = if wrapped {
            (wrapped_h, 2. * wrapped_h + ROW_GAP)
        } else {
            (single_h, single_h)
        };
        let middle = Rect::new(MAIN_X, OPP_Y + board_span + STRIP_H, board_w, supply_h);
        let own_y = middle.bottom() + 6.;
        let hand_y = own_y + board_span + ROW_GAP;
        let table_bottom = if wrapped {
            hand_y + board_h + CONTROLS_H
        } else {
            table_bottom
        };
        let choices = Rect::new(MAIN_X, table_bottom - 166., left_w, 158.);
        let hand_w = if stacked { board_w } else { left_w };
        let hand = Rect::new(MAIN_X, hand_y, hand_w, choices.y - 6. - hand_y);

        // In a tall window let the log span the table under the controls.
        let side_x = choices.right() + 12.;
        let side_y = if stacked {
            choices.y + 13.
        } else if compact {
            hand.y
        } else {
            OPP_Y
        };
        let comparison = Rect::new(side_x, side_y, side_w, 132.);
        let tabs = if stacked {
            Rect::new(MAIN_X, table_bottom, board_w, 28.)
        } else {
            Rect::new(side_x, comparison.bottom() + 8., side_w, 28.)
        };
        let log_y = tabs.bottom() + 6.;
        let log = Rect::new(tabs.x, log_y, tabs.w, h - 8. - log_y);
        Self {
            size: vec2(w, h),
            middle,
            own_y,
            board_h,
            wrapped,
            hand,
            choices,
            comparison,
            tabs,
            log,
            popup: Rect::new(8., 46., w - 16., choices.y - 52.),
        }
    }

    /// In portrait, borrow space from the log only when it makes cards
    /// larger. Keep the boards fixed, even as the hand gains or loses rows.
    pub fn fit_hand(&mut self, count: usize) -> HandGrid {
        let available = self.hand.w - 16. + HAND_GAP; // scrollbar
        let columns = (available / (166. + HAND_GAP)).floor().max(1.) as usize;
        let portrait = self.size.y > self.size.x && count > 3;
        let mut rows = if count > columns { 2 } else { 1 };
        if rows == 2 && self.hand.h < 200. && !portrait {
            self.choices.y += 38.;
            self.choices.h -= 38.;
            self.hand.h += 38.;
        }
        let width = |rows: usize, per_row: usize, height: f32| {
            let row_h = (height + HAND_GAP) / rows as f32 - HAND_GAP;
            (available / per_row as f32 - HAND_GAP).min(row_h.min(self.board_h) * CARD_W / CARD_H)
        };
        let mut w = width(rows, count.clamp(1, columns), self.hand.h);
        if portrait {
            let height = self.hand.h + (self.log.h - MIN_LOG_H).max(0.);
            // Preserve the usual two rows' worth of cards before scrolling.
            // Spread them over up to four rows if that improves readability.
            let visible = count.min(2 * columns);
            for n in 2..=visible.div_ceil(3).min(4) {
                let candidate = width(n, visible.div_ceil(n), height);
                if candidate > w {
                    rows = n;
                    w = candidate;
                }
            }
        }
        let card = vec2(w, w * CARD_H / CARD_W);
        let used = rows as f32 * (card.y + HAND_GAP) - HAND_GAP;
        if portrait && used > self.hand.h {
            let extra = used - self.hand.h;
            self.hand.h = used;
            self.choices.y += extra;
            self.comparison.y += extra;
            self.popup.h += extra;
            self.tabs.y += extra;
            self.log.y += extra;
            self.log.h -= extra;
        }
        // When scrolling, count only complete columns of the chosen size.
        let columns = ((available + 0.005) / (w + HAND_GAP)).floor() as usize;
        HandGrid {
            rows,
            columns,
            card,
        }
    }

    pub fn board_rect(&self, artifacts: bool, slot: usize, y: f32) -> Rect {
        let slots = if artifacts { 6 } else { 5 };
        let columns = if self.wrapped { 3 } else { slots };
        let row = slot / columns;
        let column = slot % columns;
        let gaps = (columns - 1) as f32;
        let max_w = (self.middle.w - gaps * 17.) / columns as f32;
        let w = (self.board_h * CARD_W / CARD_H).min(max_w);
        let step = (self.middle.w - w) / gaps;
        // Center the two remaining colors when there's no display slot.
        let offset = if row == 1 && !artifacts { 0.5 } else { 0. };
        let x = MAIN_X + (column as f32 + offset) * step;
        let y = y + row as f32 * (self.board_h + ROW_GAP);
        Rect::new(x, y, w, w * CARD_H / CARD_W)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_window_keeps_the_original_table_and_small_hands_grow_in_place() {
        let mut layout = Layout::new(vec2(W, H));
        assert_eq!(layout.size, vec2(W, H));
        assert_eq!(layout.middle, Rect::new(10., 243., 1416., 100.));
        assert_eq!(layout.choices, Rect::new(10., 794., 1416., 158.));
        assert_eq!(layout.comparison, Rect::new(1438., 52., 392., 132.));
        let full = layout.fit_hand(16);
        assert_eq!((full.rows, full.columns), (2, 8));
        let small = layout.fit_hand(3);
        assert_eq!(small.rows, 1);
        assert!(small.card.x > full.card.x);
    }

    #[test]
    fn portrait_hands_take_space_from_the_log_one_row_at_a_time() {
        let base = Layout::new(vec2(390., 844.));
        for count in 1..=9 {
            let mut l = base;
            let grid = l.fit_hand(count);
            assert_eq!(grid.rows, count.div_ceil(3));
            assert_eq!(grid.columns, 3);
            assert!((grid.card.y - base.board_h).abs() < 0.01);
            assert_eq!(l.hand.y, base.hand.y);
            assert_eq!(l.log.h < base.log.h, count > 3);
            assert!((l.log.bottom() - base.log.bottom()).abs() < 0.01);
            assert!((l.choices.y - l.hand.bottom() - 6.).abs() < 0.01);
        }
        let mut large = base;
        let grid = large.fit_hand(30);
        assert_eq!((grid.rows, grid.columns), (4, 4));
        assert!(large.log.h < base.log.h);
    }

    #[test]
    fn compact_and_portrait_layouts_leave_both_boards_full_width() {
        let compact = Layout::new(vec2(1280., 800.));
        assert_eq!(compact.comparison.y, compact.hand.y);
        assert!(compact.middle.w > compact.hand.w);
        let portrait = Layout::new(vec2(800., 1200.));
        assert_eq!(portrait.log.w, portrait.middle.w);
        assert!(portrait.log.y > portrait.choices.bottom());
    }

    #[test]
    fn tall_windows_wrap_both_boards_in_the_same_order() {
        for size in [vec2(390., 844.), vec2(768., 1024.)] {
            let l = Layout::new(size);
            for artifacts in [false, true] {
                let card = |i| l.board_rect(artifacts, i, OPP_Y);
                assert_eq!(card(0).y, card(2).y);
                assert!(card(3).y > card(2).bottom() + STRIP_H);
                let last = if artifacts { 5 } else { 4 };
                assert_eq!(card(3).y, card(last).y);
                assert!((card(3).x + card(last).right() - l.size.x).abs() < 0.01);
                for i in 0..=last {
                    let own = l.board_rect(artifacts, i, l.own_y);
                    assert_eq!(own.x, card(i).x);
                    assert!((own.y - l.own_y - (card(i).y - OPP_Y)).abs() < 0.01);
                    assert!(own.w > l.middle.w / 5.);
                }
            }
        }
        for size in [vec2(844., 390.), vec2(1024., 768.), vec2(800., 800.)] {
            let l = Layout::new(size);
            assert_eq!(l.board_rect(true, 5, OPP_Y).y, OPP_Y);
        }
    }

    #[test]
    fn panels_cards_and_scrollbars_fit_throughout_resize() {
        for width in [390., 1024., 1499., 1500., 1920., 3440.] {
            for ratio in 40..=400 {
                let aspect = ratio as f32 / 100.;
                let l = Layout::new(vec2(width, width / aspect));
                assert!((l.size.x / l.size.y - aspect).abs() < 0.001);
                assert!(l.middle.w >= 1416.);
                assert!(l.log.h >= 108. - 0.01);
                assert!(l.popup.bottom() < l.choices.y);
                let panels = [l.middle, l.hand, l.choices, l.comparison, l.tabs, l.log];
                for (i, panel) in panels.iter().enumerate() {
                    assert!(panel.x >= 0. && panel.right() <= l.size.x);
                    assert!(panel.y >= OPP_Y && panel.bottom() <= l.size.y);
                    assert!(panels[..i].iter().all(|other| !panel.overlaps(other)));
                }
                for artifacts in [false, true] {
                    let last = if artifacts { 5 } else { 4 };
                    for (y, next) in [(OPP_Y, l.middle.y), (l.own_y, l.hand.y)] {
                        let mut previous = l.board_rect(artifacts, 0, y);
                        for i in 0..=last {
                            let card = l.board_rect(artifacts, i, y);
                            assert!(card.x >= MAIN_X && card.right() <= l.middle.right() + 0.01);
                            if i > 0 && card.y == previous.y {
                                assert!(card.x >= previous.right() + 8.);
                            } else if i > 0 {
                                assert!(card.y >= previous.bottom() + STRIP_H);
                            }
                            assert!(card.bottom() + STRIP_H <= next + 0.01);
                            previous = card;
                        }
                    }
                }
                for count in [0, 1, 3, 4, 5, 6, 7, 8, 9, 10, 12, 16, 30, 100] {
                    let mut fitted = l;
                    let HandGrid {
                        rows,
                        columns,
                        card,
                    } = fitted.fit_hand(count);
                    assert!(fitted.log.h >= MIN_LOG_H - 0.01);
                    assert!(fitted.hand.bottom() < fitted.choices.y);
                    assert!(fitted.popup.bottom() < fitted.choices.y);
                    assert!(fitted.log.bottom() <= l.size.y);
                    if count <= 3 {
                        assert_eq!(fitted.hand, l.hand);
                        assert_eq!(fitted.log, l.log);
                    } else if aspect < 1. {
                        assert!(fitted.comparison.bottom() < fitted.tabs.y);
                        assert!(fitted.choices.bottom() < fitted.tabs.y);
                    }
                    assert!(rows > 0 && columns > 0);
                    assert!(rows >= 2 || count <= columns);
                    let w = columns as f32 * (card.x + HAND_GAP) - HAND_GAP;
                    let h = rows as f32 * (card.y + HAND_GAP) - HAND_GAP;
                    assert!(w <= l.hand.w - 16. + 0.01);
                    assert!(h <= fitted.hand.h + 0.01);
                }
            }
        }
    }
}
