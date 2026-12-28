//! Blocking client (used by the CLI and the Tauri app).

use crate::{Envelope, PIPE_NAME, Reply, Request, State};
use serde_json::Value;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Write};
use std::time::{Duration, Instant};

#[derive(Debug)]
pub enum ClientError {
    /// Nothing is listening: routing is not running.
    NotRunning,
    Io(io::Error),
    Protocol(String),
    /// The engine refused or failed the request.
    Remote(String),
}

impl std::fmt::Display for ClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotRunning => write!(f, "NetRoute is not running"),
            Self::Io(e) => write!(f, "pipe error: {e}"),
            Self::Protocol(e) => write!(f, "bad reply: {e}"),
            Self::Remote(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ClientError {}

const ERROR_PIPE_BUSY: i32 = 231;

pub struct Client {
    reader: BufReader<File>,
    writer: File,
    next_id: u64,
}

impl Client {
    pub fn connect() -> Result<Self, ClientError> {
        Self::connect_to(PIPE_NAME)
    }

    pub fn connect_to(pipe: &str) -> Result<Self, ClientError> {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            match File::options().read(true).write(true).open(pipe) {
                Ok(f) => {
                    let writer = f.try_clone().map_err(ClientError::Io)?;
                    return Ok(Self {
                        reader: BufReader::new(f),
                        writer,
                        next_id: 1,
                    });
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    return Err(ClientError::NotRunning);
                }
                Err(e)
                    if e.raw_os_error() == Some(ERROR_PIPE_BUSY) && Instant::now() < deadline =>
                {
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(e) => return Err(ClientError::Io(e)),
            }
        }
    }

    pub fn call(&mut self, request: Request) -> Result<Value, ClientError> {
        let id = self.next_id;
        self.next_id += 1;
        let mut line = serde_json::to_string(&Envelope { id, request })
            .map_err(|e| ClientError::Protocol(e.to_string()))?;
        line.push('\n');
        self.writer
            .write_all(line.as_bytes())
            .map_err(ClientError::Io)?;

        let mut buf = String::new();
        if self.reader.read_line(&mut buf).map_err(ClientError::Io)? == 0 {
            return Err(ClientError::Protocol("engine closed the connection".into()));
        }
        let reply: Reply =
            serde_json::from_str(&buf).map_err(|e| ClientError::Protocol(e.to_string()))?;
        if reply.id != id {
            return Err(ClientError::Protocol(format!(
                "reply id {} for request {id}",
                reply.id
            )));
        }
        match (reply.result, reply.error) {
            (_, Some(e)) => Err(ClientError::Remote(e)),
            (Some(v), None) => Ok(v),
            (None, None) => Ok(Value::Null),
        }
    }

    pub fn state(&mut self) -> Result<State, ClientError> {
        let v = self.call(Request::GetState)?;
        serde_json::from_value(v).map_err(|e| ClientError::Protocol(e.to_string()))
    }
}
