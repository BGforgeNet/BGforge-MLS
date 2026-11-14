//! Multipart animation composition around a shared anchor.

use crate::{Animation, ColourModel, Error, Frame, MAX_ANIMATION_PIXELS, pixel_count};
use std::collections::BTreeMap;

fn animated(sequence: Option<&Vec<usize>>) -> bool {
    sequence.is_some_and(|refs| {
        refs.first()
            .is_some_and(|first| refs.iter().any(|index| index != first))
    })
}

fn art(part: &Animation, cycle: usize) -> bool {
    part.sequences.get(cycle).is_some_and(|refs| {
        refs.iter().any(|&index| {
            part.frames
                .get(index)
                .is_some_and(|frame| u64::from(frame.width) * u64::from(frame.height) > 1)
        })
    })
}

fn frame(pieces: &[&Frame], transparent: u8, model: ColourModel) -> Result<Frame, Error> {
    let drawn: Vec<_> = pieces
        .iter()
        .filter(|piece| piece.width > 0 && piece.height > 0)
        .collect();
    let mut out = Frame {
        width: 0,
        height: 0,
        offset_x: 0,
        offset_y: 0,
        pixels: Vec::new(),
    };
    if drawn.is_empty() {
        return Ok(out);
    }
    let left = drawn
        .iter()
        .map(|piece| -i64::from(piece.offset_x))
        .min()
        .ok_or(Error::TooLarge)?;
    let top = drawn
        .iter()
        .map(|piece| -i64::from(piece.offset_y))
        .min()
        .ok_or(Error::TooLarge)?;
    let right = drawn
        .iter()
        .map(|piece| -i64::from(piece.offset_x) + i64::from(piece.width))
        .max()
        .ok_or(Error::TooLarge)?;
    let bottom = drawn
        .iter()
        .map(|piece| -i64::from(piece.offset_y) + i64::from(piece.height))
        .max()
        .ok_or(Error::TooLarge)?;
    out.width = u32::try_from(right - left).map_err(|_| Error::TooLarge)?;
    out.height = u32::try_from(bottom - top).map_err(|_| Error::TooLarge)?;
    out.offset_x = i32::try_from(-left).map_err(|_| Error::TooLarge)?;
    out.offset_y = i32::try_from(-top).map_err(|_| Error::TooLarge)?;
    let stride = model.stride();
    out.pixels = vec![
        if model == ColourModel::Indexed { transparent } else { 0 };
        pixel_count(out.width, out.height)?
            .checked_mul(stride)
            .ok_or(Error::TooLarge)?
    ];
    let width = usize::try_from(out.width).map_err(|_| Error::TooLarge)?;
    for piece in drawn {
        piece.validate(model)?;
        let x = usize::try_from(-i64::from(piece.offset_x) - left).map_err(|_| Error::TooLarge)?;
        let y = usize::try_from(-i64::from(piece.offset_y) - top).map_err(|_| Error::TooLarge)?;
        let w = usize::try_from(piece.width).map_err(|_| Error::TooLarge)?;
        let h = usize::try_from(piece.height).map_err(|_| Error::TooLarge)?;
        for row in 0..h {
            for column in 0..w {
                let from = (row * w + column) * stride;
                let to = ((y + row) * width + x + column) * stride;
                if model == ColourModel::Indexed {
                    let value = piece.pixels[from];
                    if value != transparent {
                        out.pixels[to] = value;
                    }
                } else {
                    let alpha = u32::from(piece.pixels[from + 3]);
                    if alpha == 0 {
                        continue;
                    }
                    let behind = u32::from(out.pixels[to + 3]);
                    let combined = alpha * 255 + behind * (255 - alpha);
                    for channel in 0..3 {
                        let numerator = u32::from(piece.pixels[from + channel]) * alpha * 255
                            + u32::from(out.pixels[to + channel]) * behind * (255 - alpha);
                        out.pixels[to + channel] =
                            u8::try_from((numerator + combined / 2) / combined).map_err(|_| Error::TooLarge)?;
                    }
                    out.pixels[to + 3] = u8::try_from((combined + 127) / 255).map_err(|_| Error::TooLarge)?;
                }
            }
        }
    }
    Ok(out)
}

/// A cycle disagreement refuses only a spatial assembly. Paired files may have different dead slots.
pub fn compose(parts: &[&Animation], transparent: u8) -> Result<Option<Animation>, Error> {
    let Some(reference) = parts.first() else {
        return Ok(None);
    };
    if parts.iter().any(|part| part.model != reference.model) {
        let expanded = parts
            .iter()
            .map(|part| {
                if part.model == ColourModel::Rgba {
                    return Ok((*part).clone());
                }
                let palette = part
                    .palette
                    .as_ref()
                    .ok_or_else(|| Error::Invalid("Indexed part has no palette".into()))?;
                let frames = part
                    .frames
                    .iter()
                    .map(|frame| {
                        frame.validate(ColourModel::Indexed)?;
                        let mut pixels = Vec::with_capacity(frame.pixels.len().checked_mul(4).ok_or(Error::TooLarge)?);
                        for &index in &frame.pixels {
                            pixels.extend(if index == transparent {
                                [0; 4]
                            } else {
                                palette[usize::from(index)]
                            });
                        }
                        Ok(Frame {
                            width: frame.width,
                            height: frame.height,
                            offset_x: frame.offset_x,
                            offset_y: frame.offset_y,
                            pixels,
                        })
                    })
                    .collect::<Result<_, Error>>()?;
                Ok(Animation {
                    model: ColourModel::Rgba,
                    palette: None,
                    frames,
                    sequences: part.sequences.clone(),
                    fps: part.fps,
                    action_frame: part.action_frame,
                    direction_x: part.direction_x,
                    direction_y: part.direction_y,
                })
            })
            .collect::<Result<Vec<_>, Error>>()?;
        return compose(&expanded.iter().collect::<Vec<_>>(), 0);
    }
    let cycles = parts.iter().map(|part| part.sequences.len()).max().unwrap_or(0);
    let paired = parts.iter().any(|part| {
        part.sequences.iter().enumerate().any(|(cycle, refs)| {
            !animated(Some(refs)) && parts.iter().any(|other| animated(other.sequences.get(cycle)))
        })
    });
    if !paired {
        for cycle in 0..cycles {
            let mut lengths = parts
                .iter()
                .filter(|part| animated(part.sequences.get(cycle)))
                .filter_map(|part| part.sequences.get(cycle).map(Vec::len));
            if let Some(first) = lengths.next()
                && lengths.any(|length| length != first)
            {
                return Ok(None);
            }
        }
    }
    let mut out = Animation {
        frames: Vec::new(),
        sequences: Vec::new(),
        ..(*reference).clone()
    };
    let mut by_refs = BTreeMap::<Vec<(usize, Option<usize>)>, usize>::new();
    let mut pixels = 0_usize;
    for cycle in 0..cycles {
        let mut contributing: Vec<_> = parts
            .iter()
            .enumerate()
            .filter(|(_, part)| animated(part.sequences.get(cycle)))
            .map(|(index, _)| index)
            .collect();
        if paired && contributing.len() > 1 {
            let longest = contributing
                .iter()
                .filter_map(|&index| parts[index].sequences.get(cycle).map(Vec::len))
                .max()
                .unwrap_or(0);
            contributing.retain(|&index| {
                parts[index]
                    .sequences
                    .get(cycle)
                    .is_some_and(|refs| refs.len() == longest)
            });
        }
        if contributing.is_empty() {
            contributing = parts
                .iter()
                .enumerate()
                .filter(|(_, part)| art(part, cycle))
                .map(|(index, _)| index)
                .collect();
        }
        if contributing.is_empty() {
            contributing = (0..parts.len()).collect();
        }
        let length = contributing
            .iter()
            .filter_map(|&index| parts[index].sequences.get(cycle).map(Vec::len))
            .max()
            .unwrap_or(0);
        let mut sequence = Vec::with_capacity(length);
        for position in 0..length {
            let refs: Vec<_> = contributing
                .iter()
                .map(|&index| {
                    (
                        index,
                        parts[index]
                            .sequences
                            .get(cycle)
                            .and_then(|refs| refs.get(position))
                            .copied(),
                    )
                })
                .collect();
            let index = if let Some(&seen) = by_refs.get(&refs) {
                seen
            } else {
                let pieces: Vec<_> = refs
                    .iter()
                    .filter_map(|&(part, index)| index.and_then(|index| parts[part].frames.get(index)))
                    .collect();
                let composed = frame(&pieces, transparent, reference.model)?;
                pixels = pixels
                    .checked_add(composed.pixels.len())
                    .filter(|&pixels| pixels <= MAX_ANIMATION_PIXELS * reference.model.stride())
                    .ok_or(Error::TooLarge)?;
                let index = out.frames.len();
                out.frames.push(composed);
                by_refs.insert(refs, index);
                index
            };
            sequence.push(index);
        }
        out.sequences.push(sequence);
    }
    Ok(Some(out))
}
