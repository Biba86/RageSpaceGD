//! ~5-Hz-Telemetrie-Gate der Warp-Runtime: Snapshot-Typ, Sende-Intervall
//! und Gate-Logik (Senden nur bei Phasenwechsel oder wenn das Intervall
//! faellig ist).
//!
//! Rein mechanisch aus `warp_runtime.rs` ausgegliedert (Refactoring vor
//! 6.8c, kein Verhaltenswechsel); die oeffentliche API bleibt ueber die
//! Re-Exports in `crate::warp_runtime` identisch.

use ragespace_shared::messages::WarpTelemetryPhase;

use super::WarpRuntime;

/// Minimaler Abstand zwischen zwei Warp-Telemetrie-Paketen (Sekunden, ~5 Hz).
///
/// net.rs sendet zusaetzlich sofort bei jeder Phasenanderung; das Runtime
/// merkt sich letzten Sendezeit + -phase und liefert
/// [`super::WarpTickOutcome::telemetry`] nur bei Faelligkeit oder Wechsel.
pub const TELEMETRY_INTERVAL_S: f64 = 0.2;

/// Telemetrie-Schnappschuss eines Ticks; net.rs baut daraus die
/// `ServerMessage::WarpTelemetry`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WarpTelemetrySnapshot {
    /// Wire-Phase (siehe [`super::WarpRuntimePhase::wire_phase`]).
    pub phase: WarpTelemetryPhase,
    /// Aktuelle Geschwindigkeit in m/s.
    pub speed_mps: f64,
    /// Restdistanz zum Ziel in Metern.
    pub remaining_m: f64,
    /// Fortschritt 0.0..=1.0.
    pub progress: f64,
}

impl WarpRuntime {
    /// ~5-Hz-Telemetrie-Gate: liefert den Schnappschuss nur bei Phasenwechsel
    /// oder wenn [`TELEMETRY_INTERVAL_S`] seit dem letzten Senden vergangen ist.
    ///
    /// Sichtbarkeit `pub(super)`: aufgerufen von den Tick-Phasen in `tick.rs`
    /// (Modul-Schnitt des Refactorings; Logik unveraendert).
    pub(super) fn emit_telemetry(
        &mut self,
        now_s: f64,
        snap: WarpTelemetrySnapshot,
    ) -> Option<WarpTelemetrySnapshot> {
        let phase_changed = snap.phase != self.last_telemetry_phase;
        let interval_ok = now_s - self.last_telemetry_s >= TELEMETRY_INTERVAL_S;
        if phase_changed || interval_ok {
            self.last_telemetry_s = now_s;
            self.last_telemetry_phase = snap.phase;
            Some(snap)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use ragespace_shared::warp::WarpPhase;

    use crate::warp_runtime::WarpRuntimePhase;

    use super::*;

    #[test]
    fn wire_phase_mappt_runtime_auf_wire() {
        // Verlustfrei: jeder Runtime-Zustand landet auf die gleichnamige
        // Wire-Variante (`Warping(p)` über `From<WarpPhase>`).
        assert_eq!(
            WarpRuntimePhase::Idle.wire_phase(),
            WarpTelemetryPhase::Idle
        );
        assert_eq!(
            WarpRuntimePhase::Aligning.wire_phase(),
            WarpTelemetryPhase::Aligning
        );
        assert_eq!(
            WarpRuntimePhase::Warping(WarpPhase::Cruising).wire_phase(),
            WarpTelemetryPhase::Cruising
        );
        assert_eq!(
            WarpRuntimePhase::Dropout.wire_phase(),
            WarpTelemetryPhase::Dropout
        );
    }

    #[test]
    fn telemetrie_gat_ist_5hz() {
        let mut rt = WarpRuntime::new();
        let snap = |phase| WarpTelemetrySnapshot {
            phase,
            speed_mps: 1.0,
            remaining_m: 0.0,
            progress: 0.0,
        };
        // Phasenwechsel (Idle -> Accelerating): sendet sofort.
        assert!(rt
            .emit_telemetry(0.0, snap(WarpTelemetryPhase::Accelerating))
            .is_some());
        // Gleiche Phase innerhalb 0.2 s: sendet nicht.
        assert!(rt
            .emit_telemetry(0.1, snap(WarpTelemetryPhase::Accelerating))
            .is_none());
        // >= 0.2 s seit letztem Senden (letztes war 0.0): sendet wieder.
        assert!(rt
            .emit_telemetry(0.25, snap(WarpTelemetryPhase::Accelerating))
            .is_some());
    }
}
