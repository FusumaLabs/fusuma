//! Interpret a caller-supplied `adb devices -l` snapshot; no command is run here.

/// Snapshot-only selection outcome. Device serials are deliberately not included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AndroidDevice {
    /// One explicitly selected or unambiguous entry reports `device`. This is not a launch or hardware proof.
    Connected,
    /// No entry is listed (or the explicitly selected serial is absent).
    Missing,
    /// More than one device is listed and no serial was selected.
    Ambiguous,
    /// A device is awaiting USB debugging authorization.
    Unauthorized,
    /// The selected device is offline.
    Offline,
    /// The selected transport is reporting a permissions problem.
    NoPermissions,
    /// A malformed snapshot, duplicate serial, invalid selector, or unknown state; do not infer readiness.
    Unknown,
}

impl AndroidDevice {
    /// An actionable message without serials or other potentially identifying metadata.
    #[must_use]
    pub const fn message(self) -> &'static str {
        match self {
            Self::Connected => {
                "One selected transport reports device; revalidate before any install. Snapshot only: ABI, model, execution and authorization can change."
            }
            Self::Missing => {
                "No selected device in the snapshot; connect the intended device and collect a fresh successful adb devices -l listing."
            }
            Self::Ambiguous => {
                "Multiple devices are listed; select the exact serial with --serial and collect a fresh listing."
            }
            Self::Unauthorized => {
                "Selected device is unauthorized; approve USB debugging on the device, then collect a fresh listing."
            }
            Self::Offline => {
                "Selected device is offline; restore its connection and collect a fresh listing."
            }
            Self::NoPermissions => {
                "Selected device reports no permissions; fix host USB access, then collect a fresh listing."
            }
            Self::Unknown => {
                "Device listing is malformed or has an unknown state; collect a fresh successful adb devices -l listing and inspect it locally."
            }
        }
    }
}

fn serial_valid(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_graphic())
}

/// Selects from a successful, complete `adb devices -l` stdout snapshot.
///
/// Serial matching is exact. Without a selector, all listed transports count toward ambiguity,
/// including unauthorized and offline transports. Duplicate serials and malformed lines fail
/// closed. The caller must establish that the source command succeeded; this function cannot
/// authenticate the snapshot or protect against changes after capture.
#[must_use]
pub fn android_device_snapshot(stdout: &str, serial: Option<&str>) -> AndroidDevice {
    if serial.is_some_and(|s| !serial_valid(s)) {
        return AndroidDevice::Unknown;
    }
    let mut lines = stdout.lines();
    if lines.next().map(str::trim) != Some("List of devices attached") {
        return AndroidDevice::Unknown;
    }
    let mut seen: Vec<&str> = Vec::new();
    let mut chosen = None;
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        let mut words = line.split_whitespace();
        let Some(id) = words.next().filter(|s| serial_valid(s)) else {
            return AndroidDevice::Unknown;
        };
        if seen.contains(&id) {
            return AndroidDevice::Unknown;
        }
        seen.push(id);
        let state = match words.next() {
            Some("device") => AndroidDevice::Connected,
            Some("offline") => AndroidDevice::Offline,
            Some("unauthorized") => AndroidDevice::Unauthorized,
            Some("no") if words.next() == Some("permissions") => AndroidDevice::NoPermissions,
            _ => AndroidDevice::Unknown,
        };
        if state == AndroidDevice::Unknown {
            return AndroidDevice::Unknown;
        }
        if serial.is_none() || serial == Some(id) {
            chosen = Some(state);
        }
    }
    if serial.is_none() && seen.len() > 1 {
        return AndroidDevice::Ambiguous;
    }
    chosen.unwrap_or(AndroidDevice::Missing)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_selection_and_states_are_fail_closed() {
        let list = "List of devices attached\nphone\tdevice product:foo transport_id:1\noffline-one\toffline\nlocked\tunauthorized usb:1\nblocked\tno permissions (user in plugdev group)\n";
        assert_eq!(
            android_device_snapshot(list, None),
            AndroidDevice::Ambiguous
        );
        assert_eq!(
            android_device_snapshot(list, Some("phone")),
            AndroidDevice::Connected
        );
        assert_eq!(
            android_device_snapshot(list, Some("off")),
            AndroidDevice::Missing
        );
        assert_eq!(
            android_device_snapshot(list, Some("offline-one")),
            AndroidDevice::Offline
        );
        assert_eq!(
            android_device_snapshot(list, Some("locked")),
            AndroidDevice::Unauthorized
        );
        assert_eq!(
            android_device_snapshot(list, Some("blocked")),
            AndroidDevice::NoPermissions
        );
        assert_eq!(
            android_device_snapshot("List of devices attached\n", None),
            AndroidDevice::Missing
        );
        assert_eq!(
            android_device_snapshot("List of devices attached\nphone device\n", None),
            AndroidDevice::Connected
        );
    }

    #[test]
    fn malformed_and_duplicate_snapshots_never_succeed() {
        for snapshot in [
            "",
            "adb error\n",
            "List of devices attached\nphone\n",
            "List of devices attached\nphone device\nphone device\n",
            "List of devices attached\nphone recovery\n",
        ] {
            assert_eq!(
                android_device_snapshot(snapshot, None),
                AndroidDevice::Unknown,
                "{snapshot:?}"
            );
        }
        assert_eq!(
            android_device_snapshot("List of devices attached\nphone device\n", Some("phone\n")),
            AndroidDevice::Unknown
        );
        assert_eq!(
            android_device_snapshot(
                "List of devices attached\nphone device\nother mystery\n",
                Some("phone")
            ),
            AndroidDevice::Unknown
        );
        for result in [
            AndroidDevice::Connected,
            AndroidDevice::Missing,
            AndroidDevice::Ambiguous,
            AndroidDevice::Unauthorized,
            AndroidDevice::Offline,
            AndroidDevice::NoPermissions,
            AndroidDevice::Unknown,
        ] {
            assert!(!result.message().contains("phone"));
        }
    }
}
