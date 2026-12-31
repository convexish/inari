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
    let portrait = layout.size.y > width;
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
    let status_end = if portrait { width - 282. } else { 264. };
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
    if !view.expanded
        && layout.log.h == 0.
        && input.button(
            "Game log",
            Rect::new(width - 276., 4., 94., 34.),
            true,
            Style::Bar,
        )
    {
        view.tab = 0;
        view.expanded = true;
    }
    let ctrl = gfx::command_down();
    let undo = input.button(
        "Undo",
        Rect::new(width - 176., 4., 78., 34.),
        game.can_undo(),
        Style::Bar,
    ) || (input.keys && ctrl && gfx::key_pressed(KeyCode::Z) && game.can_undo());
    if input.button(
        "Setup",
        Rect::new(width - 92., 4., 82., 34.),
        true,
        Style::Bar,
    ) {
        *menu = true;
    }
    if undo {
        game.undo();
    }
    if portrait && height < 74. {
        return undo;
    }
    let y = if portrait { 40. } else { 5. };
    let mut right = if portrait { width - 10. } else { width - 282. };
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
    let x = if portrait { 12. } else { 270. };
    label(
        &shorten(&info, save_x - x - 10., 16.),
        x,
        y + 21.,
        16.,
        p.bar_ink,
    );
    undo
}

fn summary(game: &Game, own: bool, layout: &Layout, input: &Input, art: &Art, view: &mut View) {
    let player = if own { game.human } else { 1 - game.human };
    let r = layout.mobile_summary(own);
    let landscape = layout.mobile_landscape();
    panel(r);
    let v = &game.view;
    let who = name(player, game.human, game.two_player);
    let color = if player == game.human {
        pal().you
    } else {
        pal().rival
    };
    let active = v.over.is_none() && v.current_player == player;
    let x = r.x + 10.;
    heading(who, x, r.y + 22., 20., color);
    let (zone_x, zone_y) = if landscape {
        if active {
            centered_title("Active", r.right() - 46., r.y + 20., 14., pal().accent);
        }
        (r.x + 4., r.y + 25. + (r.h - 126.) * 0.24)
    } else {
        if active {
            draw_rectangle_lines(r.x, r.y, r.w, r.h, 2., pal().glow);
        }
        (r.x + 58., r.y + 2.)
    };
    if own || !game.two_player {
        let (px, py) = if landscape {
            (x + 44., r.y + 21.)
        } else {
            (x, r.y + 41.)
        };
        label(&format!("P{}", player + 1), px, py, 16., pal().muted);
    }
    let zones = Zone::shown(game, player);
    let step = (r.right() - 4. - zone_x) / zones.len() as f32;
    for (i, zone) in zones.into_iter().enumerate() {
        let cell = Rect::new(zone_x + i as f32 * step, zone_y, step - 3., 44.);
        let cx = cell.center().x;
        art.glyph(zone.glyph(), cx - 11., cell.y + 1., 22., pal().accent);
        let (count, limit) = zone.numbers(game, player);
        let text = count + &limit.unwrap_or_default();
        let font = 20f32.min(20. * (cell.w - 2.) / measure(&text, 20., true).max(1.));
        centered(&text, cx, cell.y + 41., font, pal().ink, true);
        zone_interaction(zone, game, player, cell, input, view);
    }
    // Put the leader highlight beside the icon on each board.
    let a = &v.players[player];
    let b = &v.players[1 - player];
    let columns = ICONS.len() + usize::from(v.age_zero);
    let pitch = (r.w - 8.) / columns as f32;
    let (y, h) = if landscape {
        (r.bottom() - 53. - (r.h - 126.) * 0.22, 48.)
    } else {
        (r.y + 48., 28.)
    };
    for i in 0..columns {
        let cell = Rect::new(r.x + 4. + pitch * i as f32, y, pitch - 3., h);
        let (n, other) = if i == ICONS.len() {
            (a.food, b.food)
        } else {
            (a.icons[i], b.icons[i])
        };
        let lead = n > other;
        if lead {
            boxed(cell, 4., pal().lead.fill, pal().lead.edge);
        }
        let x = cell.center().x - if landscape { 11. } else { 22. };
        if let Some(&icon) = ICONS.get(i) {
            art.icon(icon, x, cell.y + 3., 22.);
        } else {
            art.tile(Key::Food, x, cell.y + 3., 22.);
        }
        centered(
            &n.to_string(),
            cell.center().x + if landscape { 0. } else { 13. },
            cell.y + if landscape { 43. } else { 21. },
            20.,
            if lead {
                pal().lead.ink
            } else if n == 0 {
                pal().muted
            } else {
                pal().ink
            },
            true,
        );
        if cell.contains(input.mouse) {
            let icon = ICONS.get(i).map_or("Food", |icon| icon.name());
            view.tooltip = Some(format!(
                "{} · {who} {n}, {} {other}",
                title_case(icon),
                name(1 - player, game.human, game.two_player)
            ));
        }
    }
}

pub(super) fn middle(game: &Game, input: &Input, art: &Art, view: &mut View, layout: &Layout) {
    summary(game, false, layout, input, art, view);
    summary(game, true, layout, input, art, view);
    let r = layout.mobile_supply();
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
        view.tooltip = Some(format!(
            "Junk: {junk_count} card{}\nClick to see the junk",
            if junk_count == 1 { "" } else { "s" }
        ));
        if input.click {
            view.popup = Some(Popup::Junk);
        }
    }
}

/// Keep the regular turn playable with one tap per action. All option indices
/// are native, including Draw and the suggestions returned by the search.
pub(super) fn action_bar(game: &mut Game, input: &Input, view: &mut View, area: Rect) {
    panel(area);
    let row = inset(area, 5.);
    let mut left = row.x;
    let mut right = row.right();
    let status = |text: &str, color, left: f32, right: f32, view: &mut View| {
        let available = right - left - 12.;
        let short = shorten(text, available, 18.);
        centered(
            &short,
            (left + right) / 2.,
            row.center().y + 6.,
            18.,
            color,
            false,
        );
        if short != text && row.contains(input.mouse) && (left..right).contains(&input.mouse.x) {
            view.tooltip = Some(text.into());
        }
    };
    if let Some(error) = &game.error {
        status(error, pal().error, left, right - 112., view);
        if input.button(
            "Retry",
            Rect::new(right - 108., row.y, 108., row.h),
            true,
            Style::Primary,
        ) {
            game.save();
        }
        return;
    }
    if let Some((outcome, reason)) = &game.view.over {
        let (headline, color) = outcome_headline(game, *outcome);
        status(&format!("{headline} · {reason}"), color, left, right, view);
        return;
    }
    let Some(choice) = game.view.decision.as_ref() else {
        status("Viewing the parent game", pal().muted, left, right, view);
        return;
    };
    if game.two_player && choice.player != game.human {
        status(
            &format!("Player {} has a choice", choice.player + 1),
            pal().rival,
            left,
            right - 150.,
            view,
        );
        if input.button(
            "Switch seats",
            Rect::new(right - 146., row.y, 146., row.h),
            true,
            Style::Primary,
        ) {
            game.switch_seats();
        }
        return;
    }
    if !game.human_turn() {
        status(
            if choice.player == game.human {
                "Stopping the previous search"
            } else {
                "The AI is thinking…"
            },
            pal().rival,
            left,
            right,
            view,
        );
        return;
    }
    if let Some(i) = clicked_option(choice, view) {
        play_option(game, view, i);
        return;
    }
    if view.card_options.is_some() {
        view.choice_open = true;
        view.popup = None;
    }
    let hint = match game.hint {
        Hint::Ready(i) => Some(i),
        _ => None,
    };
    if let Some(i) = choice.draw {
        let draw = Rect::new(left, row.y, 120., row.h);
        let label = plain(&choice.options[i].segs, game.human, game.two_player);
        let picked = if hint == Some(i) {
            boxed(draw, 5., HINT_FILL, HINT_INK);
            hint_badge(vec2(draw.x + 19., draw.center().y), 12.);
            heading(&label, draw.x + 37., draw.center().y + 6., 18., HINT_INK);
            input.click && draw.contains(input.mouse)
        } else {
            input.button_sized(&label, draw, true, Style::Primary, 19.)
        };
        if picked {
            play_option(game, view, i);
            return;
        }
        left = draw.right() + 7.;
    }
    if !choice.direct_only {
        let choose = Rect::new(left, row.y, 120., row.h);
        if input.button_sized("Choose", choose, true, Style::Primary, 19.) {
            view.popup = None;
            view.choice_open = true;
            view.focus_hint = hint.is_some();
        }
        left = choose.right() + 7.;
    }
    if game.hints {
        right -= 116.;
    }
    let text = if let Some(i) = hint {
        plain(&choice.options[i].segs, game.human, game.two_player)
    } else if game.steps() < 2 {
        "Tap a card to meld".into()
    } else if choice.direct_only {
        if game
            .view
            .supply
            .achievements
            .iter()
            .any(|a| a.option.is_some())
        {
            "Tap a card or achievement".into()
        } else if choice.options.len() == 1 && choice.draw.is_some() {
            "Tap Draw".into()
        } else {
            "Tap a highlighted card".into()
        }
    } else {
        plain(&choice.prompt, game.human, game.two_player)
    };
    status(
        &text,
        if hint.is_some() {
            pal().accent
        } else {
            pal().ink
        },
        left,
        right,
        view,
    );
    if game.hints {
        hint_button(game, view, input, Rect::new(right, row.y, 116., row.h), 16.);
    }
}

/// Pack complete, wrapped buttons into pages. Never split an action across pages.
fn option_pages(heights: &[f32], available: f32) -> Vec<std::ops::Range<usize>> {
    let mut pages = Vec::new();
    let mut first = 0;
    let mut used = 0.;
    for (i, &height) in heights.iter().enumerate() {
        if i > first && (used + height > available || i - first == OPTION_KEYS.len()) {
            pages.push(first..i);
            first = i;
            used = 0.;
        }
        used += height;
    }
    pages.push(first..heights.len());
    pages
}

/// Fit the dialog to the visible portion of the table, including after a pinch.
pub(super) fn choice_window(
    game: &mut Game,
    input: &Input,
    art: &Art,
    view: &mut View,
    vis: Rect,
    focus: Option<usize>,
) {
    let Some(choice) = game.view.decision.as_ref() else {
        return;
    };
    let s = (vis.w / 540.).min(vis.h / 500.).min(1.);
    let width = (vis.w - 36. * s).min(580. * s);
    let font = 21. * s;
    let line = 29. * s;
    let text_rows =
        |segs: &[Seg], room| flow(pieces(segs, game.human, game.two_player), room, font);
    let title = text_rows(&choice.prompt, width - 136. * s);
    let header_h = (title.len() as f32 * line + 26. * s).max(68. * s);
    let footer_h = 66. * s;
    let hand = &game.view.players[private_owner(game)].hand;
    let narrowed = view
        .card_options
        .filter(|&id| choice.options.iter().any(|o| o.card == Some(id)));
    let mut order = choice.display_order(hand);
    if let Some(card) = narrowed {
        order.retain(|&i| choice.options[i].card == Some(card));
    }
    let rows: Vec<_> = order
        .iter()
        .map(|&i| text_rows(&choice.options[i].segs, width - 88. * s))
        .collect();
    let heights: Vec<_> = rows
        .iter()
        .map(|lines| lines.len() as f32 * line + 33. * s)
        .collect();
    let pages = option_pages(&heights, vis.h - header_h - footer_h - 32. * s);
    if let Some(index) = focus
        && let Some(position) = order.iter().position(|&i| i == index)
    {
        view.choices_page = pages
            .iter()
            .position(|p| p.contains(&position))
            .unwrap_or(0);
    }
    view.choices_page = view.choices_page.min(pages.len() - 1);
    let page = pages[view.choices_page].clone();
    let footer = game.hints || pages.len() > 1 || narrowed.is_some();
    // Keep the paging buttons still, even on a shorter last page.
    let list_height = pages
        .iter()
        .map(|page| heights[page.clone()].iter().sum::<f32>())
        .fold(0., f32::max);
    let height = header_h + list_height + if footer { footer_h } else { 8. * s };
    let r = Rect::new(
        vis.center().x - width / 2.,
        vis.center().y - height / 2.,
        width,
        height,
    );
    draw_rectangle(vis.x, vis.y, vis.w, vis.h, pal().scrim);
    panel(r);
    let close = Rect::new(r.right() - 108. * s, r.y + 11. * s, 96. * s, 44. * s);
    if input.button_sized("Close", close, true, Style::Secondary, 18. * s)
        || (input.click && !r.contains(input.mouse))
    {
        view.choice_open = false;
        view.card_options = None;
        return;
    }
    let mut y = r.y + (header_h - title.len() as f32 * line) / 2.;
    for row in &title {
        for (x, piece) in row {
            draw_piece(
                piece,
                vec2(r.x + 16. * s + x, y),
                font,
                false,
                input,
                art,
                view,
            );
        }
        y += line;
    }
    y = r.y + header_h;
    let chip_input = Input {
        click: false,
        ..*input
    };
    for (number, pos) in page.enumerate() {
        let index = order[pos];
        let button = Rect::new(r.x + 13. * s, y, width - 26. * s, heights[pos] - 8. * s);
        let hover = button.contains(input.mouse);
        let suggested = game.hint == Hint::Ready(index);
        let badge = vec2(button.x + 26. * s, button.center().y);
        if suggested {
            boxed(button, 6., HINT_FILL, HINT_INK);
            hint_badge(badge, 15. * s);
        } else {
            boxed(
                button,
                6.,
                if hover { pal().hover } else { pal().strip },
                if hover { pal().you } else { pal().line },
            );
            draw_circle(badge.x, badge.y, 14. * s, pal().primary.fill);
            centered_title(
                &(number + 1).to_string(),
                badge.x,
                badge.y + 5. * s,
                14. * s,
                pal().primary.ink,
            );
        }
        if hover {
            gfx::cursor(CursorIcon::PointingHand);
            view.highlight = choice.options[index].card;
        }
        for (line_i, row) in rows[pos].iter().enumerate() {
            for (x, piece) in row {
                let at = vec2(button.x + 52. * s + x, y + 13. * s + line_i as f32 * line);
                if suggested && let Piece::Word(word, bold, _) = piece {
                    draw_str(word, at.x, at.y + font * 1.02, font, HINT_INK, *bold);
                } else {
                    draw_piece(piece, at, font, false, &chip_input, art, view);
                }
            }
        }
        if (hover && input.click) || (input.keys && gfx::key_pressed(OPTION_KEYS[number])) {
            play_option(game, view, index);
            return;
        }
        y += heights[pos];
    }
    let y = r.y + header_h + list_height;
    let control = |offset, w| Rect::new(r.x + offset * s, y + 6. * s, w * s, 44. * s);
    if pages.len() > 1 {
        let end = width / s;
        if input.button_sized(
            "<",
            control(end - 186., 50.),
            view.choices_page > 0,
            Style::Secondary,
            20. * s,
        ) {
            view.choices_page -= 1;
        }
        centered(
            &format!("{}/{}", view.choices_page + 1, pages.len()),
            r.right() - 99. * s,
            y + 34. * s,
            18. * s,
            pal().ink,
            true,
        );
        if input.button_sized(
            ">",
            control(end - 62., 50.),
            view.choices_page + 1 < pages.len(),
            Style::Secondary,
            20. * s,
        ) {
            view.choices_page += 1;
        }
    }
    if narrowed.is_some()
        && input.button_sized(
            "All options",
            control(if game.hints { 150. } else { 13. }, 134.),
            true,
            Style::Secondary,
            17. * s,
        )
    {
        view.card_options = None;
        view.choices_page = 0;
    }
    if game.hints {
        hint_button(game, view, input, control(13., 125.), 17. * s);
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
            let layout = Layout::new(window, 1);
            assert_eq!(layout.log.h, 0.);
            let size = layout.size;
            let viewport = TableViewport {
                layout,
                vis: Rect::new(0., 0., size.x, size.y),
                zoom: 1.,
            };
            let mut view = View::default();
            auto_popup(&game, &mut view, true);
            assert!(!view.choice_open);
            let mut menu = false;
            let open = vec2(size.x - 229., 21.);
            let close = vec2(
                (size.x - (size.x - 24.).min(720.)) / 2. + 246.,
                layout.opp_y + 18.,
            );
            for (mouse, expected) in [(open, true), (close, false), (open, true), (open, false)] {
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
            }
        }
        std::fs::remove_file(game.path.clone()).unwrap();
    }

    #[test]
    fn page_boundaries_respect_wrapped_options_and_shortcuts() {
        assert_eq!(
            option_pages(&[62., 91., 62., 120.], 155.),
            [0..2, 2..3, 3..4]
        );
        assert_eq!(option_pages(&[62.; 11], 1000.), [0..9, 9..11]);
    }

    #[test]
    fn opening_melds_use_hand_taps_then_allow_draw() {
        let settings = Settings {
            two_player: true,
            random_expansions: false,
            ..Settings::default()
        };
        let mut game = Game::open(&settings, false, Some(554683)).unwrap();
        let mut view = View::default();
        for step in 0..2 {
            auto_popup(&game, &mut view, true);
            assert!(!view.choice_open);
            let choice = game.view.decision.as_ref().unwrap();
            assert!(choice.direct_only);
            let hand = &game.view.players[game.human].hand;
            view.clicked_card = Some(hand[step]);
            let index = clicked_option(choice, &mut view).unwrap();
            play_option(&mut game, &mut view, index);
            assert_eq!(game.steps(), step + 1);
        }
        auto_popup(&game, &mut view, true);
        assert!(!view.choice_open);
        let choice = game.view.decision.as_ref().unwrap();
        assert!(choice.direct_only);
        let draw = choice.draw.unwrap();
        let count = game.steps();
        play_option(&mut game, &mut view, draw);
        assert_eq!(game.steps(), count + 1);
        std::fs::remove_file(game.path.clone()).unwrap();
    }
}
