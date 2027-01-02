#[derive(Debug, Clone)]
pub(in crate::import) struct Version {
    numbers: Vec<u64>,
    label: String,
}

impl Version {
    pub(in crate::import) fn new(numbers: Vec<u64>, label: impl Into<String>) -> Self {
        Self {
            numbers,
            label: label.into(),
        }
    }

    pub(in crate::import) fn label(&self) -> &str {
        &self.label
    }

    pub(in crate::import) fn is_newer_than(&self, other: &Self) -> bool {
        let length = self.numbers.len().max(other.numbers.len());
        let padded = |version: &Self| {
            let mut numbers = version.numbers.clone();
            numbers.resize(length, 0);
            numbers
        };
        padded(self) > padded(other)
    }
}

pub(in crate::import) struct Identity {
    pub title: String,
    pub version: Result<Version, String>,
}

impl Identity {
    pub(super) fn is_at(&self, label: &str) -> bool {
        self.version
            .as_ref()
            .is_ok_and(|version| version.label() == label)
    }
}
