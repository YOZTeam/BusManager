//! Fleet commands: buying, selling, servicing, painting and equipping buses, and ordering parts.
//!
//! The rules live in plain functions on [`FleetWorld`] so they can be tested without an app and,
//! later, run by a server without any graphics. Each returns a [`Reply`]: the text for the player who
//! asked, and what that player's own screen should do afterwards (select a bus, clear the order).

use crate::bus_menu::Market;
use crate::fleet::{Catalog, Fleet, Paint, Room, EQUIPMENT, PARTS, REPAINT_COST, UPGRADES};
use crate::stock::{PendingOrder, Stock, DELIVERY_MIN, KINDS};
use crate::ui::fmt_money;
use crate::Economy;
use busmanager_proto::{Command, PaintSpec};

/// What the player's own screen does after a command (it is not part of the shared game).
#[derive(Clone, Debug, PartialEq)]
pub enum After {
    /// Select this bus (or none) in the depot.
    Select(Option<u32>),
    /// The parts order went through: empty the order list.
    PartsOrdered,
}

#[derive(Default, Debug, PartialEq)]
pub struct Reply {
    /// Message for the player who sent the command (nothing = silent).
    pub say: Option<String>,
    pub after: Option<After>,
}

impl Reply {
    fn say(text: impl Into<String>) -> Self {
        Self {
            say: Some(text.into()),
            after: None,
        }
    }
    fn silent() -> Self {
        Self::default()
    }
}

impl From<PaintSpec> for Paint {
    fn from(p: PaintSpec) -> Self {
        Paint {
            rgb: p.rgb,
            pattern: p.pattern,
            accent: p.accent,
            trim: p.trim,
            livery: p.livery,
        }
    }
}

impl From<Paint> for PaintSpec {
    fn from(p: Paint) -> Self {
        PaintSpec {
            rgb: p.rgb,
            pattern: p.pattern,
            accent: p.accent,
            trim: p.trim,
            livery: p.livery,
        }
    }
}

/// Everything a fleet command may read or change.
pub struct FleetWorld<'a> {
    pub fleet: &'a mut Fleet,
    pub eco: &'a mut Economy,
    pub catalog: &'a Catalog,
    pub market: &'a mut Market,
    pub stock: &'a mut Stock,
    /// Number of external depots (valid homes are 0..=ext_depots).
    pub ext_depots: usize,
    /// Game minute now (delivery times).
    pub now: f64,
}

impl FleetWorld<'_> {
    fn home(&self, home: u8) -> usize {
        let h = home as usize;
        if h <= self.ext_depots {
            h
        } else {
            0
        }
    }

    /// Runs one command. `None` = not a fleet command.
    pub fn apply(&mut self, command: &Command) -> Option<Reply> {
        Some(match command {
            Command::BuyBus {
                spec,
                qty,
                home,
                equipment,
                paint,
            } => self.buy(
                *spec as usize,
                *qty,
                *home,
                *equipment,
                paint.map(Paint::from),
            ),
            Command::BuyUsed { id, home } => self.buy_used(*id, *home),
            Command::SellBus(id) => self.sell(*id),
            Command::ServiceBus(id) => self.service(*id),
            Command::RepaintBus { bus, paint } => self.repaint(*bus, paint.map(Paint::from)),
            Command::UpgradeBus { bus, kind } => self.upgrade(*bus, *kind),
            Command::EquipBus { bus, kind } => self.equip(*bus, *kind),
            Command::RenewPart { bus, part } => self.renew_part(*bus, *part),
            Command::OrderParts { units } => self.order_parts(units),
            _ => return None,
        })
    }

    fn buy(
        &mut self,
        spec_i: usize,
        qty: u8,
        home: u8,
        equipment: u16,
        paint: Option<Paint>,
    ) -> Reply {
        let Some(spec) = self.catalog.0.get(spec_i) else {
            return Reply::silent();
        };
        let n = qty as usize;
        let home = self.home(home);
        let free = self.fleet.free_at(home);
        let equipment = crate::fleet::normalize_equipment(equipment);
        let total = (spec.price + crate::fleet::equipment_price(equipment)) * n as f64;
        if self.fleet.capacity(home) == 0 {
            return Reply::say("Build a parking stand first (Build button)");
        }
        if free < n {
            return Reply::say(format!(
                "Only {free} free stand(s): build more stands or buy fewer buses"
            ));
        }
        if self.eco.money < total {
            return Reply::say(format!(
                "Not enough money: {n} × {} costs {}",
                spec.name,
                fmt_money(total)
            ));
        }
        let mut last = None;
        for _ in 0..n {
            last = self.fleet.add_at(home, spec_i, paint, 100.0, 100.0, 100.0);
            if let Some(b) = last.and_then(|id| self.fleet.get_mut(id)) {
                b.equipment = equipment;
                b.arriving = b.bay.is_some();
            }
        }
        self.eco.money -= total;
        Reply {
            say: Some(format!("Bought {n} × {}", spec.name)),
            after: last.map(|id| After::Select(Some(id))),
        }
    }

    fn buy_used(&mut self, offer: u32, home: u8) -> Reply {
        let Some(k) = self.market.items.iter().position(|u| u.id == offer) else {
            return Reply::say("That bus has already been sold");
        };
        let u = self.market.items[k].clone();
        let name = self.catalog.0[u.spec].name.clone();
        let home = self.home(home);
        if self.fleet.capacity(home) == 0 {
            return Reply::say("Build a parking stand first (Build button)");
        }
        if self.fleet.free_at(home) == 0 {
            return Reply::say("No free stand there: build more stands or sell a bus");
        }
        if self.eco.money < u.price {
            return Reply::say(format!(
                "Not enough money: {name} costs {}",
                fmt_money(u.price)
            ));
        }
        let Some(id) = self
            .fleet
            .add_at(home, u.spec, Some(u.paint), u.fuel, u.condition, u.clean)
        else {
            return Reply::silent();
        };
        self.eco.money -= u.price;
        if let Some(b) = self.fleet.get_mut(id) {
            b.equipment = crate::fleet::normalize_equipment(
                ((id.wrapping_mul(2_654_435_761) >> 7) & 0x7f) as u16,
            );
            // It drives in from the road instead of appearing.
            b.arriving = b.bay.is_some();
        }
        self.market.items.remove(k);
        self.market.version += 1;
        Reply {
            say: Some(format!("Bought a used {name}")),
            after: Some(After::Select(Some(id))),
        }
    }

    fn sell(&mut self, id: u32) -> Reply {
        let Some(b) = self.fleet.get(id) else {
            return Reply::silent();
        };
        if b.line.is_some() || b.depart.is_some() {
            return Reply::silent();
        }
        let value = b.sell_value(self.catalog.0[b.spec].price);
        self.fleet.buses.retain(|x| x.id != id);
        self.fleet.version += 1;
        self.eco.money += value;
        Reply {
            say: Some(format!("Bus sold for {}", fmt_money(value))),
            after: Some(After::Select(None)),
        }
    }

    fn service(&mut self, id: u32) -> Reply {
        let Some(b) = self.fleet.get(id) else {
            return Reply::silent();
        };
        if b.line.is_some() || b.depart.is_some() {
            return Reply::silent();
        }
        let (fuel, repair, wash) = (
            self.fleet.has_room(Room::FuelStation),
            self.fleet.has_room(Room::Workshop),
            self.fleet.has_room(Room::WashBay),
        );
        let cost = b.service_cost(self.fleet);
        if !(fuel || repair || wash) {
            return Reply::say("Build a fuel station, a workshop and a wash bay to service buses");
        }
        if cost < 0.5 {
            return Reply::say("This bus does not need service here");
        }
        if self.eco.money < cost {
            return Reply::say(format!(
                "Not enough money: service costs {}",
                fmt_money(cost)
            ));
        }
        self.eco.money -= cost;
        self.eco.costs += cost;
        if let Some(b) = self.fleet.get_mut(id) {
            if fuel {
                b.fuel = 100.0;
            }
            if repair {
                b.condition = 100.0;
                b.parts = [100.0; 7];
            }
            if wash {
                b.clean = 100.0;
            }
        }
        self.fleet.version += 1;
        Reply::say("Bus serviced")
    }

    fn repaint(&mut self, id: u32, paint: Option<Paint>) -> Reply {
        let Some(b) = self.fleet.get(id) else {
            return Reply::silent();
        };
        if b.line.is_some() || b.depart.is_some() || b.arriving {
            return Reply::say("Buses are painted while parked in the depot");
        }
        if self.eco.money < REPAINT_COST {
            return Reply::say(format!("A paint job costs {}", fmt_money(REPAINT_COST)));
        }
        self.eco.money -= REPAINT_COST;
        self.eco.costs += REPAINT_COST;
        if let Some(b) = self.fleet.get_mut(id) {
            b.paint = paint;
            b.repainted = true;
        }
        self.fleet.version += 1;
        Reply::say("Bus painted")
    }

    fn upgrade(&mut self, id: u32, k: u8) -> Reply {
        let Some(&(name, price, _)) = UPGRADES.get(k as usize) else {
            return Reply::silent();
        };
        let Some(b) = self.fleet.get(id) else {
            return Reply::silent();
        };
        if b.has_upgrade(k as usize) {
            return Reply::silent();
        }
        if b.line.is_some() || b.depart.is_some() {
            return Reply::say("Upgrades are fitted while the bus is parked");
        }
        if self.eco.money < price {
            return Reply::say(format!("{name} costs {}", fmt_money(price)));
        }
        self.eco.money -= price;
        if let Some(b) = self.fleet.get_mut(id) {
            b.upgrades |= 1 << k;
        }
        self.fleet.version += 1;
        Reply::say(format!("{name} fitted"))
    }

    fn equip(&mut self, id: u32, k: u8) -> Reply {
        let Some(&(name, price, _)) = EQUIPMENT.get(k as usize) else {
            return Reply::silent();
        };
        let Some(b) = self.fleet.get(id) else {
            return Reply::silent();
        };
        if b.has_equipment(k as usize) {
            return Reply::silent();
        }
        if b.depart.is_some() || b.arriving {
            return Reply::say("Equipment is fitted while the bus is parked");
        }
        if (1u16 << k) & crate::fleet::NEEDS_IBIS != 0 && !b.has_equipment(0) {
            return Reply::say(format!("{name} needs the IBIS first"));
        }
        if self.eco.money < price {
            return Reply::say(format!("{name} costs {}", fmt_money(price)));
        }
        self.eco.money -= price;
        if let Some(b) = self.fleet.get_mut(id) {
            b.equipment |= 1 << k;
        }
        Reply::say(format!("{name} fitted"))
    }

    fn renew_part(&mut self, id: u32, k: u8) -> Reply {
        let Some(b) = self.fleet.get(id) else {
            return Reply::silent();
        };
        let k = k as usize;
        if k >= PARTS.len() {
            return Reply::silent();
        }
        let full = b.part_cost(k);
        let missing = 100.0 - b.parts[k];
        // Parts from the storage only cost the mechanic's time.
        let from_stock = missing > 0.0 && self.stock.available(k) + 1e-3 >= missing;
        let cost = if from_stock {
            full * crate::stock::LABOUR_FACTOR
        } else {
            full
        };
        if b.line.is_some() || b.depart.is_some() || b.arriving {
            return Reply::say("Parts are renewed while the bus is parked");
        }
        if !self.fleet.has_room(Room::Workshop) {
            return Reply::say("Build a workshop to renew parts");
        }
        if cost < 0.5 {
            return Reply::say("This part is as good as new");
        }
        if self.eco.money < cost {
            return Reply::say(format!("Not enough money: {}", fmt_money(cost)));
        }
        self.eco.money -= cost;
        self.eco.costs += cost;
        if from_stock {
            self.stock.take_points(k, missing);
        }
        if let Some(b) = self.fleet.get_mut(id) {
            b.parts[k] = 100.0;
        }
        Reply::say(if from_stock {
            format!("{} renewed from the storage", PARTS[k].0)
        } else {
            format!("{} renewed", PARTS[k].0)
        })
    }

    fn order_parts(&mut self, units: &[u32]) -> Reply {
        if units.len() != KINDS {
            return Reply::silent();
        }
        let mut order = [0u32; KINDS];
        order.copy_from_slice(units);
        let n: u32 = order.iter().sum();
        let cost: f64 = (0..KINDS)
            .map(|k| order[k] as f64 * Stock::unit_price(k))
            .sum();
        if !self.fleet.has_room(Room::Storage) {
            return Reply::say("Build a parts storage first");
        }
        if n == 0 {
            return Reply::say("Choose some parts to order");
        }
        if n + self.stock.held() > Stock::capacity(self.fleet) {
            return Reply::say("The storage is too small for this order");
        }
        if self.eco.money < cost {
            return Reply::say(format!(
                "Not enough money: the order costs {}",
                fmt_money(cost)
            ));
        }
        self.eco.money -= cost;
        self.eco.costs += cost;
        let id = self.stock.next_id;
        self.stock.next_id += 1;
        self.stock.orders.push(PendingOrder {
            id,
            units: order,
            due: self.now + DELIVERY_MIN,
            sent: false,
        });
        self.stock.version += 1;
        Reply {
            say: Some(format!(
                "Parts ordered for {}: a van is on its way",
                fmt_money(cost)
            )),
            after: Some(After::PartsOrdered),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus_menu::Used;
    use crate::fleet::{builtin_specs, Item};

    struct Rig {
        fleet: Fleet,
        eco: Economy,
        catalog: Catalog,
        market: Market,
        stock: Stock,
    }

    impl Rig {
        fn new(stands: i32) -> Self {
            let mut fleet = Fleet::default();
            for i in 0..stands {
                assert!(fleet.place(Item::Stand, 5 + i, 0));
            }
            Rig {
                fleet,
                eco: Economy::default(),
                catalog: Catalog(builtin_specs()),
                market: Market::default(),
                stock: Stock::default(),
            }
        }

        fn run(&mut self, c: Command) -> Reply {
            FleetWorld {
                fleet: &mut self.fleet,
                eco: &mut self.eco,
                catalog: &self.catalog,
                market: &mut self.market,
                stock: &mut self.stock,
                ext_depots: 0,
                now: 100.0,
            }
            .apply(&c)
            .expect("a fleet command")
        }

        fn buy(&mut self, qty: u8) -> Reply {
            self.run(Command::BuyBus {
                spec: 0,
                qty,
                home: 0,
                equipment: 0,
                paint: None,
            })
        }
    }

    #[test]
    fn buying_needs_stands_and_money() {
        let mut r = Rig::new(0);
        assert!(r.buy(1).say.unwrap().contains("parking stand"));
        let mut r = Rig::new(2);
        assert!(r.buy(3).say.unwrap().contains("Only 2 free"));
        assert!(r.fleet.buses.is_empty());
        r.eco.money = 1.0;
        assert!(r.buy(1).say.unwrap().contains("Not enough money"));
        assert!(r.fleet.buses.is_empty());
    }

    #[test]
    fn buying_adds_buses_takes_money_and_selects() {
        let mut r = Rig::new(3);
        let before = r.eco.money;
        let price = r.catalog.0[0].price;
        let reply = r.buy(2);
        assert_eq!(r.fleet.buses.len(), 2);
        assert!((before - r.eco.money - 2.0 * price).abs() < 0.01);
        let last = r.fleet.buses.last().unwrap().id;
        assert_eq!(reply.after, Some(After::Select(Some(last))));
        assert!(reply.say.unwrap().starts_with("Bought 2"));
    }

    #[test]
    fn selling_and_service_follow_the_rules() {
        let mut r = Rig::new(2);
        r.buy(1);
        let id = r.fleet.buses[0].id;
        // A bus on a line can neither be sold nor serviced.
        r.fleet.buses[0].line = Some(0);
        assert_eq!(r.run(Command::SellBus(id)), Reply::default());
        assert_eq!(r.run(Command::ServiceBus(id)), Reply::default());
        r.fleet.buses[0].line = None;
        let money = r.eco.money;
        let reply = r.run(Command::SellBus(id));
        assert!(r.fleet.buses.is_empty());
        assert!(r.eco.money > money);
        assert_eq!(reply.after, Some(After::Select(None)));
        // Unknown bus ids are ignored, not a crash.
        assert_eq!(r.run(Command::SellBus(9999)), Reply::default());
    }

    #[test]
    fn repaint_and_equipment_cost_money() {
        let mut r = Rig::new(2);
        r.buy(1);
        r.fleet.buses[0].arriving = false;
        let id = r.fleet.buses[0].id;
        let paint = PaintSpec {
            rgb: (9, 9, 9),
            pattern: 1,
            accent: 0,
            trim: 0,
            livery: 0,
        };
        let before = r.eco.money;
        r.run(Command::RepaintBus {
            bus: id,
            paint: Some(paint),
        });
        assert_eq!(r.fleet.buses[0].paint.map(PaintSpec::from), Some(paint));
        assert!((before - r.eco.money - REPAINT_COST).abs() < 0.01);
        r.eco.money = 0.0;
        let reply = r.run(Command::EquipBus { bus: id, kind: 0 });
        assert!(reply.say.unwrap().contains("costs"));
        assert!(!r.fleet.buses[0].has_equipment(0));
        // Out-of-range kinds are ignored.
        assert_eq!(
            r.run(Command::EquipBus { bus: id, kind: 200 }),
            Reply::default()
        );
        assert_eq!(
            r.run(Command::UpgradeBus { bus: id, kind: 200 }),
            Reply::default()
        );
    }

    #[test]
    fn used_buses_are_bought_by_offer_id() {
        let mut r = Rig::new(2);
        r.market.items.push(Used {
            id: 77,
            spec: 0,
            fuel: 50.0,
            condition: 60.0,
            clean: 70.0,
            paint: Paint {
                rgb: (1, 1, 1),
                pattern: 0,
                accent: 0,
                trim: 0,
                livery: 0,
            },
            price: 1000.0,
        });
        let reply = r.run(Command::BuyUsed { id: 5, home: 0 });
        assert!(reply.say.unwrap().contains("already been sold"));
        let reply = r.run(Command::BuyUsed { id: 77, home: 0 });
        assert!(reply.say.unwrap().starts_with("Bought a used"));
        assert_eq!(r.fleet.buses.len(), 1);
        assert!(r.market.items.is_empty());
        // A second player asking for the same offer gets nothing.
        let reply = r.run(Command::BuyUsed { id: 77, home: 0 });
        assert!(reply.say.unwrap().contains("already been sold"));
        assert_eq!(r.fleet.buses.len(), 1);
    }

    #[test]
    fn parts_orders_need_a_storage_and_money() {
        let mut r = Rig::new(1);
        let units = vec![1; KINDS];
        assert!(r
            .run(Command::OrderParts {
                units: units.clone()
            })
            .say
            .unwrap()
            .contains("storage"));
        // The wrong length is ignored, never a panic.
        assert_eq!(
            r.run(Command::OrderParts { units: vec![1, 2] }),
            Reply::default()
        );
        assert!(r.stock.orders.is_empty());
    }

    #[test]
    fn a_parts_order_is_paid_and_queued() {
        let mut r = Rig::new(1);
        assert!(r.fleet.place(Item::Room(Room::Storage), 0, 0));
        let money = r.eco.money;
        let mut units = vec![0; KINDS];
        units[0] = 2;
        let reply = r.run(Command::OrderParts { units });
        assert_eq!(reply.after, Some(After::PartsOrdered));
        assert_eq!(r.stock.orders.len(), 1);
        assert_eq!(r.stock.orders[0].units[0], 2);
        assert!((r.stock.orders[0].due - (100.0 + DELIVERY_MIN)).abs() < 1e-9);
        assert!((money - r.eco.money - 2.0 * Stock::unit_price(0)).abs() < 0.01);
        // An empty order is refused and costs nothing.
        let reply = r.run(Command::OrderParts {
            units: vec![0; KINDS],
        });
        assert!(reply.say.unwrap().contains("Choose some parts"));
        assert_eq!(r.stock.orders.len(), 1);
    }
}
