mod support;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    support::run(|source: String| transform_core::td_source::parse_td_source(&source).dialog_data())
}
