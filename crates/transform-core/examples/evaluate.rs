//! JSON transport for portable compile-time value comparisons.
mod support;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    support::run(|request: transform_core::EvaluationRequest| request.evaluate())
}
