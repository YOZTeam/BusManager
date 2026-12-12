//! Own bus stations: the player can put new bus stops on any road. They cost money to build and a
//! monthly upkeep, and work like every other stop (lines, passengers, tooltips).

use bevy::{prelude::*, window::PrimaryWindow};

use crate::{
    ortho_scale,
    osm::MapData,
    render::{Icons, StopBadge, StopMarker},
    ui::{fmt_money, Action, UiAction},
    DestWeights, Economy, GameWorld, Hover, MapCamera, StopQueues, Tool, UiBlock, View,
};

pub use busmanager_sim::stations::*;

pub fn station_actions(
    mut events: EventReader<UiAction>,
    mut st: ResMut<Stations>,
    tool: Res<Tool>,
    view: Res<View>,
    mut eco: ResMut<Economy>,
    real: Res<Time<Real>>,
) {
    for UiAction(a) in events.read() {
        match a {
            Action::ToggleStation => {
                if st.placing {
                    st.placing = false;
                } else if *tool == Tool::Drawing && *view == View::Map {
                    st.placing = true;
                    eco.say(
                        &real,
                        format!(
                            "Click next to a road to build a station for the line ({} + {} per month). B again to stop.",
                            fmt_money(BUILD_COST),
                            fmt_money(MONTHLY_COST)
                        ),
                    );
                }
            }
            Action::Cancel | Action::NewLine | Action::Finish => {
                st.placing = false;
            }
            _ => {}
        }
    }
    if *view != View::Map || *tool != Tool::Drawing {
        st.placing = false;
    }
}

pub fn cursor_world(
    window: &Window,
    cam: &(&Camera, &GlobalTransform, &Projection),
) -> Option<Vec2> {
    let cursor = window.cursor_position()?;
    cam.0.viewport_to_world_2d(cam.1, cursor).ok()
}

/// Where a station would go (road node under the cursor) and whether it is allowed.
fn target(map: &MapData, world: Vec2, scale: f32) -> Option<(Vec2, bool)> {
    let (_, npos) = map.nearest_node(world, 30.0 * scale)?;
    Some((npos, is_free(map, npos)))
}

pub fn station_click(
    mouse: Res<ButtonInput<MouseButton>>,
    block: Res<UiBlock>,
    st: Res<Stations>,
    window: Single<&Window, With<PrimaryWindow>>,
    cam: Single<(&Camera, &GlobalTransform, &Projection), With<MapCamera>>,
    map: Res<MapData>,
    mut eco: ResMut<Economy>,
    real: Res<Time<Real>>,
    hover: Res<Hover>,
    me: Res<crate::commands::LocalPlayer>,
    mut out: EventWriter<crate::commands::GameCommand>,
) {
    if !st.placing || !mouse.just_pressed(MouseButton::Left) || block.0 {
        return;
    }
    let Some(world) = cursor_world(&window, &cam) else {
        return;
    };
    if hover.stop.is_some() {
        eco.say(&real, "There is already a stop here");
        return;
    }
    let Some((npos, _)) = target(&map, world, ortho_scale(cam.2)) else {
        eco.say(&real, "Click on a road");
        return;
    };
    // The command carries the road point; the rules (gap, money) are checked where the game runs.
    out.write(crate::commands::GameCommand {
        player: me.0,
        command: busmanager_proto::Command::BuildStation {
            x: npos.x,
            y: npos.y,
        },
    });
}

pub fn spawn_marker(commands: &mut Commands, i: usize, pos: Vec2, icons: &Icons) {
    commands
        .spawn((
            StopMarker(i),
            Sprite {
                image: icons.stop.clone(),
                custom_size: Some(Vec2::splat(crate::render::ICON_PX)),
                ..default()
            },
            Transform::from_translation(pos.extend(3.0)),
            GameWorld,
        ))
        .with_children(|p| {
            p.spawn((
                StopBadge,
                Sprite {
                    image: icons.badge.clone(),
                    custom_size: Some(Vec2::splat(10.0)),
                    ..default()
                },
                Transform::from_xyz(8.0, 8.0, 0.1),
                Visibility::Hidden,
            ));
        });
}

/// A ring on the road where the station would be built.
pub fn station_preview(
    mut gizmos: Gizmos,
    st: Res<Stations>,
    block: Res<UiBlock>,
    window: Single<&Window, With<PrimaryWindow>>,
    cam: Single<(&Camera, &GlobalTransform, &Projection), With<MapCamera>>,
    map: Res<MapData>,
) {
    if block.0 {
        return;
    }
    let Some(world) = cursor_world(&window, &cam) else {
        return;
    };
    let scale = ortho_scale(cam.2);
    if !st.placing {
        return;
    }
    if let Some((npos, free)) = target(&map, world, scale) {
        let c = if free {
            Color::srgb(0.25, 0.85, 0.45)
        } else {
            Color::srgb(0.95, 0.35, 0.3)
        };
        gizmos.circle_2d(npos, 14.0 * scale, c);
        gizmos.circle_2d(npos, 4.0 * scale, c);
    }
}

/// Loading a save: puts the player's stations back before any line is rebuilt.
pub fn restore(world: &mut World, map: &mut MapData, list: &[(f32, f32, String)], gone: &[usize]) {
    let mut st = Stations::default();
    let mut queues = world.remove_resource::<StopQueues>().unwrap_or_default();
    let mut weights = world.remove_resource::<DestWeights>().unwrap_or_default();
    for (k, (x, y, name)) in list.iter().enumerate() {
        if let Some(i) = add_station(
            map,
            &mut queues,
            &mut weights,
            Vec2::new(*x, *y),
            name.clone(),
        ) {
            let demolished = gone.contains(&k);
            if demolished {
                tombstone(map, &mut queues, &mut weights, i);
            }
            st.own.push(OwnStation {
                pos: map.stops[i].pos,
                name: name.clone(),
                stop: i,
                gone: demolished,
            });
        }
    }
    world.insert_resource(queues);
    world.insert_resource(weights);
    world.insert_resource(st);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map() -> MapData {
        let json = r#"{"elements":[
            {"type":"node","id":1,"lat":33.0,"lon":-7.000},
            {"type":"node","id":2,"lat":33.0,"lon":-6.999},
            {"type":"node","id":3,"lat":33.0,"lon":-6.998},
            {"type":"way","id":10,"nodes":[1,2,3],"tags":{"highway":"residential"}},
            {"type":"node","id":20,"lat":33.0,"lon":-7.000,"tags":{"highway":"bus_stop","name":"A"}},
            {"type":"node","id":21,"lat":33.0,"lon":-6.998,"tags":{"highway":"bus_stop","name":"B"}}
        ]}"#;
        crate::osm::load_overpass(json.as_bytes()).unwrap()
    }

    #[test]
    fn new_station_joins_the_passenger_model() {
        let mut m = map();
        let mut q = StopQueues::new(&m.stops);
        q.waiting[0] = 7.0;
        let mut w = DestWeights::default();
        let mid = m.graph[m.graph.node_indices().nth(1).unwrap()];
        let i = add_station(&mut m, &mut q, &mut w, mid, "My station 1".into()).unwrap();
        assert_eq!(i, 2);
        assert_eq!(m.stops.len(), 3);
        assert_eq!(q.waiting.len(), 3);
        assert_eq!(q.waiting[0], 7.0);
        assert_eq!(w.0.len(), 3);
        // Buses can be routed through the new stop.
        assert!(m.route_loop(&[0, 2, 1]).is_some());
    }

    #[test]
    fn upkeep_is_per_station() {
        let mut s = Stations::default();
        assert_eq!(s.monthly_cost(), 0.0);
        for (k, p) in [Vec2::ZERO, Vec2::X].into_iter().enumerate() {
            s.own.push(OwnStation {
                pos: p,
                name: "x".into(),
                stop: k,
                gone: false,
            });
        }
        assert_eq!(s.monthly_cost(), 2.0 * MONTHLY_COST);
        s.own[0].gone = true;
        assert_eq!(s.monthly_cost(), MONTHLY_COST);
    }

    #[test]
    fn refund_is_half_of_build_price_and_upgrades() {
        assert_eq!(refund(0), 300.0);
        assert_eq!(refund(1), (600.0 + 800.0) / 2.0);
        assert_eq!(refund(3), (600.0 + 800.0 + 1_500.0 + 3_000.0) / 2.0);
    }

    #[test]
    fn demolished_station_is_switched_off_but_keeps_its_number() {
        let mut m = map();
        let mut q = StopQueues::new(&m.stops);
        let mut w = DestWeights::default();
        let mid = m.graph[m.graph.node_indices().nth(1).unwrap()];
        let i = add_station(&mut m, &mut q, &mut w, mid, "My station 1".into()).unwrap();
        q.waiting[i] = 9.0;
        tombstone(&mut m, &mut q, &mut w, i);
        assert!(m.stops[i].removed());
        assert_eq!(m.stops.len(), 3, "numbers of other stops do not move");
        assert_eq!(q.waiting[i], 0.0);
        assert!(!m.stops[0].removed());
        // nobody wants to travel to it any more
        assert!(w.0.iter().all(|row| row.get(i).is_none_or(|x| *x == 0.0)));
    }
}
