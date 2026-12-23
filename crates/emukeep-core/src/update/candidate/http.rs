//! The HTTP the candidate download needs, as a seam: no test reaches a network.

use std::collections::BTreeMap;
use std::path::Path;

/// What a server answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub status: u16,
    /// Header names in lower case.
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }
}

/// GET.
pub trait Http {
    /// The answer to a GET of `url` with `headers`, whatever its status. The reason when there was
    /// no answer: no network, a name that does not resolve, a timeout.
    fn get(&self, url: &str, headers: &[(String, String)]) -> Result<Reply, String>;

    /// Downloads `url` to the file `to`, which is at most `limit` bytes. The status, when it was
    /// not 200, is the error; a partial file is not left behind.
    fn download(&self, url: &str, to: &Path, limit: u64) -> Result<(), String>;
}
