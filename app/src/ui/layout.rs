//! Table geometry in logical units. The unzoomed window determines placement.
//! A pinch changes only the camera, never the number or positions of cards.
use super::{CARD_H, CARD_W, H, HAND_GAP, MAIN_X, OPP_Y, Rect, STRIP_GAP, Vec2, W, vec2};

const MOBILE_GAP: f32 = 24.;
const SIDE_GAP: f32 = 10.;
const BADGE_W: f32 = 34.;
pub(super) const DECK_TAB_H: f32 = 34.;
const SUPPLY_H: f32 = 100.;
const SUMMARY_H: f32 = 80.;
const SUMMARY_GAP: f32 = 4.;
const MOBILE_MIN_LOG: f32 = 64.;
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
    pub opp_y: f32,
    pub middle: Rect,
    pub own_y: f32,
    pub hand: Rect,
    pub choices: Rect,
    /// Narrow screens put the comparison icons directly in each player row.
    pub comparison: Option<Rect>,
    pub tabs: Rect,
    pub log: Rect,
    pub popup: Rect,
    pub side_badges: bool,
    board_h: f32,
    wrapped: bool,
}

impl Layout {
    /// Use window points so a high-DPI display gets the same arrangement.
    pub fn new(window: Vec2, deck_sets: usize) -> Self {
        let aspect = (window.x / window.y.max(1.)).clamp(0.4, 4.);
        if window.x < 1024. || window.y < 600. {
            return Self::mobile_table(window, aspect, deck_sets);
        }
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
            opp_y: OPP_Y,
            side_badges: false,
            middle,
            own_y,
            board_h,
            wrapped,
            hand,
            choices,
            comparison: Some(comparison),
            tabs,
            log,
            popup: Rect::new(8., 46., w - 16., choices.y - 52.),
        }
    }

    /// Start with one hand row. fit_hand allocates more once the hand is known.
    /// The log opens from the bar on phones and also fits inline on tablets.
    fn mobile_table(window: Vec2, aspect: f32, deck_sets: usize) -> Self {
        let supply_h = SUPPLY_H + if deck_sets > 1 { DECK_TAB_H } else { 0. };
        if aspect >= 1. {
            return Self::landscape(aspect, supply_h);
        }
        let middle_h = supply_h + 2. * (SUMMARY_H + SUMMARY_GAP);
        let w = (window.x * 1.15).max(548.).max(1024. * aspect);
        let h = w / aspect;
        let opp_y = 80.;
        let width = w - 2. * MAIN_X;
        let choices_h = 54.;
        let room = h - opp_y - middle_h - 6. - choices_h - 6. - 8.;

        // Three columns per board. On shorter phones, use the otherwise
        // empty horizontal space beside each card for its stack controls.
        let max_w = (width - 20.) / 3.;
        let below = (room - 4. * MOBILE_GAP) / 5.;
        let side_badges = below * CARD_W / CARD_H < max_w - BADGE_W;
        let gap = if side_badges { SIDE_GAP } else { MOBILE_GAP };
        let card_w = if side_badges { max_w - BADGE_W } else { max_w };
        let board_h = ((room - 4. * gap) / 5.).min(card_w * CARD_H / CARD_W);
        let span = 2. * (board_h + gap);
        let middle = Rect::new(MAIN_X, opp_y + span, width, middle_h);
        let own_y = middle.bottom() + 6.;
        let hand_h = (room - 2. * span).min((width - 16. - 2. * HAND_GAP) / 3. * CARD_H / CARD_W);
        let hand = Rect::new(MAIN_X, own_y + span, width, hand_h);
        let choices = Rect::new(MAIN_X, hand.bottom() + 6., width, choices_h);
        let popup = Rect::new(8., opp_y - 4., w - 16., choices.y - opp_y - 2.);
        let tabs_y = choices.bottom() + 8.;
        let log_h = h - tabs_y - 36. - 6. - 8.;
        let (tabs, log) = if log_h >= MOBILE_MIN_LOG {
            (
                Rect::new(MAIN_X, tabs_y, width, 36.),
                Rect::new(MAIN_X, tabs_y + 42., width, log_h),
            )
        } else {
            (Rect::default(), Rect::default())
        };
        Self {
            size: vec2(w, h),
            opp_y,
            middle,
            own_y,
            board_h,
            side_badges,
            wrapped: true,
            hand,
            choices,
            comparison: None,
            tabs,
            log,
            popup,
        }
    }

    // Each board shares a row with its player summary. The supply needs
    // more width than the summaries, so it sits beside the hand below them.
    fn landscape(aspect: f32, supply_h: f32) -> Self {
        let w = (590. * aspect).max(1172.);
        let h = w / aspect;
        let opp_y = 48.;
        let hand_h = (h * 0.33).max(supply_h + 60.);
        let hand_y = h - hand_h - 8.;
        let span = (hand_y - opp_y) / 2.;
        let own_y = opp_y + span;
        let middle = Rect::new(w - MAIN_X - 510., hand_y, 510., supply_h);
        let hand = Rect::new(MAIN_X, hand_y, middle.x - 2. * MAIN_X, hand_h);
        let choices = Rect::new(middle.x, middle.bottom() + 6., middle.w, 54.);
        Self {
            size: vec2(w, h),
            opp_y,
            middle,
            own_y,
            hand,
            choices,
            comparison: None,
            tabs: Rect::default(),
            log: Rect::default(),
            popup: Rect::new(MAIN_X, opp_y, w - 2. * MAIN_X, choices.y - opp_y - 6.),
            side_badges: false,
            board_h: span - MOBILE_GAP - 5.,
            wrapped: false,
        }
    }

    pub fn mobile_landscape(&self) -> bool {
        self.mobile() && !self.wrapped
    }

    pub fn mobile_summary(&self, own: bool) -> Rect {
        if self.mobile_landscape() {
            // Leave six 44-unit zone columns plus the summary's side padding.
            let w = (self.size.x * 0.20).max(6. * 44. + 8.);
            let y = if own { self.own_y } else { self.opp_y };
            Rect::new(self.size.x - MAIN_X - w, y, w, self.own_y - self.opp_y - 7.)
        } else {
            let y = if own {
                self.middle.bottom() - SUMMARY_H
            } else {
                self.middle.y
            };
            Rect::new(self.middle.x, y, self.middle.w, SUMMARY_H)
        }
    }

    pub fn mobile_supply(&self) -> Rect {
        let mut r = self.middle;
        if self.wrapped {
            r.y += SUMMARY_H + SUMMARY_GAP;
            r.h -= 2. * (SUMMARY_H + SUMMARY_GAP);
        }
        r
    }

    pub fn mobile(&self) -> bool {
        self.comparison.is_none()
    }

    /// Let large hands use a second row before scrolling. Prefer spare log
    /// space, then the extra header row and a little height from each board.
    pub fn fit_hand(&mut self, count: usize, compact_header: bool) -> HandGrid {
        let available = self.hand.w - 16. + HAND_GAP; // scrollbar
        if self.mobile_landscape() {
            // Keep two rows available without moving either board as cards are drawn.
            let rows = if count > 5 { 2 } else { 1 };
            let height = (self.hand.h + HAND_GAP) / rows as f32 - HAND_GAP;
            let width = (height * CARD_W / CARD_H)
                .min(available / count.clamp(1, 5) as f32 - HAND_GAP)
                .min(194.);
            return HandGrid {
                rows,
                columns: ((available + 0.005) / (width + HAND_GAP)).floor() as usize,
                card: vec2(width, width * CARD_H / CARD_W),
            };
        }
        if self.mobile() {
            let max_h = self.hand.h;
            let columns =
                ((available + 0.005) / (max_h * CARD_W / CARD_H + HAND_GAP)).floor() as usize;
            // If an extra row fits below the hand, borrow that space from
            // the log before resorting to scrolling.
            let spare = (self.log.h - MOBILE_MIN_LOG).max(0.);
            let capacity = 1 + (spare / (max_h + HAND_GAP)).floor() as usize;
            if count > columns && capacity == 1 {
                let header = if compact_header { self.opp_y - 48. } else { 0. };
                // Line up with the board for hands of up to six. For larger
                // hands leave room for at least four cards per row.
                let target = if count <= 6 { 3. } else { 4. };
                let max_card_h = (available / target - HAND_GAP) * CARD_H / CARD_W;
                // The full-width boards may have reached their width limit,
                // leaving unused space below the compact action bar.
                let below = if self.log.h == 0. {
                    (self.size.y - self.choices.bottom() - 8.).max(0.)
                } else {
                    0.
                };
                let height =
                    max_card_h.min((4. * self.board_h + max_h + header + below - HAND_GAP) / 6.);
                let extra = (height * 2. + HAND_GAP - max_h).max(0.);
                let saved = header.min(extra);
                let shift = below.min(extra - saved);
                let trim = (extra - saved - shift) / 4.;
                self.opp_y -= saved;
                self.middle.y -= saved + 2. * trim;
                self.popup.y -= saved;
                self.popup.h += saved + shift;
                self.choices.y += shift;
                self.board_h -= trim;
                self.own_y -= saved + 2. * trim;
                self.hand.y -= extra - shift;
                self.hand.h += extra;
                let card = vec2(height * CARD_W / CARD_H, height);
                return HandGrid {
                    rows: 2,
                    columns: ((available + 0.005) / (card.x + HAND_GAP)).floor() as usize,
                    card,
                };
            }
            let rows = count.max(1).div_ceil(columns).min(capacity);
            let extra = (max_h + HAND_GAP) * (rows - 1) as f32;
            self.choices.y += extra;
            self.popup.h += extra;
            self.hand.h += extra;
            self.tabs.y += extra;
            self.log.y += extra;
            self.log.h -= extra;
            return HandGrid {
                rows,
                columns,
                card: vec2(max_h * CARD_W / CARD_H, max_h),
            };
        }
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
            if let Some(r) = &mut self.comparison {
                r.y += extra;
            }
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
        let gap = if self.mobile() { 10. } else { 17. };
        let width = if self.mobile_landscape() {
            self.mobile_summary(false).x - 2. * MAIN_X
        } else if self.mobile() {
            self.hand.w
        } else {
            self.middle.w
        };
        let width = if self.side_badges {
            width - BADGE_W
        } else {
            width
        };
        let max_w = (width - gaps * gap) / columns as f32;
        let w = (self.board_h * CARD_W / CARD_H).min(max_w);
        let step = (width - w) / gaps;
        // Center the two remaining colors when there's no display slot.
        let offset = if row == 1 && !artifacts { 0.5 } else { 0. };
        let x = MAIN_X + (column as f32 + offset) * step;
        let gap = if self.side_badges {
            SIDE_GAP
        } else if self.mobile() {
            MOBILE_GAP
        } else {
            ROW_GAP
        };
        let y = if self.mobile_landscape() {
            y + (self.board_h - w * CARD_H / CARD_W) / 2.
        } else {
            y + row as f32 * (self.board_h + gap)
        };
        Rect::new(x, y, w, w * CARD_H / CARD_W)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_window_keeps_the_original_table_and_small_hands_grow_in_place() {
        let mut layout = Layout::new(vec2(W, H), 6);
        assert_eq!(layout.size, vec2(W, H));
        assert_eq!(layout.middle, Rect::new(10., 243., 1416., 100.));
        assert_eq!(layout.choices, Rect::new(10., 794., 1416., 158.));
        assert_eq!(
            layout.comparison.unwrap(),
            Rect::new(1438., 52., 392., 132.)
        );
        let full = layout.fit_hand(16, true);
        assert_eq!((full.rows, full.columns), (2, 8));
        let small = layout.fit_hand(3, true);
        assert_eq!(small.rows, 1);
        assert!(small.card.x > full.card.x);
    }

    #[test]
    fn portrait_hands_take_space_from_the_log_one_row_at_a_time() {
        let base = Layout::new(vec2(1080., 2337.), 6);
        for count in 1..=9 {
            let mut l = base;
            let grid = l.fit_hand(count, true);
            assert_eq!(grid.rows, count.div_ceil(3));
            assert_eq!(grid.columns, 3);
            assert!((grid.card.y - base.board_h).abs() < 0.01);
            assert_eq!(l.hand.y, base.hand.y);
            assert_eq!(l.log.h < base.log.h, count > 3);
            assert!((l.log.bottom() - base.log.bottom()).abs() < 0.01);
            assert!((l.choices.y - l.hand.bottom() - 6.).abs() < 0.01);
        }
        let mut large = base;
        let grid = large.fit_hand(30, true);
        assert_eq!((grid.rows, grid.columns), (4, 4));
        assert!(large.log.h < base.log.h);
    }

    #[test]
    fn compact_and_portrait_layouts_leave_both_boards_full_width() {
        let compact = Layout::new(vec2(1280., 800.), 6);
        assert_eq!(compact.comparison.unwrap().y, compact.hand.y);
        assert!(compact.middle.w > compact.hand.w);
        let portrait = Layout::new(vec2(800., 1200.), 6);
        assert_eq!(portrait.hand.w, portrait.middle.w);
        assert!(portrait.choices.y > portrait.hand.bottom());
    }

    #[test]
    fn tall_windows_wrap_both_boards_in_the_same_order() {
        for size in [vec2(390., 844.), vec2(768., 1280.)] {
            let l = Layout::new(size, 6);
            for artifacts in [false, true] {
                let card = |i| l.board_rect(artifacts, i, l.opp_y);
                assert_eq!(card(0).y, card(2).y);
                assert!(card(3).y >= card(2).bottom() + if l.side_badges { 9. } else { 20. });
                let last = if artifacts { 5 } else { 4 };
                assert_eq!(card(3).y, card(last).y);
                let badge = if l.side_badges { BADGE_W } else { 0. };
                assert!((card(3).x + card(last).right() + badge - l.size.x).abs() < 0.01);
                for i in 0..=last {
                    let own = l.board_rect(artifacts, i, l.own_y);
                    assert_eq!(own.x, card(i).x);
                    assert!((own.y - l.own_y - (card(i).y - l.opp_y)).abs() < 0.01);
                    assert!(own.w > l.middle.w / 5.);
                }
            }
        }
        for size in [vec2(1366., 768.), vec2(1024., 768.), vec2(W, H)] {
            let l = Layout::new(size, 6);
            assert_eq!(l.board_rect(true, 5, l.opp_y).y, l.opp_y);
        }
    }

    #[test]
    fn portrait_phones_give_both_boards_three_columns_and_keep_the_supply_readable() {
        for size in [
            vec2(320., 568.),
            vec2(360., 640.),
            vec2(390., 844.),
            vec2(430., 932.),
            vec2(768., 1024.),
        ] {
            let layout = Layout::new(size, 6);
            assert!(layout.mobile());
            let scale = size.x / layout.size.x;
            assert!(layout.board_rect(true, 3, layout.opp_y).y > layout.opp_y);
            let card_w = layout.board_rect(true, 0, layout.opp_y).w * scale;
            assert!(card_w >= 70., "{size:?}: {card_w}");
            if size == vec2(390., 844.) {
                assert!(card_w >= 110.);
                assert_eq!(layout.log.h, 0.);
            }
            assert!(layout.middle.h * scale >= 160.);
            assert!(layout.middle.w >= 490.);
            assert_eq!(layout.middle.w, layout.choices.w);
            assert!(layout.middle.bottom() < layout.own_y);
        }
    }

    #[test]
    fn landscape_phone_gives_six_board_cards_room_beside_the_summary() {
        // Playable area after the phone's landscape safe insets.
        let size = vec2(1189., 503.);
        let layout = Layout::new(size, 6);
        let scale = size.x / layout.size.x;
        for own in [false, true] {
            let summary = layout.mobile_summary(own);
            let card = layout.board_rect(true, 0, summary.y);
            assert!(card.w * scale >= 147.);
            assert!(card.bottom() + 24. <= summary.bottom());
            assert!(layout.board_rect(true, 5, summary.y).right() < summary.x);
        }
    }

    #[test]
    fn landscape_boards_keep_one_row_beside_their_summaries_as_the_hand_grows() {
        for size in [
            vec2(568., 320.),
            vec2(640., 360.),
            vec2(844., 390.),
            vec2(932., 430.),
            vec2(900., 700.),
        ] {
            for sets in [1, 2, 6] {
                let mut l = Layout::new(size, sets);
                assert!(l.mobile_landscape());
                let supply = l.mobile_supply();
                assert!(supply.w >= 490. && supply.x > l.hand.right());
                assert_eq!(supply.x, l.choices.x);
                assert!(supply.bottom() < l.choices.y);
                for own in [false, true] {
                    let summary = l.mobile_summary(own);
                    assert!(summary.bottom() < if own { l.hand.y } else { l.own_y });
                    assert!((summary.w - 8.) / 6. >= 44. && summary.h >= 126.);
                    for artifacts in [false, true] {
                        let last = if artifacts { 5 } else { 4 };
                        let first = l.board_rect(artifacts, 0, summary.y);
                        assert!(first.y >= summary.y);
                        if size == vec2(844., 390.) {
                            assert!(
                                first.w * size.x / l.size.x >= if artifacts { 101. } else { 123. }
                            );
                        }
                        for i in 0..=last {
                            let card = l.board_rect(artifacts, i, summary.y);
                            assert_eq!(card.y, first.y);
                            assert!(card.right() < summary.x);
                        }
                    }
                }
                let before = l.board_rect(true, 5, l.own_y);
                for count in [1, 5, 6, 10, 20] {
                    let grid = l.fit_hand(count, true);
                    assert_eq!(grid.rows, if count > 5 { 2 } else { 1 });
                    assert!(grid.rows * grid.columns >= count.min(10));
                    assert_eq!(before, l.board_rect(true, 5, l.own_y));
                }
            }
        }
    }

    #[test]
    fn a_full_hand_shows_two_rows_and_keeps_the_table_legible() {
        for compact in [false, true] {
            for count in [6, 8, 14] {
                let mut layout = Layout::new(vec2(390., 844.), 6);
                let grid = layout.fit_hand(count, compact);
                let scale = 390. / layout.size.x;
                assert_eq!(grid.rows, 2);
                assert!(grid.columns * grid.rows >= count.min(8));
                assert!(grid.card.x * scale >= 85.);
                assert!(layout.board_rect(true, 0, layout.own_y).w * scale >= 90.);
                assert_eq!(layout.opp_y, if compact { 48. } else { 80. });
                assert_eq!(layout.mobile_supply().h, SUPPLY_H + DECK_TAB_H);
            }
        }
    }

    #[test]
    fn base_only_reclaims_the_selector_row() {
        for size in [vec2(390., 844.), vec2(844., 390.)] {
            let mut base = Layout::new(size, 1);
            let mut expanded = Layout::new(size, 2);
            assert_eq!(expanded.middle.h - base.middle.h, DECK_TAB_H);
            let hand = base.fit_hand(6, true);
            let other = expanded.fit_hand(6, true);
            if size.y > size.x {
                assert!(hand.card.x > other.card.x);
                assert!(base.board_h > expanded.board_h);
            } else {
                assert_eq!(base.choices.y + DECK_TAB_H, expanded.choices.y);
            }
            assert_eq!(hand.rows, 2);
            assert!(base.middle.bottom() <= base.choices.y);
        }
    }

    #[test]
    fn panels_cards_and_scrollbars_fit_throughout_resize() {
        for width in [390., 1024., 1499., 1500., 1920., 3440.] {
            for ratio in 40..=400 {
                let aspect = ratio as f32 / 100.;
                let l = Layout::new(vec2(width, width / aspect), 6);
                assert!((l.size.x / l.size.y - aspect).abs() < 0.001);
                let min_log = if !l.mobile() {
                    MIN_LOG_H
                } else if l.log.h > 0. {
                    MOBILE_MIN_LOG
                } else {
                    assert_eq!(l.tabs, Rect::default());
                    0.
                };
                if !l.mobile() {
                    assert!(l.middle.w >= 1416.);
                }
                assert!(l.log.h >= min_log - 0.01);
                assert!(!l.popup.overlaps(&l.choices));
                let panels: Vec<_> = [l.middle, l.hand, l.choices, l.tabs, l.log]
                    .into_iter()
                    .chain(l.comparison)
                    .filter(|&r| r != Rect::default())
                    .collect();
                for (i, panel) in panels.iter().enumerate() {
                    assert!(panel.x >= 0. && panel.right() <= l.size.x);
                    assert!(panel.y >= l.opp_y && panel.bottom() <= l.size.y);
                    assert!(panels[..i].iter().all(|other| !panel.overlaps(other)));
                }
                for artifacts in [false, true] {
                    let last = if artifacts { 5 } else { 4 };
                    let strip = if l.side_badges {
                        SIDE_GAP
                    } else if l.mobile() {
                        20.
                    } else {
                        STRIP_H
                    };
                    let badge = if l.side_badges { BADGE_W } else { 0. };
                    let right = if l.mobile_landscape() {
                        l.mobile_summary(false).x - MAIN_X
                    } else if l.mobile() {
                        l.hand.right()
                    } else {
                        l.middle.right()
                    };
                    for (y, next) in [
                        (
                            l.opp_y,
                            if l.mobile() && aspect >= 1. {
                                l.own_y
                            } else {
                                l.middle.y
                            },
                        ),
                        (l.own_y, l.hand.y),
                    ] {
                        let mut previous = l.board_rect(artifacts, 0, y);
                        for i in 0..=last {
                            let card = l.board_rect(artifacts, i, y);
                            assert!(card.x >= MAIN_X && card.right() + badge <= right + 0.01);
                            assert!(!card.overlaps(&l.middle));
                            if i > 0 && card.y == previous.y {
                                assert!(card.x >= previous.right() + badge + 8.);
                            } else if i > 0 {
                                assert!(card.y + 0.01 >= previous.bottom() + strip);
                            }
                            assert!(card.bottom() + strip <= next + 0.01);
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
                    } = fitted.fit_hand(count, true);
                    assert!(fitted.log.h >= min_log - 0.01);
                    assert!(!fitted.hand.overlaps(&fitted.choices));
                    assert!(!fitted.popup.overlaps(&fitted.choices));
                    assert!(fitted.log.bottom() <= l.size.y);
                    if count <= 3 {
                        assert_eq!(fitted.hand, l.hand);
                        assert_eq!(fitted.log, l.log);
                    } else if l.mobile() || aspect < 1. {
                        assert!(fitted.comparison.is_none_or(|r| r.bottom() < fitted.tabs.y));
                        assert!(!fitted.choices.overlaps(&fitted.tabs));
                    }
                    assert!(rows > 0 && columns > 0);
                    assert!(rows >= 2 || count <= columns);
                    assert!(fitted.board_rect(true, 5, fitted.own_y).bottom() <= fitted.hand.y);
                    assert!(
                        fitted.board_rect(true, 5, fitted.opp_y).bottom()
                            <= if fitted.mobile() && aspect >= 1. {
                                fitted.own_y
                            } else {
                                fitted.middle.y
                            }
                    );
                    let w = columns as f32 * (card.x + HAND_GAP) - HAND_GAP;
                    let h = rows as f32 * (card.y + HAND_GAP) - HAND_GAP;
                    assert!(w <= l.hand.w - 16. + 0.01);
                    assert!(h <= fitted.hand.h + 0.01);
                }
            }
        }
    }
}
