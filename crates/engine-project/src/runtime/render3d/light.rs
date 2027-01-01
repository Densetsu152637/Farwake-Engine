//! Light extraction.
use super::*;

/// Enabled light components in stable entity ID order, with validated
/// values and world transforms (identity for a directional light without
/// a Transform).
pub(super) fn extract_lights(
    world: &World,
    baked: Option<&BakedLights>,
) -> Result<Vec<crate::lights::LightInstance3D>> {
    use crate::lights::{
        AreaLight, DirectionalLight, LightInstance3D, PointLight, SceneLight, SpotLight,
    };
    let mut lights = Vec::new();
    for entity in crate::walk::with_any!(world, DirectionalLight, PointLight, SpotLight, AreaLight)
    {
        let mut found = Vec::new();
        if let Some(light) = entity.get::<DirectionalLight>().filter(|l| l.enabled) {
            light.validate()?;
            found.push(SceneLight::Directional(light.clone()));
        }
        if let Some(light) = entity.get::<PointLight>().filter(|l| l.enabled) {
            light.validate()?;
            found.push(SceneLight::Point(light.clone()));
        }
        if let Some(light) = entity.get::<SpotLight>().filter(|l| l.enabled) {
            light.validate()?;
            found.push(SceneLight::Spot(light.clone()));
        }
        if let Some(light) = entity.get::<AreaLight>().filter(|l| l.enabled) {
            light.validate()?;
            found.push(SceneLight::Area(light.clone()));
        }
        if found.is_empty() {
            continue;
        }
        let id = entity
            .get::<AuthoredId>()
            .map(|id| id.id.clone())
            .unwrap_or_else(|| format!("entity:{}", entity.id().to_bits()));
        if let Some(kinds) = baked.and_then(|record| record.entities.get(&id))
            && entity
                .get::<LightmapStatic>()
                .is_some_and(|mark| mark.bake == LightBake::All)
        {
            found.retain(|light| {
                !kinds.contains(&match light {
                    SceneLight::Directional(_) => BakedLight::Directional,
                    SceneLight::Point(_) => BakedLight::Point,
                    SceneLight::Spot(_) => BakedLight::Spot,
                    SceneLight::Area(_) => BakedLight::Area,
                })
            });
            if found.is_empty() {
                continue;
            }
        }
        let directional_only = found
            .iter()
            .all(|light| matches!(light, SceneLight::Directional(_)));
        let matrix = if entity.get::<Transform>().is_some() {
            crate::world_transform(world, entity.id())?.matrix
        } else if directional_only {
            [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ]
        } else {
            return Err(Error::new(
                "render.light.transform",
                format!("{id}: PointLight, SpotLight and AreaLight require Transform"),
            ));
        };
        for light in found {
            lights.push(LightInstance3D {
                id: id.clone(),
                light,
                world: matrix,
            });
        }
    }
    lights.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(lights)
}
