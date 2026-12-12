//! Contracts, in two directions.
//!
//! * We look for suppliers (fuel, electricity, workshop parts, Wi-Fi, ticket inspectors): a monthly
//!   fee buys a lasting effect.
//! * Other companies come to us (adverts on the buses, adverts at sheltered stops) and pay us.
//!
//! Every offer can be negotiated once: the researchers' team (a mission of 2 game days, $300)
//! tries to get better terms, but the partner may also walk away. Reputation (reviews) decides how
//! many companies knock on the door and how well a negotiation goes.

use bevy::prelude::*;

use crate::{
    company::{Company, LogoIcons},
    style,
    ui::{button, fmt_money, text, Action, BtnKind, UiFonts},
};

pub use busmanager_sim::contracts::*;

// --- Systems -----------------------------------------------------------------------------------------

// --- UI (a tab of the Finance menu) ------------------------------------------------------------------

fn offer_card(
    p: &mut ChildSpawnerCommands,
    f: &UiFonts,
    o: &Offer,
    con: &Contracts,
    ctx: &Ctx,
    inbox: bool,
) {
    let worth = ctx.value(o.kind, o.effect);
    let busy = con.mission.is_some_and(|m| m.0 == o.id);
    p.spawn(crate::finance::card()).with_children(|c| {
        c.spawn(Node {
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        })
        .with_children(|r| {
            r.spawn(text(
                f,
                true,
                14.0,
                style::TEXT,
                format!("{} · {}", o.kind.label(), o.partner),
            ));
            if o.negotiated {
                r.spawn(text(f, false, 11.0, style::MUTED, "negotiated"));
            }
        });
        c.spawn(text(
            f,
            false,
            12.0,
            style::TEXT,
            o.kind.effect_text(o.effect),
        ));
        let money = if o.kind.we_pay() {
            format!(
                "You pay {}/month for {} months · worth about {}/month · net {:+}",
                fmt_money(o.fee),
                o.months,
                fmt_money(worth),
                (worth - o.fee).round()
            )
        } else {
            format!(
                "They pay about {}/month for {} months{}",
                fmt_money(worth),
                o.months,
                if inbox {
                    format!(" · offer ends on day {}", o.expires + 1)
                } else {
                    String::new()
                }
            )
        };
        c.spawn(text(f, false, 12.0, style::MUTED, money));
        c.spawn(Node {
            column_gap: Val::Px(8.0),
            ..default()
        })
        .with_children(|r| {
            r.spawn(button(
                f,
                "Sign",
                Action::ContractSign(o.id),
                BtnKind::Primary,
            ));
            if busy {
                r.spawn(text(
                    f,
                    false,
                    12.0,
                    style::MUTED,
                    "researchers negotiating...",
                ));
            } else if !o.negotiated {
                r.spawn(button(
                    f,
                    format!("Negotiate  {}", fmt_money(NEGOTIATION_FEE)),
                    Action::ContractNegotiate(o.id),
                    BtnKind::Small,
                ));
            }
            if inbox {
                r.spawn(button(
                    f,
                    "Decline",
                    Action::ContractDecline(o.id),
                    BtnKind::Small,
                ));
            }
        });
    });
}

fn company_card(
    body: &mut ChildSpawnerCommands,
    f: &UiFonts,
    company: &Company,
    icons: &LogoIcons,
) {
    body.spawn(crate::finance::card()).with_children(|c| {
        c.spawn(Node {
            column_gap: Val::Px(12.0),
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|r| {
            crate::company::spawn_logo(r, company, icons, 44.0);
            r.spawn(Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(2.0),
                ..default()
            })
            .with_children(|n| {
                n.spawn(text(f, true, 16.0, style::TEXT, company.name.clone()));
                n.spawn(text(
                    f,
                    false,
                    11.0,
                    style::MUTED,
                    "Every contract is signed in the name of your company.",
                ));
            });
        });
        c.spawn(Node {
            column_gap: Val::Px(8.0),
            align_items: AlignItems::Center,
            flex_wrap: FlexWrap::Wrap,
            row_gap: Val::Px(6.0),
            ..default()
        })
        .with_children(|r| {
            r.spawn(text(f, true, 12.0, style::MUTED, "Signature"));
            crate::company::signature_view(r, f, company, 38.0);
            let kind = |on: bool| if on { BtnKind::Primary } else { BtnKind::Small };
            r.spawn(button(
                f,
                "Name",
                Action::SignatureMode(0),
                kind(!company.sign_drawn),
            ));
            r.spawn(button(
                f,
                "Drawn",
                Action::SignatureMode(1),
                kind(company.sign_drawn),
            ));
            r.spawn(button(
                f,
                "Draw signature",
                Action::SignatureOpen,
                BtnKind::Small,
            ));
        });
    });
}

pub fn tab(
    body: &mut ChildSpawnerCommands,
    f: &UiFonts,
    con: &Contracts,
    ctx: &Ctx,
    company: &Company,
    icons: &LogoIcons,
) {
    company_card(body, f, company, icons);
    body.spawn(text(
        f,
        false,
        12.0,
        style::MUTED,
        "Fees and adverts are settled every 30th game day. A negotiation sends the researchers' team for \
         2 game days: it may win better terms, change nothing, or the partner may walk away. Good reviews \
         help.",
    ));
    let (earn, pay) = con.monthly(ctx);
    body.spawn(crate::finance::card()).with_children(|c| {
        c.spawn(text(
            f,
            true,
            14.0,
            style::TEXT,
            format!(
                "Active contracts · {} in, {} out per month",
                fmt_money(earn),
                fmt_money(pay)
            ),
        ));
        if con.active.is_empty() {
            c.spawn(text(f, false, 12.0, style::MUTED, "No contracts yet."));
        }
        for (i, k) in con.active.iter().enumerate() {
            c.spawn(Node {
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                column_gap: Val::Px(8.0),
                ..default()
            })
            .with_children(|r| {
                r.spawn(text(
                    f,
                    false,
                    12.0,
                    style::TEXT,
                    format!(
                        "{} · {} · {} · {} months left",
                        k.kind.label(),
                        k.partner,
                        k.kind.effect_text(k.effect),
                        k.months_left
                    ),
                ));
                r.spawn(button(
                    f,
                    if k.kind.we_pay() {
                        format!("Cancel  {}", fmt_money(k.fee))
                    } else {
                        "Cancel".to_string()
                    },
                    Action::ContractCancel(i as u8),
                    BtnKind::Small,
                ));
            });
            c.spawn(Node {
                column_gap: Val::Px(8.0),
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|r| {
                r.spawn(text(
                    f,
                    false,
                    11.0,
                    style::MUTED,
                    format!("Signed by {} on day {}", company.name, k.signed + 1),
                ));
                crate::company::signature_view(r, f, company, 24.0);
            });
        }
    });
    body.spawn(text(
        f,
        true,
        14.0,
        style::TEXT,
        "Companies that want to work with you",
    ));
    if con.inbox.is_empty() {
        body.spawn(text(
            f,
            false,
            12.0,
            style::MUTED,
            "Nobody yet. Advertisers come to companies with a good reputation and a few buses.",
        ));
    }
    for o in &con.inbox {
        offer_card(body, f, o, con, ctx, true);
    }
    body.spawn(text(
        f,
        true,
        14.0,
        style::TEXT,
        "Suppliers (new offers every 15 days)",
    ));
    for o in &con.market {
        offer_card(body, f, o, con, ctx, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> Ctx {
        Ctx {
            month_costs: 6000.0,
            month_income: 9000.0,
            overhead: 400.0,
            buses: 5,
            sheltered: 4,
        }
    }

    #[test]
    fn supplier_deals_are_worth_more_than_their_fee() {
        for k in Kind::SUPPLY {
            for day in 0..40 {
                let o = supply_offer(1, k, day, &ctx());
                let worth = ctx().value(k, o.effect);
                assert!(
                    o.fee < worth,
                    "{k:?} day {day}: fee {} worth {worth}",
                    o.fee
                );
                assert!(o.fee >= 0.0);
            }
        }
    }

    #[test]
    fn active_contracts_change_the_game() {
        let mut con = Contracts::default();
        assert_eq!(con.fuel_mult(), 1.0);
        con.active.push(Contract {
            kind: Kind::Fuel,
            partner: "x".into(),
            effect: 0.1,
            fee: 100.0,
            months_left: 6,
            signed: 0,
        });
        con.active.push(Contract {
            kind: Kind::WiFi,
            partner: "y".into(),
            effect: 0.05,
            fee: 100.0,
            months_left: 6,
            signed: 0,
        });
        assert!((con.fuel_mult() - 0.9).abs() < 1e-6);
        assert!((con.demand_mult() - 1.05).abs() < 1e-6);
        assert!(con.has(Kind::Fuel) && !con.has(Kind::Parts));
        let (earn, pay) = con.monthly(&ctx());
        assert_eq!(earn, 0.0);
        assert_eq!(pay, 200.0);
    }

    #[test]
    fn adverts_pay_per_bus_and_reputation_helps() {
        let low = advert_offer(1, Kind::Ads, 3, 2.6);
        let high = advert_offer(1, Kind::Ads, 3, 4.8);
        assert!(high.effect > low.effect);
        assert_eq!(ctx().value(Kind::Ads, 80.0), 400.0);
        assert_eq!(ctx().value(Kind::StopAds, 30.0), 120.0);
    }

    #[test]
    fn adverts_need_buses_and_shelters() {
        let con = Contracts::default();
        let o = advert_offer(1, Kind::Ads, 1, 3.5);
        let mut c = ctx();
        assert!(can_sign(&con, &o, &c).is_ok());
        c.buses = 1;
        assert!(can_sign(&con, &o, &c).is_err());
        let s = advert_offer(2, Kind::StopAds, 1, 3.5);
        c.sheltered = 2;
        assert!(can_sign(&con, &s, &c).is_err());
    }

    #[test]
    fn negotiation_improves_terms_and_reputation_helps() {
        let o = supply_offer(1, Kind::Fuel, 1, &ctx());
        let better = improved(o.clone());
        assert!(better.fee < o.fee && better.negotiated);
        let ad = improved(advert_offer(1, Kind::Ads, 1, 3.5));
        assert!(ad.negotiated);
        assert_eq!(negotiation(3.0, 0.1), Outcome::Better);
        assert_eq!(negotiation(3.0, 0.999), Outcome::WalksAway);
        let good = (0..100)
            .filter(|i| negotiation(4.8, *i as f32 / 100.0) == Outcome::Better)
            .count();
        let poor = (0..100)
            .filter(|i| negotiation(2.0, *i as f32 / 100.0) == Outcome::Better)
            .count();
        assert!(good > poor);
    }
}
