use serde::{Serialize, de::DeserializeOwned};
use std::io::{ErrorKind, Read, Write};

pub fn run<T: DeserializeOwned, R: Serialize>(transform: impl FnMut(T) -> R) -> Result<(), Box<dyn std::error::Error>> {
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input)?;
    let requests: Vec<T> = serde_json::from_str(&input)?;
    let results: Vec<R> = requests.into_iter().map(transform).collect();
    let mut output = std::io::stdout().lock();
    if let Err(error) = serde_json::to_writer(&mut output, &results) {
        if error.io_error_kind() == Some(ErrorKind::BrokenPipe) {
            return Ok(());
        }
        return Err(error.into());
    }
    match output.flush() {
        Err(error) if error.kind() != ErrorKind::BrokenPipe => Err(error.into()),
        _ => Ok(()),
    }
}
