//! Explicit v5 Lab handoff. The standalone probe has no tools. The desktop
//! keeps role-specific permissions. Neither path returns resumable bindings.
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

pub(crate) mod settings;

// Desktop turns keep their existing tools, access mode and coordinator brief.
// Only a running native assignment can acquire the separate reference block.
use crate::state::{Reply, Run, now};
pub(crate) fn desktop_prompt(
    run: &Run,
    config: &Value,
    job: Option<&str>,
    account: &str,
    gate: impl FnOnce() -> Result<bool, String>,
    callback: &mut dyn FnMut(Value, Instant) -> Value,
) -> Reply {
    let destination = scope(&run.config, account);
    let mut c = config.clone();
    c["bindAccount"] = json!(true);
    c["accountScope"] = json!(account);
    ion_acp::run_fresh(
        &c,
        &run.cancel,
        || {
            if !gate()? {
                return Err("Stopped".into());
            }
            let mut d = run.state.lock().unwrap();
            if d.scope() != destination {
                return Err(ion_acp::ACCOUNT_UNVERIFIED.into());
            }
            let s = d.session()?;
            let plan = s.prepare_delivery(&run.turn, job, &destination, None, now() as i64)?;
            if config["cwd"] != plan.cwd() {
                return Err("Workspace changed".into());
            }
            s.probe(plan, now() as i64)
        },
        |probe, submit| {
            let verified = Instant::now();
            let checked = probe();
            let mut d = run.state.lock().unwrap();
            if d.scope() != destination {
                return Err(ion_acp::ACCOUNT_UNVERIFIED.into());
            }
            d.session()?
                .handoff(checked, &destination, now() as i64, |notes| {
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
mod desktop_tests;
