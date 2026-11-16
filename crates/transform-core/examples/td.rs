//! JSON transport for portable TD comparisons.
mod support;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut service = transform_core::Service::default();
    support::run(|request| service.transform_td(request))
}
