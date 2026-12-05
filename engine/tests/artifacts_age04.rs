//! Age 4 Artifacts (A036-A045): expected outcomes on explicit positions.
use inno_engine::*;

mod common;
use common::*;

const HAND_A: Zone = Zone::Hand(A);
const SCORE_A: Zone = Zone::Score(A);
const SCORE_B: Zone = Zone::Score(B);

#[test]
fn east_india_company_charter_returns_the_chosen_value_everywhere_and_rewards_each_pile() {
    let mut f = Fixture::default();
    let charter = f.card("A036", board(A, Color::Red));
    let a_three = f.plain(Color::Blue, 3, SCORE_A, &[]);
    let b_three = f.plain(Color::Green, 3, SCORE_B, &[]);
    let b_four = f.plain(Color::Green, 4, SCORE_B, &[]);
    let five_a = f.plain(Color::Yellow, 5, base_deck(5), &[]);
    let five_b = f.plain(Color::Yellow, 5, base_deck(5), &[]);
    let three_deck = f.plain(Color::Purple, 3, base_deck(3), &[]);
    let mut game = f.game(Expansions::ARTIFACTS);
    dogma(&mut game, charter);
    let mut menu = 0;
    let (status, events) = play(&mut game, |decision| {
        if let Some(index) = pick_value(decision, 3) {
            menu = decision.options.len();
            assert!(pick_value(decision, 5).is_none(), "no [5]");
            return Some(index);
        }
        Some(0)
    });
    assert_eq!(status, Status::Complete(ReturnValue::Unit));
    // [3] and [4] are scored somewhere; every other value (never [5]) is the
    // same empty choice, offered once.
    assert_eq!(menu, 3);
    let moved = moves(&events);
    assert_eq!(moved.len(), 2 + 4 + 3, "{moved:?}");
    assert!(moved[..2].iter().all(|m| m.0 == Some(Verb::Return)));
    assert!(moved[..2].iter().any(|m| m.1 == a_three) && moved[..2].iter().any(|m| m.1 == b_three));
    assert_eq!(moved[2].1, five_b);
    assert_eq!(moved[3], (Some(Verb::Score), five_b, HAND_A, SCORE_A));
    assert_eq!(moved[4].1, five_a);
    assert_eq!(moved[5], (Some(Verb::Score), five_a, HAND_A, SCORE_A));
    // Only 5s were scored: the [3] deck, returned cards included, is junked.
    assert!(
        moved[6..]
            .iter()
            .all(|m| m.0 == Some(Verb::Junk) && m.2 == base_deck(3))
    );
    assert!(moved[6..].iter().any(|m| m.1 == three_deck));
    assert_eq!(game.position().cards(SCORE_B), &[b_four]);
}

#[test]
fn galleon_atocha_takes_all_scored_cards_of_the_chosen_value_then_a_matching_top() {
    let mut f = Fixture::default();
    let galleon = f.card("A037", board(A, Color::Red));
    let four_top = f.plain(
        Color::Blue,
        4,
        board(B, Color::Blue),
        &sharing_icons("A037"),
    );
    let s4a = f.plain(Color::Green, 4, SCORE_B, &[]);
    let s4b = f.plain(Color::Yellow, 4, SCORE_B, &[]);
    let s6 = f.plain(Color::Purple, 6, SCORE_B, &[]);
    let mut game = f.game(Expansions::ARTIFACTS);
    dogma(&mut game, galleon);
    let (status, events) = play(&mut game, |decision| {
        assert_eq!(decision.player, A);
        pick_value(decision, 4)
    });
    assert_eq!(status, Status::Complete(ReturnValue::Unit));
    let moved = moves(&events);
    assert_eq!(moved.len(), 3, "{moved:?}");
    assert!(
        moved[..2]
            .iter()
            .all(|m| m.0 == Some(Verb::Transfer) && m.3 == SCORE_A)
    );
    assert!(moved[..2].iter().any(|m| m.1 == s4a) && moved[..2].iter().any(|m| m.1 == s4b));
    assert_eq!(
        moved[2],
        (
            Some(Verb::Transfer),
            four_top,
            board(B, Color::Blue),
            board(A, Color::Blue)
        )
    );
    assert_eq!(game.position().cards(SCORE_B), &[s6]);
}

#[test]
fn moses_takes_one_prosperity_top_per_color_and_scores_one_of_its_owners() {
    let mut f = Fixture::default();
    let moses = f.card("A038", board(A, Color::Yellow));
    let a_top = f.plain(Color::Red, 2, board(A, Color::Red), &[Icon::Prosperity]);
    let b_red = f.plain(
        Color::Red,
        3,
        board(B, Color::Red),
        &[Icon::Prosperity, Icon::Prosperity, Icon::Prosperity],
    );
    let b_blue = f.plain(Color::Blue, 1, board(B, Color::Blue), &[Icon::Prosperity]);
    let b_green = f.plain(
        Color::Green,
        1,
        board(B, Color::Green),
        &sharing_icons("A038"),
    );
    let mut game = f.game(Expansions::ARTIFACTS);
    dogma(&mut game, moses);
    let (status, events) = play(&mut game, |decision| option_moving(decision, a_top));
    assert_eq!(status, Status::Complete(ReturnValue::Unit));
    let moved = moves(&events);
    assert_eq!(moved.len(), 3, "{moved:?}");
    assert!(
        moved[..2]
            .iter()
            .all(|m| m.0 == Some(Verb::Transfer) && m.3 == SCORE_A)
    );
    assert!(moved[..2].iter().any(|m| m.1 == b_red) && moved[..2].iter().any(|m| m.1 == b_blue));
    assert_eq!(
        moved[2],
        (Some(Verb::Score), a_top, board(A, Color::Red), SCORE_A)
    );
    assert_eq!(game.position().top(B, Color::Green), Some(b_green));
}

#[test]
fn mona_lisa_scores_and_splays_the_color_when_the_committed_count_is_exact() {
    for (k, succeed) in [(1, true), (0, false)] {
        let mut f = Fixture::default();
        let lisa = f.card("A039", board(A, Color::Yellow));
        f.plain(Color::Red, 1, board(A, Color::Red), &[]);
        f.plain(Color::Red, 2, board(A, Color::Red), &[]);
        let held = f.plain(Color::Red, 3, HAND_A, &[]);
        let others: Vec<_> = (0..4)
            .map(|_| f.plain(Color::Blue, 4, base_deck(4), &[]))
            .collect();
        let red_draw = f.plain(Color::Red, 4, base_deck(4), &[]);
        let mut game = f.game(Expansions::ARTIFACTS);
        dogma(&mut game, lisa);
        let (status, events) = play(&mut game, |decision| {
            decision
                .options
                .iter()
                .position(|o| *o == Alternative::Colors(1 << Color::Red as u8))
                .or_else(|| pick_value(decision, k))
                .or(Some(0))
        });
        assert_eq!(status, Status::Complete(ReturnValue::Unit), "{k}");
        let moved = moves(&events);
        assert_eq!(
            moved.len(),
            5 + if succeed { 2 } else { 6 },
            "{k}: {moved:?}"
        );
        if succeed {
            assert!(moved[5..].iter().all(|m| m.0 == Some(Verb::Score)));
            assert!(
                moved[5..].iter().any(|m| m.1 == held)
                    && moved[5..].iter().any(|m| m.1 == red_draw)
            );
            assert_eq!(game.position().splay(A, Color::Red), Splay::Right);
            assert_eq!(game.position().cards(HAND_A).len(), 4);
        } else {
            assert!(moved[5..].iter().all(|m| m.0 == Some(Verb::Return)));
            assert!(game.position().cards(HAND_A).is_empty());
        }
        let _ = others;
    }
}

#[test]
fn molasses_reef_caravel_returns_the_hand_then_draws_melds_green_and_junks_its_top_green_value() {
    let mut f = Fixture::default();
    let caravel = f.card("A040", board(A, Color::Green));
    let held = f.plain(Color::Blue, 2, HAND_A, &[]);
    let green = f.plain(Color::Green, 4, base_deck(4), &[]);
    let blue = f.plain(Color::Blue, 4, base_deck(4), &[]);
    let red = f.plain(Color::Red, 4, base_deck(4), &[]);
    let four_left = f.plain(Color::Yellow, 4, base_deck(4), &[]);
    let mut game = f.game(Expansions::ARTIFACTS);
    dogma(&mut game, caravel);
    let (status, events) = no_decisions(&mut game);
    assert_eq!(status, Status::Complete(ReturnValue::Unit));
    // No green was drawn, so nothing melds; the top green is Caravel (4)
    // and the rest of the [4] deck is junked.
    assert_eq!(
        moves(&events),
        [
            (Some(Verb::Return), held, HAND_A, base_deck(2)),
            (None, four_left, base_deck(4), HAND_A),
            (None, red, base_deck(4), HAND_A),
            (None, blue, base_deck(4), HAND_A),
            (Some(Verb::Junk), green, base_deck(4), Zone::Junk),
        ]
    );
}

#[test]
fn hunt_lenox_globe_returns_non_green_tops_with_a_small_hand_then_melds() {
    let mut f = Fixture::default();
    let globe = f.card("A041", board(A, Color::Green));
    let red = f.plain(Color::Red, 2, board(A, Color::Red), &[]);
    let blue = f.plain(Color::Blue, 3, board(A, Color::Blue), &[]);
    let held = f.plain(Color::Purple, 1, HAND_A, &[]);
    let five_a = f.plain(Color::Yellow, 5, base_deck(5), &[]);
    let five_b = f.plain(Color::Yellow, 5, base_deck(5), &[]);
    let mut game = f.game(Expansions::ARTIFACTS);
    dogma(&mut game, globe);
    let (status, events) = play(&mut game, |decision| {
        option_moving(decision, five_b).or_else(|| option_moving(decision, held))
    });
    assert_eq!(status, Status::Complete(ReturnValue::Unit));
    let moved = moves(&events);
    assert_eq!(moved.len(), 5, "{moved:?}");
    assert!(moved[..2].iter().any(|m| m.1 == red) && moved[..2].iter().any(|m| m.1 == blue));
    assert_eq!(moved[2].1, five_b);
    assert_eq!(moved[3].1, five_a);
    assert_eq!(
        moved[4],
        (Some(Verb::Meld), five_b, HAND_A, board(A, Color::Yellow))
    );
}

#[test]
fn petition_of_right_takes_one_scored_card_per_authority_color_and_junks_by_authority_count() {
    let mut f = Fixture::default();
    let petition = f.card("A042", board(A, Color::Blue));
    f.plain(
        Color::Red,
        1,
        board(B, Color::Red),
        &[Icon::Authority, Icon::Authority, Icon::Authority],
    );
    f.plain(Color::Green, 1, board(B, Color::Green), &[Icon::Authority]);
    f.plain(
        Color::Yellow,
        1,
        board(B, Color::Yellow),
        &sharing_icons("A042"),
    );
    let s1 = f.plain(Color::Purple, 1, SCORE_B, &[]);
    let s2 = f.plain(Color::Purple, 2, SCORE_B, &[]);
    let s3 = f.plain(Color::Purple, 3, SCORE_B, &[]);
    // A's Authority count (a red top plus Petition's own) picks the junk.
    f.plain(
        Color::Red,
        1,
        board(A, Color::Red),
        &[Icon::Authority, Icon::Authority],
    );
    let authority = 2 + Card::from_code("A042")
        .unwrap()
        .printed_icon_count(Icon::Authority) as u8;
    let ach = f.plain(Color::Green, authority, Zone::AvailableAchievements, &[]);
    let mut game = f.game(Expansions::ARTIFACTS);
    dogma(&mut game, petition);
    let (status, events) = play(&mut game, |decision| {
        option_moving(decision, s1).or_else(|| option_moving(decision, s2))
    });
    assert_eq!(status, Status::Complete(ReturnValue::Unit));
    let moved = moves(&events);
    assert_eq!(moved.len(), 3, "{moved:?}");
    assert!(
        moved[..2]
            .iter()
            .all(|m| m.0 == Some(Verb::Transfer) && m.3 == SCORE_A)
    );
    assert_eq!(
        moved[2],
        (
            Some(Verb::Junk),
            ach,
            Zone::AvailableAchievements,
            Zone::Junk
        )
    );
    assert_eq!(game.position().cards(SCORE_B), &[s3]);
}

#[test]
fn delft_pocket_telescope_reveals_a_drawn_card_sharing_an_icon_or_returns_both_and_repeats() {
    let mut f = Fixture::default();
    let telescope = f.card("A043", board(A, Color::Blue));
    let returned = f.plain(Color::Red, 2, SCORE_A, &[Icon::Authority]);
    // First pair: no shared icon; second pair: the [6] shares Authority.
    let six_hit = f.plain(Color::Green, 6, base_deck(6), &[Icon::Authority]);
    let five_second = f.plain(Color::Green, 5, base_deck(5), &[Icon::Health]);
    let six_miss = f.plain(Color::Yellow, 6, base_deck(6), &[Icon::Concept]);
    let five_miss = f.plain(Color::Yellow, 5, base_deck(5), &[Icon::Health]);
    let mut game = f.game(Expansions::ARTIFACTS);
    dogma(&mut game, telescope);
    let (status, events) = play(&mut game, |_| Some(0));
    assert_eq!(status, Status::Complete(ReturnValue::Unit));
    let moved = moves(&events);
    assert_eq!(
        moved[0],
        (Some(Verb::Return), returned, SCORE_A, base_deck(2))
    );
    assert_eq!(moved[1].1, five_miss);
    assert_eq!(moved[2].1, six_miss);
    assert!(moved[3..5].iter().all(|m| m.0 == Some(Verb::Return)));
    // The repeat returns another score card first: none left, so it stops.
    assert_eq!(moved.len(), 5, "{moved:?}");
    let _ = (six_hit, five_second);

    // A hit on the first pair: reveal it and stop.
    let mut f = Fixture::default();
    let telescope = f.card("A043", board(A, Color::Blue));
    f.plain(Color::Red, 2, SCORE_A, &[Icon::Authority]);
    let six_hit = f.plain(Color::Green, 6, base_deck(6), &[Icon::Authority]);
    f.plain(Color::Yellow, 5, base_deck(5), &[Icon::Health]);
    let mut game = f.game(Expansions::ARTIFACTS);
    dogma(&mut game, telescope);
    let (status, events) = play(&mut game, |_| Some(0));
    assert_eq!(status, Status::Complete(ReturnValue::Unit));
    assert_eq!(moves(&events).len(), 3);
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::Revealed { card, .. } if *card == six_hit))
    );
    assert_eq!(game.position().cards(HAND_A).len(), 2);
}

#[test]
fn cross_of_coronado_wins_with_exactly_five_cards_of_five_colors() {
    for (colors, wins) in [
        (
            [
                Color::Red,
                Color::Blue,
                Color::Green,
                Color::Yellow,
                Color::Purple,
            ],
            true,
        ),
        (
            [
                Color::Red,
                Color::Red,
                Color::Green,
                Color::Yellow,
                Color::Purple,
            ],
            false,
        ),
    ] {
        let mut f = Fixture::default();
        let cross = f.card("A044", board(A, Color::Purple));
        for color in colors {
            f.plain(color, 1, HAND_A, &[]);
        }
        let mut game = f.game(Expansions::ARTIFACTS);
        dogma(&mut game, cross);
        let (status, events) = no_decisions(&mut game);
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e, Event::Revealed { .. }))
                .count(),
            5
        );
        assert_eq!(
            status,
            if wins {
                Status::Winner(A)
            } else {
                Status::Complete(ReturnValue::Unit)
            }
        );
    }
}

#[test]
fn abell_gallery_harpsichord_draws_and_scores_each_unique_top_value_ascending() {
    let mut f = Fixture::default();
    let harpsichord = f.card("A045", board(A, Color::Purple));
    f.plain(Color::Red, 1, board(A, Color::Red), &[]);
    f.plain(Color::Blue, 3, board(A, Color::Blue), &[]);
    f.plain(Color::Green, 3, board(A, Color::Green), &[]);
    f.plain(Color::Yellow, 5, board(A, Color::Yellow), &[]);
    let one = f.plain(Color::Red, 1, base_deck(1), &[]);
    let three = f.plain(Color::Red, 3, base_deck(3), &[]);
    let four = f.plain(Color::Red, 4, base_deck(4), &[]);
    let five = f.plain(Color::Red, 5, base_deck(5), &[]);
    let mut game = f.game(Expansions::ARTIFACTS);
    dogma(&mut game, harpsichord);
    let (status, events) = no_decisions(&mut game);
    assert_eq!(status, Status::Complete(ReturnValue::Unit));
    // Harpsichord's own 4 is unique too: 1, 4 and 5 ascending; the 3 is twice.
    assert_eq!(
        moves(&events),
        [
            (None, one, base_deck(1), HAND_A),
            (Some(Verb::Score), one, HAND_A, SCORE_A),
            (None, four, base_deck(4), HAND_A),
            (Some(Verb::Score), four, HAND_A, SCORE_A),
            (None, five, base_deck(5), HAND_A),
            (Some(Verb::Score), five, HAND_A, SCORE_A),
        ]
    );
    let _ = three;
}

fn pick_count(decision: &Decision, count: u16) -> Option<usize> {
    decision
        .options
        .iter()
        .position(|o| *o == Alternative::Count(count))
}

fn pick_red(decision: &Decision) -> Option<usize> {
    decision
        .options
        .iter()
        .position(|o| *o == Alternative::Colors(1 << Color::Red as u8))
}

#[test]
fn mona_lisa_offers_the_literal_final_count_when_a_figure_can_change_the_hand() {
    // Marie Curie's extra 9 after each escalating draw makes ten draws of
    // which seven are red: only the literal count 7 can succeed.
    let mut f = Fixture::default();
    let lisa = f.card("A039", Zone::Junk);
    f.plain(Color::Red, 1, board(A, Color::Red), &[]);
    f.plain(Color::Red, 2, board(A, Color::Red), &[]);
    f.top_figure(Figure::MarieCurie, A);
    for age in 4..=8 {
        f.plain(Color::Red, age, base_deck(age), &[]);
    }
    for color in [
        Color::Red,
        Color::Red,
        Color::Blue,
        Color::Blue,
        Color::Green,
    ] {
        f.plain(color, 9, base_deck(9), &[]);
    }
    // The enabled catalog's red cards (49 in a real Base + Figures game;
    // this fixture's roster here), plus the impossible count above them.
    let reds = f
        .cards
        .iter()
        .filter(|card| card.color == Color::Red)
        .count();
    let mut game = f.game(Expansions::ARTIFACTS.union(Expansions::FIGURES));
    game.self_execute(lisa, Context::new(A)).unwrap();
    let mut offered = Vec::new();
    let (status, events) = play(&mut game, |decision| {
        if let Some(index) = pick_red(decision) {
            return Some(index);
        }
        if decision.options.contains(&Alternative::Count(0)) {
            offered = decision.options.clone();
            return pick_count(decision, 7);
        }
        // Figures in play: the player orders the scores.
        Some(0)
    });
    assert_eq!(status, Status::Complete(ReturnValue::Unit));
    assert_eq!(
        offered,
        (0..=reds as u16 + 1)
            .map(Alternative::Count)
            .collect::<Vec<_>>()
    );
    let moved = moves(&events);
    assert_eq!(moved.iter().filter(|m| m.0.is_none()).count(), 10);
    let scored: Vec<_> = moved.iter().filter(|m| m.0 == Some(Verb::Score)).collect();
    assert_eq!(scored.len(), 7);
    assert!(
        scored
            .iter()
            .all(|m| game.position().card(m.1).color == Color::Red)
    );
    assert_eq!(game.position().splay(A, Color::Red), Splay::Right);

    // An unrelated Figure keeps the drawn-count menu.
    let mut f = Fixture::default();
    let lisa = f.card("A039", Zone::Junk);
    f.top_figure(Figure::Michelangelo, A);
    for _ in 0..5 {
        f.plain(Color::Red, 4, base_deck(4), &[]);
    }
    let mut game = f.game(Expansions::ARTIFACTS.union(Expansions::FIGURES));
    game.self_execute(lisa, Context::new(A)).unwrap();
    let mut offered = Vec::new();
    let (status, events) = play(&mut game, |decision| {
        if let Some(index) = pick_red(decision) {
            return Some(index);
        }
        if decision.options.contains(&Alternative::Value(6)) {
            offered = decision.options.clone();
            return pick_value(decision, 5);
        }
        Some(0)
    });
    assert_eq!(status, Status::Complete(ReturnValue::Unit));
    assert_eq!(offered, (0..=6).map(Alternative::Value).collect::<Vec<_>>());
    assert_eq!(
        moves(&events)
            .iter()
            .filter(|m| m.0 == Some(Verb::Score))
            .count(),
        5
    );

    // Meiji's borrowed hand on the executor's own board: literal menu.
    let mut f = Fixture::default();
    let lisa = f.card("A039", board(A, Color::Yellow));
    f.top_figure(Figure::EmperorMeiji, A);
    for _ in 0..5 {
        f.plain(Color::Red, 4, base_deck(4), &[]);
    }
    let mut game = f.game(Expansions::ARTIFACTS.union(Expansions::FIGURES));
    dogma(&mut game, lisa);
    let mut literal = false;
    let (status, _) = play(&mut game, |decision| {
        if let Some(index) = pick_red(decision) {
            return Some(index);
        }
        literal |= decision.options.contains(&Alternative::Count(0));
        pick_count(decision, 5).or(Some(0))
    });
    assert_eq!(status, Status::Complete(ReturnValue::Unit));
    assert!(literal);
    assert_eq!(game.position().cards(SCORE_A).len(), 5);
}

#[test]
fn promoted_mona_lisa_during_first_regular_meld_keeps_drawn_count_menu_with_fu_xi() {
    let modes = Expansions::ARTIFACTS
        .union(Expansions::ECHOES)
        .union(Expansions::FIGURES);

    // Promoting Mona Lisa during the first regular Meld runs a free Dogma
    // action while `regular_actions_started` is still 1. Fu Xi cannot fire
    // during a free action, so Mona Lisa keeps its 7-option drawn-count menu.
    let mut f = Fixture::default();
    f.top_figure(Figure::FuXi, A);
    let melded = f.plain(Color::Blue, 4, HAND_A, &[]);
    let lisa = f.card("A039", Zone::Forecast(A));
    for _ in 0..5 {
        f.plain(Color::Red, 4, base_deck(4), &[]);
        f.plain(Color::Yellow, 2, base_deck(2), &[]);
    }
    let mut game = f.game(modes);
    game.take_action(Action::Meld { card: melded }, ActionKind::Regular)
        .unwrap();
    let mut offered = Vec::new();
    let (status, events) = play(&mut game, |decision| {
        if let Some(index) = pick_red(decision) {
            return Some(index);
        }
        if decision.options.contains(&Alternative::Value(6))
            || decision.options.contains(&Alternative::Count(0))
        {
            offered = decision.options.clone();
            return pick_value(decision, 5).or_else(|| pick_count(decision, 5));
        }
        Some(0)
    });
    assert_eq!(status, Status::Complete(ReturnValue::Unit));
    assert_eq!(game.position().regular_actions_started(), 1);
    assert_eq!(game.position().top(A, Color::Yellow), Some(lisa));
    assert_eq!(offered, (0..=6).map(Alternative::Value).collect::<Vec<_>>());
    assert!(
        events
            .iter()
            .all(|e| !matches!(e, Event::Moved(m) if m.inside_karma))
    );
    assert_eq!(game.position().cards(base_deck(2)).len(), 5);
    assert_eq!(game.position().cards(SCORE_A).len(), 5);

    // Contrast: an actual first regular Dogma of Mona Lisa DOES trigger Fu Xi,
    // so Mona Lisa switches to the literal final-count menu.
    let mut f = Fixture::default();
    f.top_figure(Figure::FuXi, A);
    let lisa = f.card("A039", board(A, Color::Yellow));
    for _ in 0..5 {
        f.plain(Color::Red, 4, base_deck(4), &[]);
        f.plain(Color::Yellow, 2, base_deck(2), &[]);
    }
    let reds = f
        .cards
        .iter()
        .filter(|card| card.color == Color::Red)
        .count();
    let mut game = f.game(modes);
    dogma(&mut game, lisa);
    let mut offered = Vec::new();
    let (status, events) = play(&mut game, |decision| {
        if let Some(index) = pick_red(decision) {
            return Some(index);
        }
        if decision.options.contains(&Alternative::Value(6))
            || decision.options.contains(&Alternative::Count(0))
        {
            offered = decision.options.clone();
            return pick_count(decision, 5).or_else(|| pick_value(decision, 5));
        }
        Some(0)
    });
    assert_eq!(status, Status::Complete(ReturnValue::Unit));
    assert_eq!(
        offered,
        (0..=reds as u16 + 1)
            .map(Alternative::Count)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        events
            .iter()
            .filter(
                |e| matches!(e, Event::Moved(m) if m.inside_karma && m.verb == Some(Verb::Score))
            )
            .count(),
        5
    );
    assert!(game.position().cards(base_deck(2)).is_empty());
}
