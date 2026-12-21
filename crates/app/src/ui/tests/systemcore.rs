//! A stand-in for SystemCore's own NT server (port 6810 on a real one), which
//! publishes alerts in WPILib 2027's format.

// Tests written by Claude.

use nt4::{Publisher, Server};

use super::{DashboardApp, local_server};

/// SystemCore's server, on its own runtime as it's its own process on a
/// real one. Its alerts are `/Netcomm/Alerts/<group>/<level>/<name>/active`
/// (0 while off, else when it came on) and `/text`.
pub(super) struct SystemCore {
    _rt: tokio::runtime::Runtime,
    server: Server,
    port: u16,
}

impl SystemCore {
    pub(super) fn start() -> SystemCore {
        let (rt, server) = local_server();
        let port = server.local_addr().port();
        SystemCore {
            _rt: rt,
            server,
            port,
        }
    }

    /// Points `app`'s second connection at this server.
    pub(super) fn connect(&self, app: &mut DashboardApp) {
        app.address.systemcore_alerts = true;
        app.address.alerts_port = self.port;
    }

    /// One alert, `<group>/<level>/<name>`, with its `active` set to
    /// `since`. Keep the publishers while the alert should stay.
    pub(super) fn alert(
        &self,
        alert: &str,
        text: &str,
        since: i64,
    ) -> (Publisher<i64>, Publisher<String>) {
        let active = self
            .server
            .publish::<i64>(&format!("/Netcomm/Alerts/{alert}/active"));
        active.set(since);
        let words = self
            .server
            .publish::<String>(&format!("/Netcomm/Alerts/{alert}/text"));
        words.set(text.into());
        (active, words)
    }
}
