use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }
}

pub trait Http {
    fn get(&self, url: &str, headers: &[(String, String)]) -> Result<Reply, String>;

    fn download(&self, url: &str, to: &Path, limit: u64) -> Result<(), String>;
}
