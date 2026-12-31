//! Narrow table controls. Keep every deck age visible and use the set
//! selector for the expansion dimension of the desktop grid.
use super::*;

pub(super) fn top_bar(
    game: &mut Game,
    input: &Input,
    view: &mut View,
    menu: &mut bool,
    layout: &Layout,
) -> bool {
    let p = pal();
    let width = layout.size.x;
    let height = layout.opp_y - 6.;
    let two_row = height >= 74.;
    let compact_portrait = layout.size.y > width && width < 960. && !two_row;
    draw_rectangle(0., 0., width, height, p.bar);
    draw_rectangle(0., height - 1., width, p.bar_rule, p.bar_line);
    let v = &game.view;
    let status = if v.over.is_some() {
        "Game over".into()
    } else {
        let who = if game.two_player {
            format!("P{}'s turn", v.current_player + 1)
        } else if v.current_player == game.human {
            "Your turn".into()
        } else {
            "AI's turn".into()
        };
        format!(
            "Turn {}  ·  {who}  ·  Action {}/{}",
            v.turn, v.action, v.actions
        )
    };
    let ctrl = gfx::command_down();
    let mut top_right = width - 10.;
    let mut top_button = |text: &str, w: f32, enabled: bool| {
        top_right -= w;
        let hit = input.button(text, Rect::new(top_right, 4., w, 34.), enabled, Style::Bar);
        top_right -= 6.;
        hit
    };
    if top_button("Setup", 72., true) {
        *menu = true;
    }
    let undo = top_button("Undo", 68., game.can_undo())
        || (input.keys && ctrl && gfx::key_pressed(KeyCode::Z) && game.can_undo());
    if top_button("Help", 64., true) {
        view.tab = 1;
        view.expanded = true;
        view.popup = None;
        view.safe = None;
        view.safe_pinned = false;
        view.help_drag = None;
    }
    if !view.expanded && layout.log.h == 0. && top_button("Log", 56., true) {
        view.tab = 0;
        view.expanded = true;
        view.popup = None;
        view.safe = None;
        view.safe_pinned = false;
        view.log_drag = None;
    }
    let status_end = if two_row || compact_portrait {
        top_right
    } else {
        264.
    };
    let status = if measure(&status, 20., true) > status_end - 12. {
        status.replace("Action ", "")
    } else {
        status
    };
    heading(
        &shorten(&status, status_end - 12., 20.),
        12.,
        26.,
        20.,
        p.bar_accent,
    );
    if undo {
        game.undo();
    }
    if compact_portrait {
        return undo;
    }
    let y = if two_row { 40. } else { 5. };
    let mut right = if two_row { width - 10. } else { top_right };
    let mut button = |text: &str, w: f32| {
        right -= w + 6.;
        input.button(text, Rect::new(right + 6., y, w, 31.), true, Style::Bar)
    };
    if game.two_player {
        if button("Switch seats", 106.) {
            game.switch_seats();
        }
        if button(
            if game.auto_switch {
                "Auto: on"
            } else {
                "Auto: off"
            },
            84.,
        ) {
            game.set_auto_switch(!game.auto_switch);
        }
    }
    if game.view.subgame > 0
        && (button(
            if game.view.peeking {
                "Subgame"
            } else {
                "Parent"
            },
            86.,
        ) || (input.keys && !ctrl && gfx::key_pressed(KeyCode::P)))
    {
        game.toggle_peek();
    }
    let info = if game.two_player {
        format!("Viewing P{}  ·  Seed {}", game.human + 1, game.seed)
    } else {
        format!("Seed {}  ·  {}", game.seed, game.ai_label())
    };
    let saved = if game.saved { "Saved" } else { "NOT SAVED" };
    let save_x = right - measure(saved, 16., true) - 4.;
    heading(
        saved,
        save_x,
        y + 21.,
        16.,
        if game.saved { p.bar_muted } else { p.bar_error },
    );
    let x = if two_row { 12. } else { 270. };
    label(
        &shorten(&info, save_x - x - 10., 16.),
        x,
        y + 21.,
        16.,
        p.bar_ink,
    );
    undo
}

pub(super) fn middle(game: &Game, input: &Input, art: &Art, view: &mut View, layout: &Layout) {
    let r = layout.supply_rect();
    panel(r);
    let supply = &game.view.supply;
    let sets = supply.decks.len();
    view.deck_set = view.deck_set.min(sets.saturating_sub(1));
    let mut deck_y = r.y + 4.;
    if sets > 1 {
        // Keep small groups centred and each tab close to its label width.
        let pitch = ((r.w - 8.) / sets as f32).min(112.);
        let left = r.center().x - pitch * sets as f32 / 2.;
        for (i, deck) in supply.decks.iter().enumerate() {
            let tab = Rect::new(
                left + pitch * i as f32 + 1.5,
                deck_y,
                pitch - 3.,
                layout::DECK_TAB_H,
            );
            let style = if i == view.deck_set {
                Style::Primary
            } else {
                Style::Secondary
            };
            if input.button(deck.set.name(), tab, true, style) {
                view.deck_set = i;
            }
        }
        deck_y += layout::DECK_TAB_H;
    } else {
        view.deck_set = 0;
    }
    if let Some(deck) = supply.decks.get(view.deck_set) {
        let first = usize::from(!game.view.age_zero);
        let step = (r.w - 8.) / (12 - first) as f32;
        for age in first..12 {
            let cell = Rect::new(
                r.x + 4. + (age - first) as f32 * step,
                deck_y,
                step - 1.,
                52.,
            );
            let cx = cell.center().x;
            back_chip(
                deck.set,
                age as u8,
                Rect::new(cx - 14., cell.y + 1., 28., 29.),
                false,
            );
            let n = deck.counts[age];
            centered(
                &n.to_string(),
                cx,
                cell.y + 49.,
                20.,
                if n == 0 { pal().muted } else { pal().ink },
                true,
            );
            deck_target(game, input, view, deck.set, age as u8, n, cell);
        }
    }
    let y = deck_y + 56.;
    let achieve = Rect::new(r.x + 4., y, 30., 35.);
    let achieve_hover = achieve.contains(input.mouse);
    boxed(
        achieve,
        5.,
        if achieve_hover {
            pal().hover
        } else {
            pal().strip
        },
        if achieve_hover {
            pal().accent
        } else {
            pal().line
        },
    );
    art.glyph(
        Glyph::Achievement,
        achieve.x + 3.,
        achieve.y + 6.,
        24.,
        pal().accent,
    );
    let more = Rect::new(r.right() - 156., y, 88., 35.);
    let junk = Rect::new(more.right() + 4., y, 58., 35.);
    let available = &supply.achievements;
    if achieve_hover {
        gfx::cursor(CursorIcon::PointingHand);
        view.tooltip = Some(format!(
            "Available achievements: {} card{}\nClick to see available achievements",
            available.len(),
            if available.len() == 1 { "" } else { "s" }
        ));
        if input.click {
            view.popup = Some(Popup::AvailableAchievements);
        }
    }
    if available.is_empty() {
        label("None available", r.x + 40., y + 23., 16., pal().muted);
    }
    let step = ((more.x - r.x - 38.) / available.len().max(1) as f32).min(36.);
    for (i, &claim) in available.iter().enumerate() {
        let x = r.x + 36. + i as f32 * step;
        let tile = Rect::new(x + 1., y + 1., step - 2., 32.);
        achievement_chip(game, input, view, claim, tile, step);
    }
    if input.button("Specials", more, true, Style::Secondary) {
        view.popup = Some(Popup::Specials);
    }
    let junk_count = supply.junk.len() + supply.junk_specials.len();
    let junk_hover = junk.contains(input.mouse);
    boxed(
        junk,
        5.,
        if junk_hover { pal().hover } else { pal().strip },
        if junk_hover { pal().accent } else { pal().line },
    );
    art.glyph(Glyph::Junk, junk.x + 4., junk.y + 7., 20., pal().accent);
    centered(
        &junk_count.to_string(),
        junk.x + 40.,
        junk.y + 24.,
        17.,
        pal().ink,
        true,
    );
    if junk_hover {
        gfx::cursor(CursorIcon::PointingHand);
        let cards = if supply.junk_visible {
            names(&supply.junk)
        } else {
            backs(&supply.junk)
        };
        view.tooltip = Some(format!(
            "Junk: {junk_count} card{}\n{}: {cards}\nClick to see the junk",
            if junk_count == 1 { "" } else { "s" },
            if supply.junk_visible {
                "Cards"
            } else {
                "Backs"
            },
        ));
        if input.click {
            view.popup = Some(Popup::Junk);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_log_stays_open_until_a_separate_dismissal_tap() {
        let ctx = egui::Context::default();
        gfx::install_fonts(&ctx);
        let mut art = Art::default();
        let settings = Settings {
            two_player: true,
            random_expansions: false,
            ..Settings::default()
        };
        let mut game = Game::open(&settings, false, Some(554684)).unwrap();
        for window in [vec2(390., 690.), vec2(844., 390.)] {
            let layout = Layout::new(window, 1, false);
            assert_eq!(layout.log.h, 0.);
            let size = layout.size;
            let viewport = TableViewport {
                layout,
                vis: Rect::new(0., 0., size.x, size.y),
                zoom: 1.,
            };
            let mut view = View::default();
            auto_popup(&game, &mut view);
            assert!(!view.choice_open);
            let mut menu = false;
            let open_log = vec2(size.x - 260., 21.);
            let open_help = vec2(size.x - 194., 21.);
            let popup_w = (size.x - 24.).min(760.);
            let close = vec2((size.x + popup_w) / 2. - 24., layout.opp_y + 26.);
            for (mouse, expected, expected_tab) in [
                (open_log, true, 0),
                (close, false, 0),
                (open_log, true, 0),
                (open_log, false, 0),
                (open_help, true, 1),
                (close, false, 1),
            ] {
                ctx.begin_pass(Default::default());
                gfx::begin(&ctx, Vec2::ZERO, Default::default(), false);
                art.begin_frame(1., false);
                let tap = Input {
                    mouse,
                    click: true,
                    touch: true,
                    ..Input::blocked()
                };
                table(&mut game, &tap, &art, &mut view, &mut menu, viewport);
                gfx::end();
                ctx.end_pass().drop_without_applying_deltas();
                assert_eq!(view.expanded, expected, "{window:?} tap at {mouse:?}");
                assert_eq!(view.tab, expected_tab, "{window:?} tap at {mouse:?}");
            }
        }
        std::fs::remove_file(game.path.clone()).unwrap();
    }
}
