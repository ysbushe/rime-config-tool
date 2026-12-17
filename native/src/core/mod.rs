#![allow(dead_code)]

pub mod autostart;
pub mod backup;
pub mod deploy;
pub mod dict_index;
pub mod group_repo;
pub mod maintenance;
pub mod patch;
pub mod paths;
pub mod phrase_repo;
pub mod scheme;
pub mod settings;
pub mod symbols;
pub mod update;

use std::fmt;

#[derive(Debug)]
pub enum CoreError {
    Io(std::io::Error),
    Json(serde_json::Error),
    Yaml(serde_yaml::Error),
    Sqlite(rusqlite::Error),
    Conflict(String),
    Invalid(String),
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "IO 错误：{e}"),
            Self::Json(e) => write!(f, "JSON 解析错误：{e}"),
            Self::Yaml(e) => write!(f, "YAML 解析错误：{e}"),
            Self::Sqlite(e) => write!(f, "SQLite 错误：{e}"),
            Self::Conflict(msg) | Self::Invalid(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for CoreError {}

impl From<std::io::Error> for CoreError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<serde_json::Error> for CoreError {
    fn from(value: serde_json::Error) -> Self {
        Self::Json(value)
    }
}

impl From<serde_yaml::Error> for CoreError {
    fn from(value: serde_yaml::Error) -> Self {
        Self::Yaml(value)
    }
}

impl From<rusqlite::Error> for CoreError {
    fn from(value: rusqlite::Error) -> Self {
        Self::Sqlite(value)
    }
}

pub type Result<T> = std::result::Result<T, CoreError>;
