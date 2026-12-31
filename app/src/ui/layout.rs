//! Table geometry in logical units. The unzoomed window determines placement.
//! A pinch changes only the camera, never the number or positions of cards.
use super::{CARD_H, CARD_W, H, MAIN_X, OPP_Y, Rect, STRIP_GAP, Vec2, W, vec2};

const MOBILE_HAND_GAP: f32 = 8.;
const MOBILE_GAP: f32 = 24.;
const SIDE_GAP: f32 = 10.;
const BADGE_W: f32 = 34.;
pub(super) const DECK_TAB_H: f32 = 34.;
const SUPPLY_H: f32 = 100.;
const SUMMARY_H: f32 = 80.;
const SUMMARY_GAP: f32 = 4.;
const MOBILE_MIN_LOG: f32 = 64.;
const STRIP_H: f32 = STRIP_GAP + 18.;
const BOARD_PAD: f32 = 8.;
const BOARD_GAP: f32 = 8.;
const ROW_GAP: f32 = STRIP_H + BOARD_PAD;
const COLUMN_GAP: f32 = 17.;
const MAX_COLUMN_GAP: f32 = 24.;
const SUMMARY_INSET: f32 = 12.;
const ACTION_H: f32 = 54.;
const CONTROLS_H: f32 = 6. + ACTION_H + 8.;
const LOG_GAP: f32 = 8.;
const MIN_LOG_H: f32 = 210.;

/// Center a row when height limits the cards, keeping excess space in
/// the margins. Both the board and a wrapped hand keep their columns aligned.
pub(super) fn row_spacing(width: f32, card_width: f32, columns: usize) -> (f32, f32) {
    if columns <= 1 {
        return ((width - card_width).max(0.) / 2., 0.);
    }
    let gaps = (columns - 1) as f32;
    let step = ((width - card_width) / gaps).min(card_width + MAX_COLUMN_GAP);
    let inset = (width - card_width - gaps * step).max(0.) / 2.;
    (inset, step)
}

pub(super) struct HandGrid {
    pub rows: usize,
    pub columns: usize,
    pub card: Vec2,
    pub gap: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Desktop,
    MobileLandscape,
    Narrow,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Layout {
    pub size: Vec2,
    pub opp_y: f32,
    pub middle: Rect,
    pub own_y: f32,
    pub hand: Rect,
    pub choices: Rect,
    mode: Mode,
    desktop_summary_width: f32,
    pub log: Rect,
    pub popup: Rect,
    pub side_badges: bool,
    slots: usize,
    board_h: f32,
    wrapped: bool,
}

impl Layout {
    /// Use window points so a high-DPI display gets the same arrangement.
    pub fn new(window: Vec2, deck_sets: usize, artifacts: bool) -> Self {
        let aspect = (window.x / window.y.max(1.)).clamp(0.4, 4.);
        let slots = if artifacts { 6 } else { 5 };
        let supply_h = SUPPLY_H + if deck_sets > 1 { DECK_TAB_H } else { 0. };
        if aspect < 1.25 {
            return Self::narrow_table(window, aspect, supply_h, slots);
        }
        if window.x < 1024. || window.y < 600. {
            return Self::landscape(aspect, supply_h, slots);
        }
        // Use the landscape phone arrangement on wider screens. The summary
        // only needs six zone targets. The supply and log can be wider.
        let w = (W * H * aspect).sqrt().max(1436.).max(aspect * 838.);
        let h = w / aspect;
        let side_w = (w * 0.18).clamp(288., 440.);
        let full_w = w - 2. * MAIN_X;
        let board_w = full_w - side_w - SUMMARY_INSET - BOARD_PAD;
        // Every player has a top inset, one card row (with permanent room
        // for stack controls), and a gap to the next group.
        let room = h - OPP_Y - CONTROLS_H - 2. * (BOARD_PAD + BOARD_GAP);
        // The hand and action bar share their height with the supply and
        // log. Give the boards the remaining room without crowding the log.
        let min_hand = supply_h + LOG_GAP + MIN_LOG_H - 6. - ACTION_H;
        let available = room - 2. * ROW_GAP;
        let width = (board_w - (slots - 1) as f32 * COLUMN_GAP) / slots as f32;
        let board_h = ((available - min_hand) / 2.).min(width * CARD_H / CARD_W);
        let span = BOARD_PAD + board_h + ROW_GAP + BOARD_GAP;
        let own_y = OPP_Y + span;
        let lower_y = own_y + span;
        let supply_w = (w * 0.32).clamp(510., 680.);
        let middle = Rect::new(w - MAIN_X - supply_w, lower_y, supply_w, supply_h);
        let hand_w = full_w - supply_w - SUMMARY_INSET;
        let hand = Rect::new(MAIN_X, lower_y, hand_w, h - CONTROLS_H - lower_y);
        let choices = Rect::new(MAIN_X, hand.bottom() + 6., hand.w, ACTION_H);
        let log_y = middle.bottom() + LOG_GAP;
        let log = Rect::new(middle.x, log_y, middle.w, h - 8. - log_y);
        Self {
            size: vec2(w, h),
            opp_y: OPP_Y,
            side_badges: false,
            middle,
            own_y,
            slots,
            board_h,
            wrapped: false,
            hand,
            choices,
            mode: Mode::Desktop,
            desktop_summary_width: side_w,
            log,
            popup: Rect::new(8., 46., w - 16., choices.y - 52.),
        }
    }

    /// Vertical stack for portrait and near-square windows. Widening out past
    /// portrait turns each player's two-row board into one full-width row.
    /// Start with one hand row; fit_hand allocates more once the hand is known.
    fn narrow_table(window: Vec2, aspect: f32, supply_h: f32, slots: usize) -> Self {
        let wrapped = aspect < 0.85;
        let middle_h = supply_h + 2. * (SUMMARY_H + SUMMARY_GAP);
        let w = if wrapped {
            (window.x * 1.15).clamp(548., 1120.).max(1024. * aspect)
        } else {
            (W * H * aspect)
                .sqrt()
                .clamp(1080., 1480.)
                .max(1024. * aspect)
        };
        let h = w / aspect;
        let opp_y = if wrapped && w < 960. { 80. } else { 48. };
        let width = w - 2. * MAIN_X;
        let room = h - opp_y - middle_h - 6. - CONTROLS_H;

        let (side_badges, board_h, span, hand_h) = if wrapped {
            // Three columns per board. On shorter phones, use the otherwise
            // empty horizontal space beside each card for its stack controls.
            let max_w = (width - 20.) / 3.;
            let below = (room - 4. * MOBILE_GAP) / 5.;
            let side_badges = below * CARD_W / CARD_H < max_w - BADGE_W;
            let gap = if side_badges { SIDE_GAP } else { MOBILE_GAP };
            let card_w = if side_badges { max_w - BADGE_W } else { max_w };
            let board_h = ((room - 4. * gap) / 5.).min(card_w * CARD_H / CARD_W);
            let span = 2. * (board_h + gap);
            let hand_h =
                (room - 2. * span).min((width - 16. - 2. * MOBILE_HAND_GAP) / 3. * CARD_H / CARD_W);
            (side_badges, board_h, span, hand_h)
        } else {
            let max_w = (width - (slots - 1) as f32 * 10.) / slots as f32;
            let reserve = LOG_GAP + 120.;
            let board_h = ((room - reserve - 2. * MOBILE_GAP) / 3.).min(max_w * CARD_H / CARD_W);
            let span = board_h + MOBILE_GAP;
            let hand_h = (room - reserve - 2. * span).min(board_h);
            (false, board_h, span, hand_h)
        };
        let middle = Rect::new(MAIN_X, opp_y + span, width, middle_h);
        let own_y = middle.bottom() + 6.;
        let hand = Rect::new(MAIN_X, own_y + span, width, hand_h);
        let choices = Rect::new(MAIN_X, hand.bottom() + 6., width, ACTION_H);
        let popup = Rect::new(8., opp_y - 4., w - 16., choices.y - opp_y - 2.);
        let log_y = choices.bottom() + LOG_GAP;
        let log_h = h - log_y - 8.;
        let log = if log_h >= MOBILE_MIN_LOG {
            Rect::new(MAIN_X, log_y, width, log_h)
        } else {
            Rect::default()
        };
        Self {
            size: vec2(w, h),
            opp_y,
            middle,
            own_y,
            slots,
            board_h,
            side_badges,
            wrapped,
            hand,
            choices,
            mode: Mode::Narrow,
            desktop_summary_width: 0.,
            log,
            popup,
        }
    }

    // Each board shares a row with its player summary. The supply needs
    // more width than the summaries, so it sits beside the hand below them.
    fn landscape(aspect: f32, supply_h: f32, slots: usize) -> Self {
        let w = (590. * aspect).max(1172.);
        let h = w / aspect;
        let opp_y = 48.;
        let hand_h = (h * 0.33).max(supply_h + 6. + ACTION_H);
        let hand_y = h - hand_h - 8.;
        let span = (hand_y - opp_y) / 2.;
        let own_y = opp_y + span;
        let middle = Rect::new(w - MAIN_X - 510., hand_y, 510., supply_h);
        let hand = Rect::new(MAIN_X, hand_y, middle.x - 2. * MAIN_X, hand_h);
        let choices = Rect::new(middle.x, middle.bottom() + 6., middle.w, ACTION_H);
        Self {
            size: vec2(w, h),
            opp_y,
            middle,
            own_y,
            hand,
            choices,
            mode: Mode::MobileLandscape,
            desktop_summary_width: 0.,
            log: Rect::default(),
            popup: Rect::new(MAIN_X, opp_y, w - 2. * MAIN_X, choices.y - opp_y - 6.),
            side_badges: false,
            slots,
            board_h: span - MOBILE_GAP - BOARD_GAP,
            wrapped: false,
        }
    }

    pub fn mobile_landscape(&self) -> bool {
        self.mode == Mode::MobileLandscape
    }

    pub fn summaries_beside_boards(&self) -> bool {
        self.mode != Mode::Narrow
    }

    /// One player's cards and their summary, when they share a row.
    pub fn board_area(&self, own: bool) -> Rect {
        let y = if own { self.own_y } else { self.opp_y };
        Rect::new(
            MAIN_X,
            y,
            self.size.x - 2. * MAIN_X,
            self.own_y - self.opp_y - BOARD_GAP,
        )
    }

    pub fn summary(&self, own: bool) -> Rect {
        let area = self.board_area(own);
        let width = match self.mode {
            Mode::Desktop => self.desktop_summary_width,
            Mode::MobileLandscape => (self.size.x * 0.20).max(6. * 44. + 8.),
            Mode::Narrow => {
                let y = if own {
                    self.middle.bottom() - SUMMARY_H
                } else {
                    self.middle.y
                };
                return Rect::new(self.middle.x, y, self.middle.w, SUMMARY_H);
            }
        };
        Rect::new(area.right() - width, area.y, width, area.h)
    }

    pub fn supply_rect(&self) -> Rect {
        let mut r = self.middle;
        if self.mode == Mode::Narrow {
            r.y += SUMMARY_H + SUMMARY_GAP;
            r.h -= 2. * (SUMMARY_H + SUMMARY_GAP);
        }
        r
    }

    pub fn mobile(&self) -> bool {
        self.mode != Mode::Desktop
    }

    /// Let large hands use a second row before scrolling. Prefer spare log
    /// space, then the extra header row and a little height from each board.
    pub fn fit_hand(&mut self, count: usize, compact_header: bool) -> HandGrid {
        // Leave space between the outlines of adjacent playable cards.
        let gap = if self.mobile() { MOBILE_HAND_GAP } else { 12. };
        let available = self.hand.w - 16. + gap; // scrollbar
        if self.mobile_landscape() {
            // Keep two rows available without moving either board as cards are drawn.
            let rows = if count > 5 { 2 } else { 1 };
            let height = (self.hand.h + gap) / rows as f32 - gap;
            let width = (height * CARD_W / CARD_H)
                .min(available / count.clamp(1, 5) as f32 - gap)
                .min(194.);
            return HandGrid {
                gap,
                rows,
                columns: ((available + 0.005) / (width + gap)).floor() as usize,
                card: vec2(width, width * CARD_H / CARD_W),
            };
        }
        if self.mode == Mode::Narrow {
            let max_h = self.hand.h;
            let columns = ((available + 0.005) / (max_h * CARD_W / CARD_H + gap))
                .floor()
                .max(1.) as usize;
            // If an extra row fits below the hand, borrow that space from
            // the log before resorting to scrolling.
            let spare = (self.log.h - MOBILE_MIN_LOG).max(0.);
            let capacity = 1 + (spare / (max_h + gap)).floor() as usize;
            if count > columns && capacity == 1 {
                let board_rows = if self.wrapped { 4. } else { 2. };
                let per_board = board_rows / 2.;
                let header = if compact_header && self.opp_y > 48. {
                    self.opp_y - 48.
                } else {
                    0.
                };
                // Line up with the board before adding another column.
                let target = if self.wrapped {
                    if count <= 6 { 3. } else { 4. }
                } else if count <= 10 {
                    5.
                } else {
                    6.
                };
                let max_card_h = (available / target - gap) * CARD_H / CARD_W;
                // The full-width boards may have reached their width limit,
                // leaving unused space below the compact action bar.
                let below = if self.log.h == 0. {
                    (self.size.y - self.choices.bottom() - 8.).max(0.)
                } else {
                    0.
                };
                let height = max_card_h.min(
                    (board_rows * self.board_h + max_h + header + below - gap) / (board_rows + 2.),
                );
                let extra = (height * 2. + gap - max_h).max(0.);
                let saved = header.min(extra);
                let shift = below.min(extra - saved);
                let trim = (extra - saved - shift) / board_rows;
                self.opp_y -= saved;
                self.middle.y -= saved + per_board * trim;
                self.popup.y -= saved;
                self.popup.h += saved + shift;
                self.choices.y += shift;
                self.board_h -= trim;
                self.own_y -= saved + per_board * trim;
                self.hand.y -= extra - shift;
                self.hand.h += extra;
                let card = vec2(height * CARD_W / CARD_H, height);
                return HandGrid {
                    gap,
                    rows: 2,
                    columns: ((available + 0.005) / (card.x + gap)).floor() as usize,
                    card,
                };
            }
            let rows = count.max(1).div_ceil(columns).min(capacity);
            let extra = (max_h + gap) * (rows - 1) as f32;
            self.choices.y += extra;
            self.popup.h += extra;
            self.hand.h += extra;
            self.log.y += extra;
            self.log.h -= extra;
            return HandGrid {
                gap,
                rows,
                columns,
                card: vec2(max_h * CARD_W / CARD_H, max_h),
            };
        }
        let columns = (available / (166. + gap)).floor().max(1.) as usize;
        let mut rows = if count > columns { 2 } else { 1 };
        let width = |rows: usize, per_row: usize, height: f32| {
            // A full two-row hand needs room for the glow above the action bar.
            let pad = if rows > 1 { BOARD_PAD } else { 0. };
            let row_h = (height - 2. * pad + gap) / rows as f32 - gap;
            // A sixth board slot need not shrink the independently sized hand.
            let max_h = self.board_h.max(190.);
            (available / per_row as f32 - gap).min(row_h.min(max_h) * CARD_W / CARD_H)
        };
        let mut w = width(rows, count.clamp(1, columns), self.hand.h);
        if count > 3 && rows == 1 {
            // In a tall hand area two rows can make all five cards legible.
            let two_rows = width(2, count.div_ceil(2), self.hand.h);
            if two_rows > w * 1.15 {
                rows = 2;
                w = two_rows;
            }
        }
        let card = vec2(w, w * CARD_H / CARD_W);
        // When scrolling, count only complete columns of the chosen size.
        let columns = ((available + 0.005) / (w + gap)).floor() as usize;
        HandGrid {
            gap,
            rows,
            columns,
            card,
        }
    }

    pub fn board_rect(&self, slot: usize, y: f32) -> Rect {
        let columns = if self.wrapped { 3 } else { self.slots };
        let row = slot / columns;
        let column = slot % columns;
        let gaps = (columns - 1) as f32;
        let gap = if self.mobile() { 10. } else { COLUMN_GAP };
        let pad = if self.mobile() { 0. } else { BOARD_PAD };
        let width = if self.mobile_landscape() {
            self.summary(false).x - 2. * MAIN_X
        } else if self.mobile() {
            self.hand.w
        } else {
            self.summary(false).x - MAIN_X - pad - SUMMARY_INSET
        };
        let badge = if self.side_badges { BADGE_W } else { 0. };
        let width = width - badge;
        let gap = gap + badge;
        let max_w = (width - gaps * gap) / columns as f32;
        let w = (self.board_h * CARD_W / CARD_H).min(max_w);
        let (inset, step) = row_spacing(width + badge, w + badge, columns);
        // Center the two remaining colors when there's no display slot.
        let offset = if row == 1 && self.slots == 5 { 0.5 } else { 0. };
        let x = MAIN_X + pad + inset + (column as f32 + offset) * step;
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
            y + pad + row as f32 * (self.board_h + gap)
        };
        Rect::new(x, y, w, w * CARD_H / CARD_W)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_board_reserves_just_the_card_and_stack_strip_in_each_slot() {
        for size in [vec2(1366., 768.), vec2(W, H), vec2(1024., 768.)] {
            // The same number of sets can give five or six slots.
            for artifacts in [false, true] {
                let layout = Layout::new(size, 2, artifacts);
                for own in [false, true] {
                    let area = layout.board_area(own);
                    let first = layout.board_rect(0, area.y);
                    let last = layout.board_rect(layout.slots - 1, area.y);
                    let summary = layout.summary(own);
                    assert_eq!(first.y, area.y + BOARD_PAD);
                    assert!(last.right() < summary.x);
                    assert_eq!(summary.y, area.y);
                    assert_eq!(summary.h, area.h);
                    assert!((area.bottom() - last.bottom() - STRIP_H - BOARD_PAD).abs() < 0.01);
                }
            }
        }
    }

    #[test]
    fn near_square_uses_narrow_layout_with_one_row_per_board() {
        for size in [
            vec2(850., 900.),
            vec2(900., 900.),
            vec2(1024., 1024.),
            vec2(1050., 1000.),
            vec2(1200., 1000.),
        ] {
            for artifacts in [false, true] {
                let l = Layout::new(size, 6, artifacts);
                assert!(!l.summaries_beside_boards(), "{size:?}");
                assert!(!l.wrapped, "{size:?}");
                let last = l.slots - 1;
                let opp_first = l.board_rect(0, l.opp_y);
                let opp_last = l.board_rect(last, l.opp_y);
                assert_eq!(opp_first.y, opp_last.y, "{size:?}");
                assert!(opp_last.bottom() < l.middle.y);
                assert!(l.middle.bottom() < l.own_y);
                let own_first = l.board_rect(0, l.own_y);
                let own_last = l.board_rect(last, l.own_y);
                assert_eq!(own_first.y, own_last.y, "{size:?}");
                assert!(own_last.bottom() < l.hand.y);
                assert_eq!(l.hand.w, l.middle.w);
                assert!(l.choices.y > l.hand.bottom());
            }
        }
    }

    #[test]
    fn ultrawide_boards_center_the_cards_without_stretching_the_gaps() {
        for artifacts in [false, true] {
            let l = Layout::new(vec2(3840., 1080.), 2, artifacts);
            let first = l.board_rect(0, l.opp_y);
            let second = l.board_rect(1, l.opp_y);
            let last = l.board_rect(l.slots - 1, l.opp_y);
            let left_margin = first.x - MAIN_X - BOARD_PAD;
            let right_margin = l.summary(false).x - SUMMARY_INSET - last.right();
            assert!((left_margin - right_margin).abs() < 0.01);
            assert!((second.x - first.right() - MAX_COLUMN_GAP).abs() < 0.01);
        }
    }

    #[test]
    fn laptop_hand_reuses_the_board_gap_limit_when_it_wraps() {
        let mut layout = Layout::new(vec2(1366., 768.), 6, true);
        let grid = layout.fit_hand(5, true);
        assert_eq!(grid.rows, 2);
        let width = layout.hand.w - 16.;
        let (inset, step) = row_spacing(width, grid.card.x, grid.columns);
        assert!(inset > 0.);
        assert!((step - grid.card.x - MAX_COLUMN_GAP).abs() < 0.01);
        let right = inset + (grid.columns - 1) as f32 * step + grid.card.x;
        assert!((width - right - inset).abs() < 0.01);
        assert!(2. * grid.card.y + grid.gap + 2. * BOARD_PAD <= layout.hand.h + 0.01);
    }

    #[test]
    fn desktop_summaries_line_up_with_boards_and_small_hands_grow_in_place() {
        let mut layout = Layout::new(vec2(2560., 1080.), 6, true);
        assert_eq!(layout.hand.y, layout.middle.y);
        assert_eq!(layout.choices.w, layout.hand.w);
        assert_eq!(layout.choices.bottom(), layout.size.y - 8.);
        for own in [false, true] {
            let summary = layout.summary(own);
            assert_eq!(summary.right(), layout.log.right());
            assert!(summary.w < layout.log.w);
            assert_eq!(summary.y, if own { layout.own_y } else { layout.opp_y });
        }
        let full = layout.fit_hand(16, true);
        assert_eq!(full.rows, 2);
        assert!(full.columns >= 6);
        let small = layout.fit_hand(3, true);
        assert_eq!(small.rows, 1);
        assert!(small.card.x > full.card.x);
    }

    #[test]
    fn portrait_hands_take_space_from_the_log_one_row_at_a_time() {
        let base = Layout::new(vec2(1080., 2337.), 6, true);
        let cols = 3;
        for count in 1..=9 {
            let mut l = base;
            let grid = l.fit_hand(count, true);
            assert_eq!(grid.rows, count.div_ceil(cols));
            assert_eq!(grid.columns, cols);
            assert!((grid.card.y - base.hand.h).abs() < 0.01);
            assert!(base.hand.h >= base.board_h - 4.);
            assert_eq!(l.hand.y, base.hand.y);
            assert_eq!(l.log.h < base.log.h, count > cols);
            assert!((l.log.bottom() - base.log.bottom()).abs() < 0.01);
            assert!((l.choices.y - l.hand.bottom() - 6.).abs() < 0.01);
        }
        let mut large = base;
        let grid = large.fit_hand(30, true);
        assert!(grid.rows >= 2 && grid.columns == cols);
        assert!(large.log.h < base.log.h);
    }

    #[test]
    fn compact_desktop_puts_decks_above_the_log_and_portrait_uses_full_width() {
        let compact = Layout::new(vec2(1280., 800.), 6, true);
        assert!(compact.summaries_beside_boards());
        assert_eq!(compact.log.x, compact.middle.x);
        assert!(compact.log.y > compact.middle.bottom());
        assert_eq!(compact.middle.w, compact.log.w);
        assert!(compact.middle.x > compact.hand.right());
        let base = Layout::new(vec2(1280., 800.), 1, false);
        let expanded = Layout::new(vec2(1280., 800.), 2, false);
        assert_eq!(base.log.h - expanded.log.h, DECK_TAB_H);
        assert_eq!(base.hand, expanded.hand);
        let portrait = Layout::new(vec2(800., 1200.), 6, true);
        assert_eq!(portrait.hand.w, portrait.middle.w);
        assert!(portrait.choices.y > portrait.hand.bottom());
    }

    #[test]
    fn tall_windows_wrap_both_boards_in_the_same_order() {
        for size in [vec2(390., 844.), vec2(768., 1280.)] {
            for artifacts in [false, true] {
                let l = Layout::new(size, 6, artifacts);
                let card = |i| l.board_rect(i, l.opp_y);
                assert_eq!(card(0).y, card(2).y);
                assert!(card(3).y >= card(2).bottom() + if l.side_badges { 9. } else { 20. });
                let last = if artifacts { 5 } else { 4 };
                assert_eq!(card(3).y, card(last).y);
                let badge = if l.side_badges { BADGE_W } else { 0. };
                assert!((card(3).x + card(last).right() + badge - l.size.x).abs() < 0.01);
                for i in 0..=last {
                    let own = l.board_rect(i, l.own_y);
                    assert_eq!(own.x, card(i).x);
                    assert!((own.y - l.own_y - (card(i).y - l.opp_y)).abs() < 0.01);
                    assert!(own.w > l.middle.w / 5.);
                }
            }
        }
        for size in [vec2(1366., 768.), vec2(1024., 768.), vec2(W, H)] {
            let l = Layout::new(size, 6, true);
            assert_eq!(l.board_rect(5, l.opp_y).y, l.board_rect(0, l.opp_y).y);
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
            let layout = Layout::new(size, 6, true);
            assert!(layout.mobile());
            let scale = size.x / layout.size.x;
            assert!(layout.board_rect(3, layout.opp_y).y > layout.opp_y);
            let card_w = layout.board_rect(0, layout.opp_y).w * scale;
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
        let layout = Layout::new(size, 6, true);
        let scale = size.x / layout.size.x;
        for own in [false, true] {
            let summary = layout.summary(own);
            let card = layout.board_rect(0, summary.y);
            assert!(card.w * scale >= 147.);
            assert!(card.bottom() + 24. <= summary.bottom());
            assert!(layout.board_rect(5, summary.y).right() < summary.x);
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
            for (sets, artifacts) in [(1, false), (2, false), (2, true), (6, true)] {
                let mut l = Layout::new(size, sets, artifacts);
                let last = l.slots - 1;
                assert!(l.mobile_landscape());
                let supply = l.supply_rect();
                assert!(supply.w >= 490. && supply.x > l.hand.right());
                assert_eq!(supply.x, l.choices.x);
                assert!(supply.bottom() < l.choices.y);
                for own in [false, true] {
                    let summary = l.summary(own);
                    assert!(summary.bottom() < if own { l.hand.y } else { l.own_y });
                    assert!((summary.w - 8.) / 6. >= 44. && summary.h >= 126.);
                    let first = l.board_rect(0, summary.y);
                    assert!(first.y >= summary.y);
                    if size == vec2(844., 390.) {
                        assert!(first.w * size.x / l.size.x >= if artifacts { 101. } else { 123. });
                    }
                    for i in 0..=last {
                        let card = l.board_rect(i, summary.y);
                        assert_eq!(card.y, first.y);
                        assert!(card.right() < summary.x);
                    }
                }
                let before = l.board_rect(last, l.own_y);
                for count in [1, 5, 6, 10, 20] {
                    let grid = l.fit_hand(count, true);
                    assert_eq!(grid.rows, if count > 5 { 2 } else { 1 });
                    assert!(grid.rows * grid.columns >= count.min(10));
                    assert_eq!(before, l.board_rect(last, l.own_y));
                }
            }
        }
    }

    #[test]
    fn a_full_hand_shows_two_rows_and_keeps_the_table_legible() {
        for compact in [false, true] {
            for count in [6, 8, 14] {
                let mut layout = Layout::new(vec2(390., 844.), 6, true);
                let grid = layout.fit_hand(count, compact);
                let scale = 390. / layout.size.x;
                assert_eq!(grid.rows, 2);
                assert!(grid.columns * grid.rows >= count.min(8));
                assert!(grid.card.x * scale >= 85.);
                assert!(layout.board_rect(0, layout.own_y).w * scale >= 90.);
                assert_eq!(layout.opp_y, if compact { 48. } else { 80. });
                assert_eq!(layout.supply_rect().h, SUPPLY_H + DECK_TAB_H);
            }
        }
    }

    #[test]
    fn base_only_reclaims_the_selector_row() {
        for size in [vec2(390., 844.), vec2(844., 390.)] {
            let mut base = Layout::new(size, 1, false);
            let mut expanded = Layout::new(size, 2, false);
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
                for artifacts in [false, true] {
                    let l = Layout::new(vec2(width, width / aspect), 2, artifacts);
                    assert!((l.size.x / l.size.y - aspect).abs() < 0.001);
                    let min_log = if !l.mobile() {
                        MIN_LOG_H
                    } else if l.log.h > 0. {
                        MOBILE_MIN_LOG
                    } else {
                        0.
                    };
                    if !l.mobile() {
                        assert!(l.middle.w >= 510.);
                        assert_eq!(l.supply_rect().h, SUPPLY_H + DECK_TAB_H);
                        assert!(l.log.y > l.supply_rect().bottom());
                        for own in [false, true] {
                            let summary = l.summary(own);
                            assert!(summary.h >= 126. && (288.0..=440.0).contains(&summary.w));
                            assert!((summary.right() - (l.size.x - MAIN_X)).abs() < 0.01);
                            assert!(summary.bottom() < if own { l.middle.y } else { l.own_y });
                        }
                    }
                    assert!(
                        l.log.h >= min_log - 0.01,
                        "width {width} aspect {aspect} layout {l:?}"
                    );
                    assert!(!l.popup.overlaps(&l.choices));
                    let panels: Vec<_> = [l.middle, l.hand, l.choices, l.log]
                        .into_iter()
                        .chain(
                            [false, true]
                                .into_iter()
                                .filter(|_| !l.mobile())
                                .map(|own| l.board_area(own)),
                        )
                        .filter(|&r| r != Rect::default())
                        .collect();
                    for (i, panel) in panels.iter().enumerate() {
                        assert!(panel.x >= 0. && panel.right() <= l.size.x);
                        assert!(panel.y >= l.opp_y && panel.bottom() <= l.size.y);
                        assert!(panels[..i].iter().all(|other| !panel.overlaps(other)));
                    }
                    let last = l.slots - 1;
                    let strip = if l.side_badges {
                        SIDE_GAP
                    } else if l.mobile() {
                        20.
                    } else {
                        STRIP_H
                    };
                    let badge = if l.side_badges { BADGE_W } else { 0. };
                    let right = if l.mobile_landscape() {
                        l.summary(false).x - MAIN_X
                    } else if l.mobile() {
                        l.hand.right()
                    } else {
                        l.summary(false).x - SUMMARY_INSET
                    };
                    for (y, next) in [
                        (
                            l.opp_y,
                            if l.summaries_beside_boards() {
                                l.own_y
                            } else {
                                l.middle.y
                            },
                        ),
                        (l.own_y, if l.mobile() { l.hand.y } else { l.middle.y }),
                    ] {
                        let mut previous = l.board_rect(0, y);
                        for i in 0..=last {
                            let card = l.board_rect(i, y);
                            assert!(card.x >= MAIN_X && card.right() + badge <= right + 0.01);
                            assert!(!card.overlaps(&l.middle));
                            if i > 0 && card.y == previous.y {
                                assert!(card.x >= previous.right() + badge + 8.);
                                assert!(card.x <= previous.right() + badge + MAX_COLUMN_GAP + 0.01);
                            } else if i > 0 {
                                assert!(card.y + 0.01 >= previous.bottom() + strip);
                            }
                            assert!(card.bottom() + strip <= next + 0.01);
                            previous = card;
                        }
                    }
                    for count in [0, 1, 3, 4, 5, 6, 7, 8, 9, 10, 12, 16, 30, 100] {
                        let mut fitted = l;
                        let HandGrid {
                            gap,
                            rows,
                            columns,
                            card,
                        } = fitted.fit_hand(count, true);
                        assert_eq!(fitted.choices.h, ACTION_H);
                        assert!(fitted.log.h >= min_log - 0.01);
                        assert!(!fitted.hand.overlaps(&fitted.choices));
                        assert!(!fitted.popup.overlaps(&fitted.choices));
                        assert!(fitted.log.bottom() <= l.size.y);
                        if count <= 3 {
                            assert_eq!(fitted.hand, l.hand);
                            assert_eq!(fitted.log, l.log);
                        } else if (l.mobile() || aspect < 1.) && fitted.log.h > 0. {
                            assert!(!fitted.choices.overlaps(&fitted.log));
                        }
                        assert!(rows > 0 && columns > 0);
                        assert!(rows >= 2 || count <= columns);
                        assert!(fitted.board_rect(last, fitted.own_y).bottom() <= fitted.hand.y);
                        assert!(
                            fitted.board_rect(last, fitted.opp_y).bottom()
                                <= if fitted.summaries_beside_boards() {
                                    fitted.own_y
                                } else {
                                    fitted.middle.y
                                }
                        );
                        let w = columns as f32 * (card.x + gap) - gap;
                        let h = rows as f32 * (card.y + gap) - gap;
                        assert!(w <= l.hand.w - 16. + 0.01);
                        assert!(h <= fitted.hand.h + 0.01);
                    }
                }
            }
        }
    }
}
