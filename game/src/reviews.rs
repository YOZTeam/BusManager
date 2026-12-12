//! Customer reviews: riders judge the service (waiting, cleanliness, bus condition, ticket prices,
//! comfort, shelters). The reviews feed a 1-5 star reputation that moves the number of riders.
//! The panel opens when the company name in the bottom-left card is clicked.

use bevy::{prelude::*, ui::FocusPolicy};

use crate::{
    company::{spawn_logo, Company, LogoIcons},
    ops::GameClock,
    style,
    ui::{button, text, Action, BtnKind, GameUi, UiAction, UiFonts},
};

pub use busmanager_sim::reviews::*;

pub fn review_actions(mut events: EventReader<UiAction>, mut rev: ResMut<Reviews>) {
    for UiAction(a) in events.read() {
        if *a == Action::ToggleCompany {
            rev.open = !rev.open;
            rev.version += 1;
        }
    }
}

#[derive(Component)]
pub struct ReviewModal;

fn stars(n: f32) -> String {
    let full = n.round().clamp(0.0, 5.0) as usize;
    format!("{}{}", "★".repeat(full), "☆".repeat(5 - full))
}

#[allow(clippy::too_many_arguments)]
pub fn review_ui(
    mut commands: Commands,
    fonts: Res<UiFonts>,
    rev: Res<Reviews>,
    company: Res<Company>,
    logos: Res<LogoIcons>,
    feed: Res<crate::social::Feed>,
    clock: Res<GameClock>,
    existing: Query<Entity, With<ReviewModal>>,
    mut last: Local<Option<(u32, bool, u32, u8, u64)>>,
) {
    let key = (rev.version, rev.open, feed.version, feed.tab, clock.day());
    if *last == Some(key) {
        return;
    }
    *last = Some(key);
    for e in &existing {
        commands.entity(e).despawn();
    }
    if !rev.open {
        return;
    }
    let f = &*fonts;
    let mult = (rev.demand_mult() - 1.0) * 100.0;
    commands
        .spawn((
            ReviewModal,
            GameUi,
            Interaction::default(),
            FocusPolicy::Block,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.55)),
            GlobalZIndex(60),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: Val::Px(560.0),
                    max_width: Val::Percent(96.0),
                    max_height: Val::Vh(88.0),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(10.0),
                    padding: UiRect::all(Val::Px(18.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BackgroundColor(style::PANEL_SOLID),
                style::panel_shadow(),
                BorderColor(style::ACCENT),
                BorderRadius::all(Val::Px(14.0)),
            ))
            .with_children(|p| {
                p.spawn(Node {
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|h| {
                    h.spawn(Node {
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(12.0),
                        ..default()
                    })
                    .with_children(|l| {
                        spawn_logo(l, &company, &logos, 52.0);
                        l.spawn((
                            Node {
                                flex_direction: FlexDirection::Column,
                                ..default()
                            },
                            children![
                                text(f, true, 22.0, style::TEXT, company.name.clone()),
                                text(
                                    f,
                                    false,
                                    12.0,
                                    style::MUTED,
                                    format!("{} reviews so far", rev.total)
                                ),
                            ],
                        ));
                    });
                    h.spawn(button(f, "Close", Action::ToggleCompany, BtnKind::Small));
                });
                p.spawn((
                    Node {
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(14.0),
                        padding: UiRect::all(Val::Px(12.0)),
                        ..default()
                    },
                    BackgroundColor(style::DARK),
                    BorderRadius::all(Val::Px(10.0)),
                    children![
                        text(f, true, 34.0, style::TEXT, format!("{:.1}", rev.score)),
                        (
                            Node {
                                flex_direction: FlexDirection::Column,
                                ..default()
                            },
                            children![
                                text(f, true, 20.0, Color::srgb(1.0, 0.80, 0.10), stars(rev.score)),
                                text(
                                    f,
                                    false,
                                    12.0,
                                    style::MUTED,
                                    format!(
                                        "Reputation: {mult:+.0}% riders. Clean, well kept buses, short waits, fair prices and shelters raise it."
                                    )
                                ),
                            ]
                        ),
                    ],
                ));
                p.spawn(Node {
                    column_gap: Val::Px(6.0),
                    ..default()
                })
                .with_children(|t| {
                    for (i, n) in ["Reviews", "Social feed"].iter().enumerate() {
                        t.spawn(button(
                            f,
                            *n,
                            Action::SocialTab(i as u8),
                            if feed.tab == i as u8 {
                                BtnKind::Primary
                            } else {
                                BtnKind::Small
                            },
                        ));
                    }
                });
                p.spawn(crate::ui::scroll_box(43, Val::Vh(48.0), 8.0))
                    .with_children(|b| {
                        if feed.tab == 1 {
                            crate::social::body(b, f, &feed, &company, clock.day());
                            return;
                        }
                        if rev.list.is_empty() {
                            b.spawn(text(
                                f,
                                false,
                                12.0,
                                style::MUTED,
                                "No reviews yet. Riders write about their rides as your lines carry them.",
                            ));
                        }
                        for r in rev.list.iter().rev() {
                            b.spawn((
                                Node {
                                    flex_direction: FlexDirection::Column,
                                    row_gap: Val::Px(3.0),
                                    padding: UiRect::all(Val::Px(10.0)),
                                    flex_shrink: 0.0,
                                    ..default()
                                },
                                BackgroundColor(style::DARK),
                                BorderRadius::all(Val::Px(10.0)),
                                children![
                                    (
                                        Node {
                                            justify_content: JustifyContent::SpaceBetween,
                                            ..default()
                                        },
                                        children![
                                            text(
                                                f,
                                                true,
                                                13.0,
                                                style::TEXT,
                                                format!("{}  {}", r.author, stars(r.stars as f32))
                                            ),
                                            text(
                                                f,
                                                false,
                                                11.0,
                                                style::MUTED,
                                                format!("Day {}", r.day + 1)
                                            ),
                                        ]
                                    ),
                                    text(f, false, 12.0, style::TEXT, r.text.clone()),
                                ],
                            ));
                        }
                    });
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn review(stars: u8) -> Review {
        Review {
            day: 0,
            stars,
            author: "A".into(),
            text: "x".into(),
        }
    }

    #[test]
    fn good_reviews_raise_the_reputation_and_the_riders() {
        let mut r = Reviews::default();
        let before = r.demand_mult();
        for _ in 0..40 {
            r.push(review(5));
        }
        assert!(r.score > 4.5 && r.demand_mult() > before);
        let mut bad = Reviews::default();
        for _ in 0..40 {
            bad.push(review(1));
        }
        assert!(bad.score < 1.6 && bad.demand_mult() < 0.93);
        assert!(bad.demand_mult() > 0.85);
    }

    #[test]
    fn only_the_latest_reviews_are_kept() {
        let mut r = Reviews::default();
        for _ in 0..(KEEP + 20) {
            r.push(review(3));
        }
        assert_eq!(r.list.len(), KEEP);
        assert_eq!(r.total as usize, KEEP + 20);
    }

    #[test]
    fn stars_are_drawn_as_text() {
        assert_eq!(stars(3.4), "★★★☆☆");
        assert_eq!(stars(5.0), "★★★★★");
    }
}
