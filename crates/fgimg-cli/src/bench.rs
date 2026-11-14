//! Native BAM table and frame decode ratios.
use crate::Result;
use serde_json::{Value, json};
use std::{hint::black_box, path::Path, time::Instant};

fn median(samples: usize, mut read: impl FnMut() -> Result<()>) -> Result<f64> {
    let mut values = Vec::with_capacity(samples);
    for _ in 0..samples {
        let start = Instant::now();
        read()?;
        values.push(start.elapsed().as_secs_f64());
    }
    values.sort_by(f64::total_cmp);
    Ok(values[samples / 2])
}

pub(crate) fn run(samples: &str, inputs: &[&str]) -> Result<Value> {
    let samples = samples.parse::<usize>()?;
    if !(1..=1000).contains(&samples) || inputs.is_empty() {
        return Err("bench requires 1..1000 samples and at least one BAM file".into());
    }
    let mut result = Vec::new();
    for input in inputs {
        let bytes = std::fs::read(Path::new(input))?;
        let full = median(samples, || {
            black_box(image_ie::bam::Bam::open(bytes.clone())?.animation()?);
            Ok(())
        })?;
        let tables = median(samples, || {
            black_box(image_ie::bam::Bam::open(bytes.clone())?);
            Ok(())
        })?;
        let one = median(samples, || {
            let bam = image_ie::bam::Bam::open(bytes.clone())?;
            if !bam.frames.is_empty() {
                black_box(bam.decode(0)?);
            }
            Ok(())
        })?;
        let four = median(samples, || {
            let bam = image_ie::bam::Bam::open(bytes.clone())?;
            for i in 0..bam.frames.len().min(4) {
                black_box(bam.decode(i)?);
            }
            Ok(())
        })?;
        let divisor = full.max(f64::MIN_POSITIVE);
        result.push(json!({"input":input,"samples":samples,"tablesRatio":tables/divisor,"oneFrameRatio":one/divisor,"fourFramesRatio":four/divisor}));
    }
    Ok(json!(result))
}
