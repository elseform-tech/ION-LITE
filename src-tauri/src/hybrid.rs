//! Explicit v5 Lab handoff. No renderer entry point, automatic upgrade, tools,
//! or resumable thread. The normal desktop keeps its existing v2–v4 paths.
pub(crate) use crate::memory::scope_key as scope;
use ion_storage::v3::hybrid::learning::{Delivery, Session};
use serde_json::{Value, json};
use std::{
    sync::{Mutex, atomic::AtomicBool},
    time::Instant,
};

#[cfg(all(test, unix))]
mod tests;

/// The connection and account come from the trusted host. The request, cwd and
/// recipients come from the same native SQLite assignment as the memory check.
pub fn run(
    session: &Mutex<Session>,
    connection: &Value,
    account: &str,
    plan: Delivery,
    cancel: &AtomicBool,
    callback: &mut dyn FnMut(Value, Instant) -> Value,
) -> Result<Value, String> {
    let destination = scope(connection, account);
    if !connection.is_object()
        || connection["reviewed"] == true
        || !connection["sessionId"].is_null()
        || account.is_empty()
        || !plan.matches_scope(&destination)
    {
        return Err(ion_acp::ACCOUNT_UNVERIFIED.into());
    }
    let mut config = connection.clone();
    config["cwd"] = json!(plan.cwd());
    config["prompt"] = json!(plan.prompt());
    config["access"] = json!("read-only");
    config["mcpServers"] = json!([]);
    config["bindAccount"] = json!(true);
    config["accountScope"] = json!(account);
    ion_acp::run_fresh(
        &config,
        cancel,
        || {
            let probe = session
                .lock()
                .map_err(|_| "Memory writer unavailable")?
                .probe(plan, crate::state::now() as i64)?;
            Ok(probe)
        },
        |probe, submit| {
            let verified = Instant::now();
            let checked = probe();
            let writer = session.lock().map_err(|_| "Memory writer unavailable")?;
            writer.handoff(checked, &destination, crate::state::now() as i64, |notes| {
                if verified.elapsed() >= std::time::Duration::from_secs(1) {
                    return Err(ion_acp::ACCOUNT_UNVERIFIED.into());
                }
                submit(notes)
            })
        },
        callback,
    )
}

#[cfg(all(test, unix))]
mod revocation;
