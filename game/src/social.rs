//! The social media feed: citizens post about the company (service, events, partners) and the company
//! can post too. Followers grow with a good reputation and a bigger fleet; a big following brings a few
//! percent more riders. Shown in the company panel (click the company name), next to the reviews.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{
    company::Company,
    contracts::Contracts,
    fleet::Fleet,
    modes::{roll, Conditions},
    ops::GameClock,
    reviews::Reviews,
    style,
    ui::{fmt_money, text, Action, UiAction, UiFonts},
    Economy, Lines,
};

const KEEP: usize = 50;
/// Cost of a company post.
pub const POST_COST: f64 = 60.0;
/// Followers where the riders bonus stops growing.
const FULL_REACH: f32 = 5_000.0;

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Post {
    pub day: u64,
    pub author: String,
    /// Posted by the company itself.
    pub company: bool,
    pub text: String,
    pub likes: u32,
}

#[derive(Resource, Default)]
pub struct Feed {
    pub posts: Vec<Post>,
    pub followers: u32,
    pub tab: u8,
    pub version: u32,
    last_day: u64,
    last_post_day: Option<u64>,
    /// Fleet size milestones already announced and number of contracts seen.
    announced: u32,
    seen_contracts: usize,
}

impl Feed {
    /// 1.00 .. 1.04 riders from the size of the audience.
    pub fn demand_mult(&self) -> f32 {
        1.0 + 0.04 * (self.followers as f32 / FULL_REACH).min(1.0)
    }

    fn push(&mut self, p: Post) {
        self.posts.push(p);
        let cut = self.posts.len().saturating_sub(KEEP);
        self.posts.drain(..cut);
        self.version += 1;
    }
}

const FIRST: [&str; 12] = [
    "maya", "omar", "lena", "yusuf", "sofia", "karim", "nora", "daniel", "amira", "tom", "ines",
    "hugo",
];
const TAIL: [&str; 8] = [
    "_rides", "99", "_city", "_daily", "07", "_nomad", "21", "_urban",
];

fn handle(seed: u64) -> String {
    let a = (roll(seed) * FIRST.len() as f32) as usize % FIRST.len();
    let b = (roll(seed + 31) * TAIL.len() as f32) as usize % TAIL.len();
    format!("@{}{}", FIRST[a], TAIL[b])
}

/// What a citizen writes today. `kind` picks a topic from what is happening.
pub fn citizen_text(
    kind: u8,
    company: &str,
    line: &str,
    event: Option<&str>,
    score: f32,
) -> String {
    match kind {
        0 if score >= 3.8 => format!("Spotless bus and on time on {line} today. Thanks {company}!"),
        0 if score >= 3.0 => {
            format!("{line} with {company} does the job. Nothing to complain about.")
        }
        0 => format!("{company} on {line}: crowded and late again. Come on."),
        1 => match event {
            Some("Festival in town") => {
                format!("Festival in town and every {company} bus is packed!")
            }
            Some("Heavy rain") => format!("Pouring rain. Glad {company} is still running."),
            Some("Fuel price surge") => {
                format!("Fuel prices are crazy. Hope {company} fares stay fair.")
            }
            Some("Road works") => format!("Road works everywhere, {line} is crawling."),
            _ => format!("Quiet commute on {line} this morning."),
        },
        2 => format!("Anyone else using {company} to get to work? {line} is my route now."),
        _ => format!(
            "Waiting at the stop for {line}. #{}",
            company.replace(' ', "")
        ),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn social_tick(
    clock: Res<GameClock>,
    company: Res<Company>,
    reviews: Res<Reviews>,
    fleet: Res<Fleet>,
    lines: Res<Lines>,
    contracts: Res<Contracts>,
    cond: Res<Conditions>,
    mut feed: ResMut<Feed>,
) {
    let day = clock.day();
    if feed.last_day == day {
        return;
    }
    let first = feed.last_day == 0 && feed.posts.is_empty() && feed.followers == 0;
    feed.last_day = day;
    if first && fleet.buses.is_empty() {
        feed.last_day = 0;
        return;
    }
    // Followers: a good name and a big fleet attract them, a bad one loses them.
    let drift = (reviews.score - 3.0) * (3.0 + fleet.buses.len() as f32 * 1.5);
    let noise = roll(day + 5) * 3.0;
    feed.followers = (feed.followers as f32 + drift + noise).max(0.0) as u32;

    // The company announces fleet milestones and new partners.
    let mut company_posts = Vec::new();
    for m in [1u32, 5, 10, 25, 50] {
        if fleet.buses.len() as u32 >= m && feed.announced < m {
            feed.announced = m;
            company_posts.push(if m == 1 {
                format!("Our first bus is ready! {} starts rolling.", company.name)
            } else {
                format!(
                    "{} now runs {m} buses. Thank you for riding with us!",
                    company.name
                )
            });
        }
    }
    if contracts.active.len() > feed.seen_contracts {
        if let Some(c) = contracts.active.last() {
            company_posts.push(format!("New partnership with {}!", c.partner));
        }
    }
    feed.seen_contracts = contracts.active.len();
    for t in company_posts {
        let likes = (feed.followers as f32 * (0.1 + roll(day + 9) * 0.2)) as u32 + 1;
        feed.push(Post {
            day,
            author: company.name.clone(),
            company: true,
            text: t,
            likes,
        });
    }

    // Citizens: one to three posts a day, more with more followers.
    let n = 1 + (roll(day + 1) * 2.0) as u64 + (feed.followers > 500) as u64;
    let line_names: Vec<String> = lines.0.iter().map(|l| l.name.clone()).collect();
    for k in 0..n {
        let seed = day * 17 + k * 5;
        let kind = (roll(seed + 2) * 4.0) as u8 % 4;
        let line = if line_names.is_empty() {
            "the bus".to_string()
        } else {
            line_names[(roll(seed + 3) * line_names.len() as f32) as usize % line_names.len()]
                .clone()
        };
        let ev = cond.event.map(|(e, _)| e.name);
        let likes = (feed.followers as f32 * roll(seed + 4) * 0.15) as u32;
        let t = citizen_text(kind, &company.name, &line, ev, reviews.score);
        feed.push(Post {
            day,
            author: handle(seed + 6),
            company: false,
            text: t,
            likes,
        });
    }
}

pub fn social_actions(
    mut events: EventReader<UiAction>,
    mut feed: ResMut<Feed>,
    mut eco: ResMut<Economy>,
    company: Res<Company>,
    reviews: Res<Reviews>,
    clock: Res<GameClock>,
    real: Res<Time<Real>>,
) {
    for UiAction(a) in events.read() {
        match *a {
            Action::SocialTab(t) => {
                feed.tab = t.min(1);
                feed.version += 1;
            }
            Action::SocialPost => {
                let day = clock.day();
                if feed.last_post_day == Some(day) {
                    eco.say(&real, "You already posted today");
                } else if eco.money < POST_COST {
                    eco.say(&real, format!("A post costs {}", fmt_money(POST_COST)));
                } else {
                    eco.money -= POST_COST;
                    eco.costs += POST_COST;
                    feed.last_post_day = Some(day);
                    let text = if reviews.score >= 4.0 {
                        format!(
                            "Thank you for rating {} so highly. We keep improving!",
                            company.name
                        )
                    } else {
                        format!(
                            "{} is working on cleaner, more punctual buses. Tell us what to fix!",
                            company.name
                        )
                    };
                    let boost = 8 + feed.followers / 20;
                    feed.followers += boost;
                    let likes = feed.followers / 8 + 1;
                    feed.push(Post {
                        day,
                        author: company.name.clone(),
                        company: true,
                        text,
                        likes,
                    });
                    eco.say(&real, format!("Posted: +{boost} followers"));
                }
            }
            _ => {}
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

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct SocialSave {
    #[serde(default)]
    pub posts: Vec<Post>,
    #[serde(default)]
    pub followers: u32,
    #[serde(default)]
    pub announced: u32,
    #[serde(default)]
    pub last_post_day: Option<u64>,
}

pub fn collect(f: &Feed) -> SocialSave {
    SocialSave {
        posts: f.posts.clone(),
        followers: f.followers,
        announced: f.announced,
        last_post_day: f.last_post_day,
    }
}

pub fn restore(s: &SocialSave) -> Feed {
    Feed {
        posts: s.posts.clone(),
        followers: s.followers,
        announced: s.announced,
        last_post_day: s.last_post_day,
        // Already-signed contracts are not announced again after loading.
        seen_contracts: usize::MAX,
        ..default()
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
