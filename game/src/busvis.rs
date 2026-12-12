//! The look of buses on the map: a bus icon and a plate in the line colour. The rules (`sim`) only
//! create the `Bus` and its position; this system dresses every new bus.

use bevy::prelude::*;

use crate::{
    dispatch::Bus,
    fleet::{Catalog, Fleet, Paint},
    Lines,
};

fn bus_sprite(icon: Handle<Image>, length: f32) -> Sprite {
    Sprite {
        image: icon,
        custom_size: Some(crate::busicon::map_size(length)),
        ..default()
    }
}

/// A rounded plate in the line colour under the bus, so lines stay recognisable.
fn outline_sprite(color: Color, length: f32) -> Sprite {
    let size = crate::busicon::map_size(length) * Vec2::new(0.96, 0.9) + Vec2::new(3.0, 3.0);
    match crate::render::BUS_IMAGES.get() {
        Some(i) => Sprite {
            image: i.outline.clone(),
            color: color.with_alpha(0.9),
            custom_size: Some(size),
            ..default()
        },
        None => Sprite::from_color(color, size),
    }
}

/// Gives every bus that appeared this frame its sprite.
pub fn attach(
    mut commands: Commands,
    new: Query<(Entity, &Bus), Added<Bus>>,
    fleet: Res<Fleet>,
    catalog: Res<Catalog>,
    lines: Res<Lines>,
) {
    for (entity, bus) in &new {
        let Some(fb) = fleet.get(bus.fleet) else {
            continue;
        };
        let Some(spec) = catalog.0.get(fb.spec) else {
            continue;
        };
        let (rgb, pattern) = match fb.paint {
            Some(p) => (p.rgb, p.style()),
            None => (Paint::of_color(spec.color), 0),
        };
        let color = lines.0.get(bus.line).map_or(Color::WHITE, |l| l.color);
        commands.entity(entity).insert(bus_sprite(
            crate::busicon::icon_for(fb.spec, rgb, pattern),
            spec.length,
        ));
        commands.entity(entity).with_children(|c| {
            c.spawn((
                outline_sprite(color, spec.length),
                Transform::from_xyz(0.0, 0.0, -0.1),
            ));
        });
    }
}
