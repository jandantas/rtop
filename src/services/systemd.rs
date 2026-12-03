use std::process::Command;
use crate::models::ServiceUnit;
use zbus::blocking::Connection;
use zbus::zvariant::OwnedObjectPath;

type UnitTuple = (
    String,
    String,
    String,
    String,
    String,
    String,
    OwnedObjectPath,
    u32,
    String,
    OwnedObjectPath,
);

pub struct SystemdService;

impl SystemdService {
    /// Lista serviços de forma assíncrona para a UI, executando a chamada D-Bus em uma
    /// thread dedicada para nunca travar o loop de eventos GTK/GLib.
    pub async fn list_services() -> Result<Vec<ServiceUnit>, Box<dyn std::error::Error + Send + Sync>> {
        let (tx, rx) = async_channel::bounded(1);

        std::thread::Builder::new()
            .name("rtop-systemd-worker".to_string())
            .spawn(move || {
                let res = Self::fetch_services_sync();
                let _ = tx.send_blocking(res);
            })
            .map_err(|e| format!("Failed to spawn systemd worker thread: {}", e))?;

        match rx.recv().await {
            Ok(res) => res,
            Err(_) => Err("Worker thread exited without sending service data".into()),
        }
    }

    /// Tenta obter os serviços via D-Bus (zbus) e, em caso de falha, faz fallback gracioso para systemctl CLI
    fn fetch_services_sync() -> Result<Vec<ServiceUnit>, Box<dyn std::error::Error + Send + Sync>> {
        match Self::fetch_services_zbus() {
            Ok(services) => Ok(services),
            Err(zbus_err) => {
                // Fallback gracioso para CLI (útil em contêineres, Flatpak, ou caso o D-Bus do sistema falhe)
                Self::fetch_services_cli().map_err(|cli_err| {
                    format!(
                        "zbus D-Bus failed: {}; CLI fallback failed: {}",
                        zbus_err, cli_err
                    )
                    .into()
                })
            }
        }
    }

    /// Consulta o systemd diretamente pelo Barramento do Sistema D-Bus via zbus
    fn fetch_services_zbus() -> Result<Vec<ServiceUnit>, Box<dyn std::error::Error + Send + Sync>> {
        let conn = Connection::system()?;
        let reply = conn.call_method(
            Some("org.freedesktop.systemd1"),
            "/org/freedesktop/systemd1",
            Some("org.freedesktop.systemd1.Manager"),
            "ListUnits",
            &(),
        )?;

        let units: Vec<UnitTuple> = reply.body().deserialize()?;
        let mut services = Vec::new();

        for u in units {
            let (name, desc, load_state, active_state, sub_state, _, _, _, _, _) = u;

            if name.ends_with(".service") {
                services.push(ServiceUnit {
                    id: name,
                    description: desc,
                    load_state,
                    active_state,
                    sub_state,
                    main_pid: 0,
                });
            }
        }

        services.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(services)
    }

    /// Fallback via comando CLI do systemctl
    fn fetch_services_cli() -> Result<Vec<ServiceUnit>, Box<dyn std::error::Error + Send + Sync>> {
        let output = Command::new("systemctl")
            .args([
                "list-units",
                "--type=service",
                "--all",
                "--plain",
                "--no-legend",
                "--no-pager",
            ])
            .output()?;

        if !output.status.success() {
            return Err("systemctl returned non-zero exit status".into());
        }

        let text = String::from_utf8_lossy(&output.stdout);
        let mut services = Vec::new();

        for line in text.lines() {
            let line = line.trim();
            // Remove eventual marcador bullet/status caso versões antigas emitam (ex: ●, ×)
            let clean_line = line.trim_start_matches(['●', '×', '*']).trim_start();
            let mut parts = clean_line.split_whitespace();
            let Some(unit_id) = parts.next() else { continue };
            if !unit_id.ends_with(".service") {
                continue;
            }
            let Some(load_state) = parts.next() else { continue };
            let Some(active_state) = parts.next() else { continue };
            let Some(sub_state) = parts.next() else { continue };

            let mut description = String::new();
            for word in parts {
                if !description.is_empty() {
                    description.push(' ');
                }
                description.push_str(word);
            }

            services.push(ServiceUnit {
                id: unit_id.to_string(),
                description,
                load_state: load_state.to_string(),
                active_state: active_state.to_string(),
                sub_state: sub_state.to_string(),
                main_pid: 0,
            });
        }

        services.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(services)
    }

    fn control_service(action: &str, unit_id: &str) -> Result<(), std::io::Error> {
        let status = if nix::unistd::geteuid().is_root() {
            Command::new("systemctl")
                .args([action, unit_id])
                .status()?
        } else {
            Command::new("pkexec")
                .args(["systemctl", action, unit_id])
                .status()
                .or_else(|_| {
                    Command::new("systemctl")
                        .args([action, unit_id])
                        .status()
                })?
        };

        if status.success() {
            Ok(())
        } else {
            Err(std::io::Error::new(
                std::io::ErrorKind::Other,
                format!("Failed to {} service {}", action, unit_id),
            ))
        }
    }

    pub fn start_service(unit_id: &str) -> Result<(), std::io::Error> {
        Self::control_service("start", unit_id)
    }

    pub fn stop_service(unit_id: &str) -> Result<(), std::io::Error> {
        Self::control_service("stop", unit_id)
    }

    pub fn restart_service(unit_id: &str) -> Result<(), std::io::Error> {
        Self::control_service("restart", unit_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_list_services_async() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let res = rt.block_on(SystemdService::list_services());
        assert!(res.is_ok(), "list_services should succeed or fallback gracefully");
        let list = res.unwrap();
        assert!(!list.is_empty(), "Services list should not be empty");
    }

    #[test]
    fn test_list_services_cli_fallback() {
        let res = SystemdService::fetch_services_cli();
        if let Ok(list) = res {
            assert!(!list.is_empty());
        }
    }
}
