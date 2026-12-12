//! The social media feed: citizens post about the company (service, events, partners) and the company
//! can post too. Followers grow with a good reputation and a bigger fleet; a big following brings a few
//! percent more riders. Shown in the company panel (click the company name), next to the reviews.

use bevy::prelude::*;

use crate::{
    company::Company,
    style,
    ui::{fmt_money, text, Action, UiAction, UiFonts},
};

pub use busmanager_sim::social::*;

pub fn social_actions(mut events: EventReader<UiAction>, mut feed: ResMut<Feed>) {
    for UiAction(a) in events.read() {
        if let Action::SocialTab(t) = *a {
            feed.tab = t.min(1);
            feed.version += 1;
        }
    }
}

/// Body of the Social tab in the company panel.
pub fn body(b: &mut ChildSpawnerCommands, f: &UiFonts, feed: &Feed, company: &Company, day: u64) {
    b.spawn(Node {
        justify_content: JustifyContent::SpaceBetween,
        align_items: AlignItems::Center,
        flex_shrink: 0.0,
        ..default()
    })
    .with_children(|r| {
        r.spawn(text(
            f,
            true,
            13.0,
            style::TEXT,
            format!(
                "{} followers · {:+.1}% riders",
                feed.followers,
                (feed.demand_mult() - 1.0) * 100.0
            ),
        ));
        let posted = feed.last_post_day == Some(day);
        r.spawn(crate::ui::button(
            f,
            if posted {
                "Posted today".to_string()
            } else {
                format!("Post update  {}", fmt_money(POST_COST))
            },
            Action::SocialPost,
            if posted {
                crate::ui::BtnKind::Small
            } else {
                crate::ui::BtnKind::Primary
            },
        ));
    });
    if feed.posts.is_empty() {
        b.spawn(text(
            f,
            false,
            12.0,
            style::MUTED,
            "Nothing yet. People start posting once your first bus is on the road.",
        ));
    }
    for p in feed.posts.iter().rev() {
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
                            if p.company {
                                style::ACCENT
                            } else {
                                style::TEXT
                            },
                            if p.company {
                                format!("{} ✔", company.name)
                            } else {
                                p.author.clone()
                            }
                        ),
                        text(f, false, 11.0, style::MUTED, format!("Day {}", p.day + 1)),
                    ]
                ),
                text(f, false, 12.0, style::TEXT, p.text.clone()),
                text(f, false, 11.0, style::MUTED, format!("♥ {}", p.likes)),
            ],
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audience_brings_riders_up_to_a_cap() {
        let mut f = Feed::default();
        assert_eq!(f.demand_mult(), 1.0);
        f.followers = 2_500;
        assert!((f.demand_mult() - 1.02).abs() < 1e-5);
        f.followers = 1_000_000;
        assert!((f.demand_mult() - 1.04).abs() < 1e-5);
    }

    #[test]
    fn citizens_write_about_what_is_happening() {
        let t = citizen_text(1, "Acme", "Line 3", Some("Heavy rain"), 4.0);
        assert!(t.contains("rain") && t.contains("Acme"));
        assert!(citizen_text(0, "Acme", "L1", None, 4.5).contains("Thanks"));
        assert!(citizen_text(0, "Acme", "L1", None, 1.5).contains("late"));
    }

    #[test]
    fn feed_keeps_only_recent_posts() {
        let mut f = Feed::default();
        for i in 0..KEEP + 10 {
            f.push(Post {
                day: i as u64,
                author: "a".into(),
                company: false,
                text: "x".into(),
                likes: 0,
            });
        }
        assert_eq!(f.posts.len(), KEEP);
        assert_eq!(f.posts[0].day, 10);
    }
}
