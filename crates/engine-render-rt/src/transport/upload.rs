//! Single storage binding shared by shading records, local UVs and packed texels.

use super::{MAX_LIGHTS, PathLight, PathMaterial, PathTexture};
use crate::{MAX_RT_MATERIALS, RtError, error::invalid};
use std::collections::HashMap;
use wgpu::util::DeviceExt;

const MATERIAL_WORDS: usize = 20;
const MAX_BYTES: u64 = 128 << 20;

fn direction(d: [f32; 3]) -> Result<[f32; 3], RtError> {
    let length = d.iter().map(|v| v * v).sum::<f32>().sqrt();
    if !length.is_normal() {
        return Err(invalid("light direction must have finite nonzero length"));
    }
    Ok(d.map(|v| v / length))
}

fn pack_light(light: PathLight) -> Result<[f32; 12], RtError> {
    // Zero range encodes the directional case. Outer cosine -2 denotes a point.
    let (position, range, axis, inner, outer, energy) = match light {
        PathLight::Directional {
            direction: d,
            irradiance,
        } => ([0.; 3], 0., direction(d)?, 1., -2., irradiance),
        PathLight::Point {
            position,
            range,
            intensity,
        } => (position, range, [0.; 3], 1., -2., intensity),
        PathLight::Spot {
            position,
            range,
            direction: d,
            inner_cos,
            outer_cos,
            intensity,
        } => {
            if !(-1.0..=1.0).contains(&outer_cos) || !(inner_cos > outer_cos && inner_cos <= 1.) {
                return Err(invalid(
                    "spot cone requires -1 <= outer_cos < inner_cos <= 1",
                ));
            }
            (
                position,
                range,
                direction(d)?,
                inner_cos,
                outer_cos,
                intensity,
            )
        }
    };
    if !position.iter().all(|x| x.is_finite())
        || !energy.iter().all(|x| x.is_finite() && *x >= 0.)
        || (!matches!(light, PathLight::Directional { .. }) && !(range.is_normal() && range > 0.))
    {
        return Err(invalid("invalid light position, radiance or range"));
    }
    Ok([
        position[0],
        position[1],
        position[2],
        range,
        axis[0],
        axis[1],
        axis[2],
        inner,
        energy[0],
        energy[1],
        energy[2],
        outer,
    ])
}

fn pack_material(m: &PathMaterial<'_>) -> Result<[u32; MATERIAL_WORDS], RtError> {
    let unit = [m.metallic, m.roughness, m.transmission, m.alpha_cutoff];
    if !unit
        .iter()
        .chain(&m.base_color)
        .all(|v| (0.0..=1.0).contains(v))
        || !(1.0..=3.0).contains(&m.ior)
        || !m.emission.iter().all(|x| x.is_finite() && *x >= 0.)
    {
        return Err(invalid(
            "invalid surface colour, emission, fractions or IOR",
        ));
    }
    let mut words = [0; MATERIAL_WORDS];
    words[..4].copy_from_slice(&m.base_color.map(f32::to_bits));
    words[4..7].copy_from_slice(&m.emission.map(f32::to_bits));
    words[7] = m.ior.to_bits();
    words[8..12].copy_from_slice(&unit.map(f32::to_bits));
    Ok(words)
}

/// The table being laid out. A check measures it and copies nothing.
struct Table {
    len: usize,
    words: Option<Vec<u32>>,
}

#[derive(Default)]
struct Maps {
    texels: HashMap<(*const u8, usize), u32>,
    uvs: HashMap<(*const [f32; 2], usize), u32>,
}

impl Maps {
    fn append(
        &mut self,
        table: &mut Table,
        texture: PathTexture<'_>,
        limit: usize,
    ) -> Result<[u32; 5], RtError> {
        let PathTexture {
            width,
            height,
            rgba8,
            uvs,
        } = texture;
        if width == 0
            || height == 0
            || width > 16384
            || height > 16384
            || rgba8.len() != width as usize * height as usize * 4
            || uvs.is_empty()
        {
            return Err(invalid(
                "invalid path texture extent, byte count or missing UVs",
            ));
        }
        let pixels = self.texels.entry((rgba8.as_ptr(), rgba8.len()));
        let coords = self.uvs.entry((uvs.as_ptr(), uvs.len()));
        let extra_pixels = if matches!(pixels, std::collections::hash_map::Entry::Vacant(_)) {
            rgba8.len() / 4
        } else {
            0
        };
        let extra_coords = if matches!(coords, std::collections::hash_map::Entry::Vacant(_)) {
            uvs.len().saturating_mul(2)
        } else {
            0
        };
        let extra = extra_pixels.saturating_add(extra_coords);
        if extra > limit - table.len {
            return Err(invalid("path textures exceed storage budget"));
        }
        if let Some(words) = &mut table.words {
            // Geometric growth avoids copying the whole table for each new map.
            let target = (words.len() + extra)
                .max(words.capacity().saturating_mul(2))
                .min(limit);
            if words.len() + extra > words.capacity()
                && words.try_reserve_exact(target - words.len()).is_err()
            {
                return Err(invalid("path textures exceed storage budget"));
            }
        }
        if extra_coords > 0
            && !uvs
                .iter()
                .flatten()
                .all(|v| v.is_finite() && v.abs() <= 1e6)
        {
            return Err(invalid("UV must be finite within +/- 1e6"));
        }
        let pixel_offset = *pixels.or_insert_with(|| {
            let offset = table.len as u32;
            table.len += rgba8.len() / 4;
            if let Some(words) = &mut table.words {
                words.extend(
                    rgba8
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .copied()
                        .map(u32::from_le_bytes),
                );
            }
            offset
        });
        let uv_offset = *coords.or_insert_with(|| {
            let offset = table.len as u32;
            table.len += uvs.len() * 2;
            if let Some(words) = &mut table.words {
                words.extend(uvs.iter().flatten().map(|v| v.to_bits()));
            }
            offset
        });
        Ok([pixel_offset, width, height, uv_offset, uvs.len() as u32])
    }
}

fn pack(
    materials: &[PathMaterial<'_>],
    lights: &[PathLight],
    limit: usize,
    copy: bool,
) -> Result<Table, RtError> {
    if materials.is_empty() || materials.len() > MAX_RT_MATERIALS || lights.len() > MAX_LIGHTS {
        return Err(invalid(
            "scene paths require 1..=65536 materials and at most 32 lights",
        ));
    }
    let base = 1 + lights.len() * 12;
    let header = base + materials.len() * MATERIAL_WORDS;
    if header > limit {
        return Err(invalid("path shading table exceeds storage budget"));
    }
    let mut table = Table {
        len: header,
        words: copy.then(|| Vec::with_capacity(header)),
    };
    // Skip candidate processing entirely in scenes with no masked surfaces.
    let masked = materials.iter().any(|m| m.alpha_cutoff > 0.);
    if let Some(words) = &mut table.words {
        words.push(lights.len() as u32 | (u32::from(masked) << 31));
    }
    for &light in lights {
        let packed = pack_light(light)?.map(f32::to_bits);
        if let Some(words) = &mut table.words {
            words.extend(packed);
        }
    }
    if let Some(words) = &mut table.words {
        words.resize(header, 0);
    }
    let mut maps = Maps::default();
    for (index, m) in materials.iter().enumerate() {
        let mut record = pack_material(m)?;
        if let Some(texture) = m.texture {
            record[12..17].copy_from_slice(&maps.append(&mut table, texture, limit)?);
        }
        if let Some(words) = &mut table.words {
            let offset = base + index * MATERIAL_WORDS;
            words[offset..offset + MATERIAL_WORDS].copy_from_slice(&record);
        }
    }
    Ok(table)
}

fn word_limit(limits: &wgpu::Limits) -> usize {
    let bytes = MAX_BYTES
        .min(limits.max_storage_buffer_binding_size)
        .min(limits.max_buffer_size);
    bytes as usize / 4
}

pub(super) fn check(
    limits: &wgpu::Limits,
    materials: &[PathMaterial<'_>],
    lights: &[PathLight],
) -> Result<(), RtError> {
    pack(materials, lights, word_limit(limits), false).map(drop)
}

pub(super) fn tables(
    device: &wgpu::Device,
    materials: &[PathMaterial<'_>],
    lights: &[PathLight],
) -> Result<(wgpu::Buffer, u32), RtError> {
    let words = pack(materials, lights, word_limit(&device.limits()), true)?
        .words
        .unwrap_or_default();
    let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("engine-render-rt scene shading"),
        contents: bytemuck::cast_slice(&words),
        usage: wgpu::BufferUsages::STORAGE,
    });
    Ok((buffer, materials.len() as u32))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn textured<'a>(rgba8: &'a [u8], uvs: &'a [[f32; 2]]) -> PathMaterial<'a> {
        PathMaterial {
            texture: Some(PathTexture {
                width: 1,
                height: 1,
                rgba8,
                uvs,
            }),
            ..Default::default()
        }
    }

    #[test]
    fn shared_texels_and_local_uvs_fit_exact_budget() {
        let rgba = [1, 2, 3, 4];
        let a = textured(&rgba, &[[0., 0.]]);
        let b = textured(&rgba, &[[1., 1.]]);
        let records = [a, a, b];
        // One count, three 80-byte surfaces, one RGBA8, two distinct UVs.
        let words = 1 + 3 * 20 + 1 + 4;
        assert!(pack(&records, &[], words - 1, true).is_err());
        // A check measures the same layout without building the words.
        assert!(pack(&records, &[], words - 1, false).is_err());
        let measured = pack(&records, &[], words, false).unwrap();
        assert_eq!((measured.len, measured.words), (words, None));
        let data = pack(&records, &[], words, true).unwrap().words.unwrap();
        assert_eq!(data.len(), words);
        assert_eq!(data[61], 0x04030201);
    }

    #[test]
    fn rejects_invalid_shading_before_upload() {
        let m = PathMaterial::default();
        for bad in [
            PathMaterial {
                roughness: f32::NAN,
                ..m
            },
            PathMaterial { ior: 0., ..m },
            PathMaterial {
                transmission: 1.1,
                ..m
            },
            PathMaterial {
                emission: [-1.; 3],
                ..m
            },
            textured(&[0; 3], &[[0., 0.]]),
            textured(&[0; 4], &[[f32::INFINITY, 0.]]),
        ] {
            assert!(pack(&[bad], &[], 100, false).is_err());
        }
        assert!(pack(&[], &[], 100, false).is_err());
        for light in [
            PathLight::Directional {
                direction: [0.; 3],
                irradiance: [1.; 3],
            },
            PathLight::Point {
                position: [0.; 3],
                range: 0.,
                intensity: [1.; 3],
            },
            PathLight::Spot {
                position: [0.; 3],
                direction: [0., 0., 1.],
                range: 1.,
                inner_cos: 0.5,
                outer_cos: 0.6,
                intensity: [1.; 3],
            },
        ] {
            assert!(pack(&[m], &[light], 100, false).is_err());
        }
        let light = PathLight::Directional {
            direction: [0., 1., 0.],
            irradiance: [1.; 3],
        };
        assert!(pack(&[m], &[light; MAX_LIGHTS + 1], 1000, false).is_err());
    }
}
