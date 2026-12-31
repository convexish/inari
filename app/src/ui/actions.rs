//! Shared turn controls and the paged list of legal moves.
use super::*;

/// Keep the regular turn playable with one tap per action. All option indices
/// are native, including Draw and the suggestions returned by the search.
pub(super) fn action_bar(game: &mut Game, input: &Input, view: &mut View, area: Rect) {
    panel(area);
    let row = inset(area, 5.);
    let mut left = row.x;
    let mut right = row.right();
    let over_status =
        |left, right| row.contains(input.mouse) && (left..right).contains(&input.mouse.x);
    let status = |text: &str, color, left: f32, right: f32, view: &mut View| {
        let available = right - left - 12.;
        if available <= 0. || text.is_empty() {
            return;
        }
        let size = (18f32)
            .min(18. * available / measure(text, 18., false).max(1.))
            .max(13.);
        let x = (left + right) / 2.;
        let y = row.center().y + size * 0.34;
        if measure(text, size, false) > available
            && let [first, second] = lines(text, available, size).as_slice()
            && measure(first, size, false).max(measure(second, size, false)) <= available
        {
            centered(first, x, y - size * 0.63, size, color, false);
            centered(second, x, y + size * 0.63, size, color, false);
            return;
        }
        let short = shorten(text, available, size);
        centered(&short, x, y, size, color, false);
        if short != text && over_status(left, right) {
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
                "Thinking"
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
    // Keep the table's number shortcuts in the same hand order as All moves.
    // An open list handles its own page of shortcuts.
    if input.keys
        && !view.choice_open
        && let Some(key) = OPTION_KEYS.iter().position(|&k| gfx::key_pressed(k))
    {
        let hand = &game.view.players[private_owner(game)].hand;
        if let Some(&index) = choice.display_order(hand).get(key) {
            play_option(game, view, index);
            return;
        }
    }
    let hint = match game.hint {
        Hint::Ready(i) => Some(i),
        _ => None,
    };
    // Long actions share the bar with Draw or Decline. On narrow screens
    // use the full row for the controls, including a possible Hint button.
    let splay = choice.single_splay();
    let actions = [choice.draw, splay, choice.decline, choice.decree];
    let extra = if splay.is_some() { 72. } else { 48. };
    let compact = (splay.is_some() || choice.decree.is_some()) && row.w < 660.;
    let width = if compact {
        let count = (actions.iter().flatten().count() + 1 + usize::from(game.hints)) as f32;
        (row.w - extra - (count - 1.) * 7.) / count
    } else {
        120.
    };
    for i in actions.into_iter().flatten() {
        let w = if Some(i) == splay.or(choice.decree) {
            width + extra
        } else {
            width
        };
        let action = Rect::new(left, row.y, w, row.h);
        let label = plain(&choice.options[i].segs, game.human, game.two_player);
        let fit = |size: f32, padding| {
            size.min(size * (w - padding) / measure(&label, size, true).max(1.))
        };
        let picked = if hint == Some(i) {
            boxed(action, 5., HINT_FILL, HINT_INK);
            hint_badge(vec2(action.x + 19., action.center().y), 12.);
            let size = fit(18., 43.);
            heading(
                &label,
                action.x + 37.,
                action.center().y + size * 0.34,
                size,
                HINT_INK,
            );
            input.click && action.contains(input.mouse)
        } else {
            input.button_sized(&label, action, true, Style::Primary, fit(19., 18.))
        };
        if picked {
            play_option(game, view, i);
            return;
        }
        left = action.right() + 7.;
    }
    let moves = Rect::new(left, row.y, width, row.h);
    if input.button_sized("All moves", moves, true, Style::Secondary, 19.)
        || (input.keys && !gfx::command_down() && gfx::key_pressed(KeyCode::M))
    {
        view.popup = None;
        view.card_options = None;
        view.choices_page = 0;
        view.choice_open = true;
        view.focus_hint = hint.is_some();
    }
    left = moves.right() + 7.;
    let hint_w = if compact { width } else { 116. };
    if game.hints {
        right -= hint_w;
    }
    let available = right - left - 12.;
    let text = if let Some(i) = hint {
        plain(&choice.options[i].segs, game.human, game.two_player)
    } else if game.steps() < 2 {
        "Meld a card".into()
    } else if choice.direct_only {
        String::new()
    } else if splay.is_some() {
        // The action is already spelled out on the button.
        match choice.prompt.first() {
            Some(source @ Seg::Card(_)) => {
                plain(std::slice::from_ref(source), game.human, game.two_player)
            }
            _ => String::new(),
        }
    } else {
        let prompt = plain(&choice.prompt, game.human, game.two_player);
        // Direct card choices can leave this as the only instruction.
        // Drop the effect source before cutting off the action.
        if measure(&prompt, 13., false) > available
            && let Some(Seg::Strong(action)) = choice.prompt.last()
        {
            if over_status(left, right) {
                view.tooltip = Some(prompt);
            }
            action.clone()
        } else {
            prompt
        }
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
        hint_button(
            game,
            view,
            input,
            Rect::new(right, row.y, hint_w, row.h),
            16.,
        );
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
    let narrowed = view
        .card_options
        .filter(|&id| choice.options.iter().any(|o| o.card == Some(id)));
    let direction = [Seg::Strong("Choose a direction".into())];
    let prompt = if narrowed.is_some() && choice.options.iter().any(|o| o.splay.is_some()) {
        &direction[..]
    } else {
        &choice.prompt
    };
    let title = text_rows(prompt, width - 136. * s);
    let header_h = (title.len() as f32 * line + 26. * s).max(68. * s);
    let footer_h = 66. * s;
    let hand = &game.view.players[private_owner(game)].hand;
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
        || (input.keys && !gfx::command_down() && gfx::key_pressed(KeyCode::M))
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
            "All moves",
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

    fn replay(seed: u64, steps: usize) -> Game {
        let settings = Settings {
            two_player: true,
            random_expansions: false,
            hints: true,
            echoes: true,
            cities: true,
            unseen: true,
            artifacts: true,
            figures: true,
            ..Settings::default()
        };
        let mut game = Game::open(&settings, false, Some(seed)).unwrap();
        let mut rng = inno_engine::Rng::new(seed);
        for _ in 0..steps {
            let count = game.view.decision.as_ref().unwrap().options.len();
            game.choose_option((rng.next_u64() % count as u64) as usize);
        }
        game
    }

    #[test]
    fn narrow_bar_keeps_the_action_visible_for_direct_card_choices() {
        let ctx = egui::Context::default();
        gfx::install_fonts(&ctx);
        for (step, action) in [
            (26, "Choose a card to meld"),
            (28, "Choose a card to return"),
        ] {
            let mut game = replay(1, step);
            let area = Layout::new(vec2(844., 390.), game.view.supply.decks.len(), true).choices;
            for hints in [true, false] {
                game.hints = hints;
                let mut view = View::default();
                auto_popup(&game, &mut view);
                assert!(!view.choice_open);
                ctx.begin_pass(Default::default());
                gfx::begin(&ctx, Vec2::ZERO, Default::default(), false);
                action_bar(&mut game, &Input::blocked(), &mut view, area);
                gfx::end();
                let output = ctx.end_pass();
                let shown = output
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        egui::Shape::Text(t) => Some(t.galley.text()),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                assert!(shown.contains(action), "{shown}");
                output.drop_without_applying_deltas();
            }
            std::fs::remove_file(&game.path).unwrap();
        }
    }

    #[test]
    fn compact_decree_bar_leaves_safe_hint_on_the_correct_slot() {
        let ctx = egui::Context::default();
        gfx::install_fonts(&ctx);
        let mut art = Art::default();
        art.begin_frame(1., false);
        let mut game = replay(15, 285);
        let layout = Layout::new(vec2(844., 390.), game.view.supply.decks.len(), true);
        let player = game.human;
        let anchor = Rect::new(40., 40., 60., 28.);
        let popup = safe_popup_rect(anchor, 2, layout.size.x);
        for slot in 0..2 {
            let index = game.view.players[player].safe[slot].option.unwrap();
            let choice = game.view.decision.as_ref().unwrap();
            assert!(choice.decree.is_some());
            assert!(choice.options[index].card.is_none());
            game.hint = Hint::Ready(index);
            assert!(Zone::Safe.has_hint(&game, player, None));
            assert!(!Zone::Safe.has_hint(&game, 1 - player, None));
            ctx.begin_pass(Default::default());
            gfx::begin(&ctx, Vec2::ZERO, Default::default(), false);
            let mut view = View::default();
            auto_popup(&game, &mut view);
            assert!(!view.choice_open);
            action_bar(&mut game, &Input::blocked(), &mut view, layout.choices);
            let hover = Input {
                mouse: anchor.center(),
                ..Input::blocked()
            };
            zone_interaction(Zone::Safe, &game, player, anchor, &hover, &mut view);
            safe_popup(&mut game, &hover, &art, &mut view, false, layout.size.x);
            gfx::end();
            let output = ctx.end_pass();
            let badges: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Circle(c) if c.fill == HINT_FILL.into() => Some(c.center),
                    _ => None,
                })
                .collect();
            assert_eq!(badges.len(), 1);
            let x = popup.x + 12. + slot as f32 * 118.;
            assert!((x..x + 108.).contains(&badges[0].x));
            output.drop_without_applying_deltas();
        }
        std::fs::remove_file(&game.path).unwrap();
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
    fn single_splay_works_from_the_bar_or_the_stack_and_can_be_declined() {
        let ctx = egui::Context::default();
        gfx::install_fonts(&ctx);
        ctx.begin_pass(Default::default());
        gfx::begin(&ctx, Vec2::ZERO, Default::default(), false);
        let mut art = Art::default();
        art.begin_frame(1., false);
        let settings = Settings {
            two_player: true,
            random_expansions: false,
            hints: true,
            ..Settings::default()
        };
        let mut game = Game::open(&settings, false, Some(405015)).unwrap();
        for i in [0, 0, 1, 1, 2, 1, 2, 2, 0, 2, 0, 6, 1, 0] {
            game.choose_option(i);
        }
        let layout = Layout::new(vec2(844., 390.), 1, false);
        let area = layout.choices;
        let green = stack_index(CardColor::Green);
        let stack = layout.board_rect(green, layout.own_y);
        let button = |offset| vec2(area.x + offset, area.center().y);
        for (mouse, expected) in [(button(75.), 0), (button(230.), 1), (stack.center(), 0)] {
            let mut view = View::default();
            auto_popup(&game, &mut view);
            assert!(!view.choice_open);
            let choice = game.view.decision.as_ref().unwrap();
            assert_eq!(choice.single_splay(), Some(0));
            assert_eq!(choice.decline, Some(1));
            assert_eq!(choice.options[0].splay, Some(Splay::Left));
            game.hint = Hint::Ready(0);
            let tap = Input {
                mouse,
                click: true,
                touch: true,
                ..Input::blocked()
            };
            board(
                &game,
                game.human,
                layout.own_y,
                &tap,
                &art,
                &mut view,
                &layout,
            );
            action_bar(&mut game, &tap, &mut view, area);
            let saved = std::fs::read_to_string(&game.path).unwrap();
            assert!(saved.trim_end().ends_with(&format!("choice {expected}")));
            assert_eq!(game.steps(), 15);
            game.undo();
        }
        std::fs::remove_file(&game.path).unwrap();
        gfx::end();
        ctx.end_pass().drop_without_applying_deltas();
    }

    #[test]
    fn multiple_splays_target_the_right_players_stacks() {
        let settings = Settings {
            two_player: true,
            random_expansions: false,
            figures: true,
            echoes: true,
            artifacts: true,
            ..Settings::default()
        };
        let mut game = Game::open(&settings, false, Some(405266)).unwrap();
        for i in [0, 0, 2, 0, 1, 2, 0, 3, 4, 1, 0, 3, 2, 0, 2, 0, 3, 7, 0] {
            game.choose_option(i);
        }
        let mut view = View::default();
        auto_popup(&game, &mut view);
        assert!(!view.choice_open);
        let choice = game.view.decision.as_ref().unwrap();
        assert_eq!(choice.single_splay(), None);
        for (index, (player, color)) in [
            (0, CardColor::Blue),
            (0, CardColor::Green),
            (1, CardColor::Purple),
        ]
        .into_iter()
        .enumerate()
        {
            let top = game.view.players[player].stacks[stack_index(color)]
                .top()
                .unwrap();
            assert!(legal_card(&game, top));
            view.clicked_card = Some(top);
            assert_eq!(clicked_option(choice, &mut view), Some(index));
        }
        std::fs::remove_file(&game.path).unwrap();
    }

    #[test]
    fn decree_is_on_the_bar_until_the_player_chooses_to_issue_one() {
        let ctx = egui::Context::default();
        gfx::install_fonts(&ctx);
        ctx.begin_pass(Default::default());
        gfx::begin(&ctx, Vec2::ZERO, Default::default(), false);
        let settings = Settings {
            two_player: true,
            random_expansions: false,
            figures: true,
            hints: true,
            ..Settings::default()
        };
        let mut game = Game::open(&settings, false, Some(216367)).unwrap();
        // Player 2 can now issue either Expansion or Rivalry.
        for i in [
            1, 1, 1, 0, 2, 2, 2, 3, 4, 0, 1, 1, 3, 1, 3, 1, 5, 3, 2, 6, 0, 3,
        ] {
            game.choose_option(i);
        }
        let mut view = View::default();
        auto_popup(&game, &mut view);
        assert!(!view.choice_open);
        let choice = game.view.decision.as_ref().unwrap();
        assert!(choice.draw.is_some());
        let decree = choice.decree.unwrap();
        game.hint = Hint::Ready(decree);
        let area = Layout::new(vec2(844., 390.), 2, false).choices;
        let click = |offset| Input {
            mouse: vec2(area.x + offset, area.center().y),
            click: true,
            ..Input::blocked()
        };
        action_bar(&mut game, &click(330.), &mut view, area);
        assert!(view.choice_open);
        assert_eq!(game.steps(), 22);
        view.choice_open = false;
        action_bar(&mut game, &click(190.), &mut view, area);
        assert_eq!(game.steps(), 23);
        auto_popup(&game, &mut view);
        assert!(view.choice_open);
        let choice = game.view.decision.as_ref().unwrap();
        assert_eq!(choice.decree, None);
        assert_eq!(plain(&choice.prompt, game.human, true), "Choose a Decree");
        assert_eq!(choice.options.len(), 2);
        std::fs::remove_file(&game.path).unwrap();
        gfx::end();
        ctx.end_pass().drop_without_applying_deltas();
    }

    #[test]
    fn optional_showcase_is_direct_and_a_branch_opens_the_list_once() {
        let ctx = egui::Context::default();
        gfx::install_fonts(&ctx);
        ctx.begin_pass(Default::default());
        gfx::begin(&ctx, Vec2::ZERO, Default::default(), false);
        let settings = Settings {
            two_player: true,
            random_expansions: false,
            figures: true,
            cities: true,
            echoes: true,
            artifacts: true,
            unseen: true,
            ..Settings::default()
        };
        let mut game = Game::open(&settings, false, Some(211585)).unwrap();
        let mut view = View::default();
        for i in [1, 1, 1, 0, 2, 2, 2, 2, 2, 3, 1] {
            game.choose_option(i);
        }
        let choice = game.view.decision.as_ref().unwrap();
        assert_eq!(choice.decline, Some(1));
        assert_eq!(
            choice.options[0].card,
            game.view.players[game.human].display
        );
        auto_popup(&game, &mut view);
        assert!(!view.choice_open);

        let area = Layout::new(vec2(1366., 768.), 6, true).choices;
        let click = |offset| Input {
            mouse: vec2(area.x + offset, area.center().y),
            click: true,
            ..Input::blocked()
        };
        action_bar(&mut game, &click(190.), &mut view, area);
        assert!(view.choice_open);
        assert_eq!(game.steps(), 11);
        view.choice_open = false;
        action_bar(&mut game, &click(64.), &mut view, area);
        let saved = std::fs::read_to_string(&game.path).unwrap();
        assert!(saved.trim_end().ends_with("choice 1"));
        for i in [3, 1, 2, 1, 1, 3] {
            game.choose_option(i);
        }
        assert_eq!(game.view.decision.as_ref().unwrap().decline, None);
        auto_popup(&game, &mut view);
        assert!(view.choice_open);
        view.choice_open = false;
        auto_popup(&game, &mut view);
        assert!(!view.choice_open);
        action_bar(&mut game, &click(64.), &mut view, area);
        assert!(view.choice_open);
        assert_eq!(game.steps(), 18);
        std::fs::remove_file(&game.path).unwrap();
        gfx::end();
        ctx.end_pass().drop_without_applying_deltas();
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
            auto_popup(&game, &mut view);
            assert!(!view.choice_open);
            let choice = game.view.decision.as_ref().unwrap();
            assert!(choice.direct_only);
            let hand = &game.view.players[game.human].hand;
            view.clicked_card = Some(hand[step]);
            let index = clicked_option(choice, &mut view).unwrap();
            play_option(&mut game, &mut view, index);
            assert_eq!(game.steps(), step + 1);
        }
        auto_popup(&game, &mut view);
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
