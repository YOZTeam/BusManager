//! Company commands (group 6 of the command layer, see `commands`): posts on the social feed and
//! the drawn signature. The company's name and logo are chosen once, when the game is created, and
//! travel with the game setup, so they are no commands.

use crate::company::Company;
use crate::core::Economy;
use crate::reply::Reply;
use crate::social::{Feed, POST_COST};
use busmanager_proto::{rle_decode, Command};

/// Everything a company command may read or change.
pub struct CompanyWorld<'a> {
    pub company: &'a mut Company,
    pub feed: &'a mut Feed,
    pub eco: &'a mut Economy,
    /// Average review stars.
    pub score: f32,
    pub day: u64,
    /// The signature changed: the system has to make its texture again.
    pub new_signature: bool,
}

impl CompanyWorld<'_> {
    /// Runs one command. `None` = not a company command.
    pub fn apply(&mut self, command: &Command) -> Option<Reply> {
        Some(match command {
            Command::SocialPost => {
                match self
                    .feed
                    .post(self.day, self.eco.money, &self.company.name, self.score)
                {
                    Ok(boost) => {
                        self.eco.money -= POST_COST;
                        self.eco.costs += POST_COST;
                        Reply::say(format!("Posted: +{boost} followers"))
                    }
                    Err(why) => Reply::say(why),
                }
            }
            Command::SignatureMode { drawn } => {
                // Nothing drawn yet: the player's screen opens the drawing studio instead.
                if *drawn && self.company.signature.is_empty() {
                    Reply::default()
                } else {
                    self.company.sign_drawn = *drawn;
                    Reply::default()
                }
            }
            Command::SetSignature { runs } => match rle_decode(runs) {
                Some(px) => {
                    self.company.signature = px;
                    self.company.sig_handle = None;
                    self.company.sign_drawn = true;
                    self.new_signature = true;
                    Reply::default()
                }
                None => Reply::default(),
            },
            Command::ClearSignature => {
                self.company.clear_signature();
                Reply::default()
            }
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use busmanager_proto::{rle_encode, SIGNATURE_H, SIGNATURE_W};

    fn run(
        company: &mut Company,
        feed: &mut Feed,
        eco: &mut Economy,
        day: u64,
        c: Command,
    ) -> (Reply, bool) {
        let mut w = CompanyWorld {
            company,
            feed,
            eco,
            score: 4.5,
            day,
            new_signature: false,
        };
        let r = w.apply(&c).expect("a company command");
        (r, w.new_signature)
    }

    fn ink() -> Vec<(u32, u16)> {
        let mut px = vec![0u8; SIGNATURE_W * SIGNATURE_H * 4];
        px[400..404].copy_from_slice(&[0, 0, 0, 255]);
        rle_encode(&px).unwrap()
    }

    #[test]
    fn a_post_is_once_a_day_costs_money_and_brings_followers() {
        let (mut co, mut feed, mut eco) = (
            Company {
                name: "Acme".into(),
                ..Default::default()
            },
            Feed::default(),
            Economy::default(),
        );
        eco.money = 1000.0;
        let (r, _) = run(&mut co, &mut feed, &mut eco, 3, Command::SocialPost);
        assert_eq!(r.say.as_deref(), Some("Posted: +8 followers"));
        assert_eq!(feed.followers, 8);
        assert!((1000.0 - eco.money - POST_COST).abs() < 0.01);
        assert_eq!(feed.posts.len(), 1);
        assert!(feed.posts[0].company);
        assert!(feed.posts[0].text.contains("Thank you"));
        // Same day again: refused and free; next day works.
        let money = eco.money;
        let (r, _) = run(&mut co, &mut feed, &mut eco, 3, Command::SocialPost);
        assert_eq!(r.say.as_deref(), Some("You already posted today"));
        assert_eq!(eco.money, money);
        eco.money = 1.0;
        let (r, _) = run(&mut co, &mut feed, &mut eco, 4, Command::SocialPost);
        assert!(r.say.unwrap().starts_with("A post costs"));
        assert_eq!(feed.followers, 8);
    }

    #[test]
    fn the_signature_is_set_chosen_and_removed() {
        let (mut co, mut feed, mut eco) = (Company::default(), Feed::default(), Economy::default());
        // Nothing drawn: the choice does not change.
        run(
            &mut co,
            &mut feed,
            &mut eco,
            0,
            Command::SignatureMode { drawn: true },
        );
        assert!(!co.sign_drawn);
        // A bad picture changes nothing.
        let (_, fresh) = run(
            &mut co,
            &mut feed,
            &mut eco,
            0,
            Command::SetSignature { runs: vec![(0, 3)] },
        );
        assert!(!fresh && co.signature.is_empty());
        // A good one is kept, used at once, and asks for a new texture.
        let (_, fresh) = run(
            &mut co,
            &mut feed,
            &mut eco,
            0,
            Command::SetSignature { runs: ink() },
        );
        assert!(fresh && co.sign_drawn);
        assert_eq!(co.signature.len(), SIGNATURE_W * SIGNATURE_H * 4);
        assert_eq!(&co.signature[400..404], &[0, 0, 0, 255]);
        run(
            &mut co,
            &mut feed,
            &mut eco,
            0,
            Command::SignatureMode { drawn: false },
        );
        assert!(!co.sign_drawn);
        run(
            &mut co,
            &mut feed,
            &mut eco,
            0,
            Command::SignatureMode { drawn: true },
        );
        assert!(co.sign_drawn);
        run(&mut co, &mut feed, &mut eco, 0, Command::ClearSignature);
        assert!(co.signature.is_empty() && !co.sign_drawn);
    }
}
