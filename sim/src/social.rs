//! The company social feed: posts, followers and what citizens write.

use crate::util::fmt_money;
use crate::{company::Company, contracts::Contracts, fleet::Fleet, lines::Lines, reviews::Reviews};
use crate::{modes::Conditions, ops::GameClock};

use bevy_ecs::prelude::*;
use bevy_math::*;
use serde::{Deserialize, Serialize};

use crate::modes::roll;

pub const KEEP: usize = 50;
/// Cost of a company post.
pub const POST_COST: f64 = 60.0;
/// Followers where the riders bonus stops growing.
pub const FULL_REACH: f32 = 5_000.0;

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
    pub last_day: u64,
    pub last_post_day: Option<u64>,
    /// Fleet size milestones already announced and number of contracts seen.
    pub announced: u32,
    pub seen_contracts: usize,
}

impl Feed {
    /// 1.00 .. 1.04 riders from the size of the audience.
    pub fn demand_mult(&self) -> f32 {
        1.0 + 0.04 * (self.followers as f32 / FULL_REACH).min(1.0)
    }

    pub fn push(&mut self, p: Post) {
        self.posts.push(p);
        let cut = self.posts.len().saturating_sub(KEEP);
        self.posts.drain(..cut);
        self.version += 1;
    }
}

pub const FIRST: [&str; 12] = [
    "maya", "omar", "lena", "yusuf", "sofia", "karim", "nora", "daniel", "amira", "tom", "ines",
    "hugo",
];
pub const TAIL: [&str; 8] = [
    "_rides", "99", "_city", "_daily", "07", "_nomad", "21", "_urban",
];

pub fn handle(seed: u64) -> String {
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

impl Feed {
    /// The company posts (once a day, `POST_COST`): `Ok(new followers)` or why it did not work.
    /// The caller takes the money.
    pub fn post(&mut self, day: u64, money: f64, name: &str, score: f32) -> Result<u32, String> {
        if self.last_post_day == Some(day) {
            return Err("You already posted today".into());
        }
        if money < POST_COST {
            return Err(format!("A post costs {}", fmt_money(POST_COST)));
        }
        self.last_post_day = Some(day);
        let text = if score >= 4.0 {
            format!("Thank you for rating {name} so highly. We keep improving!")
        } else {
            format!("{name} is working on cleaner, more punctual buses. Tell us what to fix!")
        };
        let boost = 8 + self.followers / 20;
        self.followers += boost;
        let likes = self.followers / 8 + 1;
        self.push(Post {
            day,
            author: name.to_string(),
            company: true,
            text,
            likes,
        });
        Ok(boost)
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
        ..Default::default()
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
