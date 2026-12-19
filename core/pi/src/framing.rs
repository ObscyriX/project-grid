#[derive(Debug, Clone, PartialEq)]
pub enum Record {
    Json(serde_json::Value),
    Bad(String),
}

pub struct RecordReader {
    pending: Vec<u8>,
}

impl RecordReader {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self {
            pending: Vec::new(),
        }
    }

    pub fn push(&mut self, bytes: &[u8]) -> Vec<Record> {
        self.pending.extend_from_slice(bytes);

        let mut records = Vec::new();
        let mut start = 0;
        while let Some(relative_end) = self.pending[start..].iter().position(|byte| *byte == b'\n')
        {
            let end = start + relative_end;
            let line_end = if end > start && self.pending[end - 1] == b'\r' {
                end - 1
            } else {
                end
            };
            let raw = &self.pending[start..line_end];
            records.push(match serde_json::from_slice(raw) {
                Ok(value) => Record::Json(value),
                Err(_) => Record::Bad(String::from_utf8_lossy(raw).into_owned()),
            });
            start = end + 1;
        }
        if start != 0 {
            self.pending.drain(..start);
        }
        records
    }
}
