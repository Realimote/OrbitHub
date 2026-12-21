//! Serialize IPC windows on one worker. Dropped reply channels cancel queued work.
use crate::{
    everything,
    search::{self, Row},
};
use data_logic::config::SearchSettings;
use provider_logic::{
    everything_ipc::{decode_reply, CopyData},
    listary::{parse_search_response, ListaryEndpoint, SearchRequest},
    probe_cache::{ProbeCache, Provider, ProviderStatus as Status},
};
use std::{
    sync::{OnceLock, RwLock},
    time::{Duration, Instant},
};

type Paths = Vec<(String, bool)>;
pub type Statuses = [Option<Status>; 2];
static STATUS: RwLock<Statuses> = RwLock::new([None; 2]);
static QUEUE: OnceLock<flume::Sender<Job>> = OnceLock::new();
struct Job {
    config: SearchSettings,
    query: Option<String>,
    reply: Option<flume::Sender<Vec<Row>>>,
}

pub fn statuses() -> Statuses {
    *STATUS.read().unwrap_or_else(|e| e.into_inner())
}

fn everything(query: &str, limit: u32) -> Result<Paths, Status> {
    let (id, bytes) = everything::request(query, limit).map_err(|e| match e {
        everything::Failure::Timeout => Status::Error,
        everything::Failure::Status(s) => s,
    })?;
    let count = bytes
        .get(20..24)
        .and_then(|b| b.try_into().ok())
        .map(u32::from_le_bytes);
    if count.is_none_or(|n| n > limit) {
        return Err(Status::Error);
    }
    let rows = CopyData::new(id, bytes)
        .and_then(|r| decode_reply(&r))
        .map_err(|_| Status::Error)?;
    rows.items
        .into_iter()
        .map(|item| {
            if item.name.is_empty() || item.name.contains(['\\', '/']) {
                return Err(Status::Error);
            }
            let path = if item.path.is_empty() {
                format!("{}\\", item.name)
            } else {
                format!(r"{}\{}", item.path.trim_end_matches('\\'), item.name)
            };
            Ok((path, item.is_folder))
        })
        .collect()
}

fn listary(query: &str, limit: u32, port: u16) -> Result<Paths, Status> {
    let endpoint = ListaryEndpoint::new(port).map_err(|_| Status::Error)?;
    let request = SearchRequest::new(query, limit).map_err(|_| Status::Error)?;
    let body = serde_json::to_string(&request).map_err(|_| Status::Error)?;
    let agent = ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .proxy(None)
            .max_redirects(0)
            .timeout_connect(Some(Duration::from_millis(100)))
            .timeout_global(Some(Duration::from_millis(1500)))
            .build(),
    );
    let mut response = agent
        .post(endpoint.search_url())
        .header("Content-Type", "application/json")
        .send(body.as_str())
        .map_err(|e| match e {
            ureq::Error::Io(ref e) if e.kind() == std::io::ErrorKind::ConnectionRefused => {
                Status::ApiDisabled
            }
            _ => Status::Error,
        })?;
    if response.status().as_u16() != 200 {
        return Err(Status::Error);
    }
    let data = response
        .body_mut()
        .with_config()
        .limit(1_048_576)
        .read_to_string()
        .map_err(|_| Status::Error)?;
    let rows = parse_search_response(&data).map_err(|_| Status::Error)?;
    if rows.items.len() > limit as usize || rows.items.iter().any(|v| v.path.trim().is_empty()) {
        return Err(Status::Error);
    }
    Ok(rows
        .items
        .into_iter()
        .map(|v| (v.path, v.is_folder))
        .collect())
}

fn run(rx: flume::Receiver<Job>) {
    let start = Instant::now();
    let now = || start.elapsed().as_millis() as u64;
    let mut cache = ProbeCache::default();
    let mut previous = None;
    while let Ok(job) = rx.recv() {
        let settings = job.config;
        let flags = (
            settings.everything.enabled,
            settings.listary.enabled,
            settings.listary.port,
        );
        if previous != Some(flags) {
            cache = ProbeCache::default();
            previous = Some(flags);
            *STATUS.write().unwrap_or_else(|e| e.into_inner()) = [None; 2];
        }
        let limit = settings.limits.files.clamp(1, 8);
        let test = job.query.is_none();
        let query = job.query.as_deref().unwrap_or("notepad.exe");
        let mut source = None;
        for (index, (provider, enabled)) in [
            (Provider::Everything, flags.0),
            (Provider::Listary, flags.1),
        ]
        .into_iter()
        .enumerate()
        {
            if !enabled
                || job
                    .reply
                    .as_ref()
                    .is_some_and(flume::Sender::is_disconnected)
            {
                continue;
            }
            if !test
                && cache
                    .status_if_fresh(provider, now())
                    .is_some_and(|s| !s.is_usable())
            {
                continue;
            }
            let result = match provider {
                Provider::Everything => everything(query, limit.into()),
                Provider::Listary => listary(query, limit.into(), flags.2),
            };
            let status = result.as_ref().err().copied().unwrap_or(Status::Connected);
            cache.record(provider, status, now());
            STATUS.write().unwrap_or_else(|e| e.into_inner())[index] = Some(status);
            if let Ok(rows) = result {
                if !test {
                    source = Some((provider, rows));
                    break;
                }
            }
        }
        let rows = if test {
            vec![]
        } else {
            search::files(query, source, limit)
        };
        if let Some(reply) = job.reply {
            let _ = reply.send(rows);
        }
    }
}

pub fn start(config: SearchSettings) {
    let _ = queue().try_send(Job {
        config,
        query: None,
        reply: None,
    });
}

fn queue() -> &'static flume::Sender<Job> {
    QUEUE.get_or_init(|| {
        let (tx, rx) = flume::bounded(8);
        let _ = std::thread::Builder::new()
            .name("orbit-files".into())
            .spawn(move || run(rx));
        tx
    })
}

pub async fn query(config: SearchSettings, query: Option<String>) -> Vec<Row> {
    let tx = queue();
    let (reply, rx) = flume::bounded(1);
    let fallback = || {
        query
            .as_deref()
            .map_or_else(Vec::new, |q| search::files(q, None, 8))
    };
    if tx
        .send_async(Job {
            reply: Some(reply),
            query: query.clone(),
            config,
        })
        .await
        .is_err()
    {
        return fallback();
    }
    rx.recv_async().await.unwrap_or_else(|_| fallback())
}
