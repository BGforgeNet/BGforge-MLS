//! JSON transport for comparing the native parser with portable hosts.
use std::io::{Read, Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input)?;
    let requests: Vec<transform_core::Request> = serde_json::from_str(&input)?;
    let mut service = transform_core::Service::default();
    let results: Vec<_> = requests.into_iter().map(|request| service.prepare(request)).collect();
    serde_json::to_writer(std::io::stdout().lock(), &results)?;
    std::io::stdout().flush()?;
    Ok(())
}
