//! JSON transport for comparing the native parser with portable hosts.
mod support;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut service = transform_core::Service::default();
    support::run(|request| service.prepare(request))
}
