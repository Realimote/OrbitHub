#[path = "../../../../src/platform/everything.rs"]
mod ipc;
use crate::providers::{Outcome, LIMIT};
use provider_logic::probe_cache::ProviderStatus;

pub fn probe(sample: &str, names: &mut Vec<String>) -> Outcome {
    match ipc::request(sample, LIMIT) {
        Ok((id, bytes)) => crate::providers::everything_result(id, bytes, names),
        Err(ipc::Failure::Timeout) => Outcome::Timeout,
        Err(ipc::Failure::Status(ProviderStatus::NotRunning)) => Outcome::MissingWindow,
        Err(ipc::Failure::Status(ProviderStatus::IpcDenied)) => Outcome::Denied,
        Err(_) => Outcome::Failed,
    }
}
