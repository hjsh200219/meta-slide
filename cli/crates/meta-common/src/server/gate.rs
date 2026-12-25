use std::collections::HashSet;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Shared IP and Host gate for loopback and same-account Tailscale listeners.
pub struct Gate {
    pub port: u16,
    pub hosts: HashSet<String>,
    pub peers: HashSet<String>,
    last: Mutex<Instant>,
}

impl Gate {
    pub fn new(port: u16, hosts: HashSet<String>, peers: HashSet<String>) -> Self {
        Self {
            port,
            hosts,
            peers,
            last: Mutex::new(Instant::now()),
        }
    }
    pub fn allowed(&self, client: &str, host_header: &str) -> bool {
        *self.last.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
        if !matches!(client, "127.0.0.1" | "::1") && !self.peers.contains(client) {
            return false;
        }
        if host_header
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '/' | '\\' | '@' | '?' | '#'))
        {
            return false;
        }
        let Some((host, port)) = host_header.rsplit_once(':') else {
            return false;
        };
        if port.is_empty()
            || !port.bytes().all(|c| c.is_ascii_digit())
            || port.parse::<u16>() != Ok(self.port)
        {
            return false;
        }
        let host = host.to_ascii_lowercase();
        matches!(host.as_str(), "localhost" | "127.0.0.1") || self.hosts.contains(&host)
    }
    pub fn idle_for(&self) -> Duration {
        self.last
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .elapsed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gate_rejects_rebinding_and_other_accounts() {
        let g = Gate::new(
            8766,
            ["machine.tail.ts.net".into()].into(),
            ["100.2.2.2".into()].into(),
        );
        assert!(g.allowed("100.2.2.2", "machine.tail.ts.net:8766"));
        assert!(!g.allowed("100.3.3.3", "machine.tail.ts.net:8766"));
        assert!(!g.allowed("127.0.0.1", "evil.com:8766"));
        assert!(g.allowed("127.0.0.1", "127.0.0.1:8766"));
        assert!(
            !Gate::new(8766, HashSet::new(), HashSet::new()).allowed("100.2.2.2", "127.0.0.1:8766")
        );
    }
    #[test]
    fn host_requires_exact_authority_and_port() {
        let g = Gate::new(8766, HashSet::new(), HashSet::new());
        for host in ["localhost:8766", "LOCALHOST:8766", "127.0.0.1:08766"] {
            assert!(g.allowed("::1", host), "{host}");
        }
        for host in [
            "",
            "localhost",
            "localhost:80",
            "localhost:8766/",
            "localhost:8766?x",
            "localhost:8766#x",
            "user@localhost:8766",
            "localhost:8766\n",
            "localhost:8766:8766",
            "//localhost:8766",
            "[::1]:8766",
        ] {
            assert!(!g.allowed("127.0.0.1", host), "{host}");
        }
    }
}
