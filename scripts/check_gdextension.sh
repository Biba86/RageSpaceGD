#!/bin/sh
# check_gdextension.sh — "Doctor" für die von Godot geladene GDExtension.
#
# Prüft, ob die Rust-Library (target/debug/libragespace_client.so) noch aktuell
# zu den Quellen ist und intakt ist. Hintergrund (Fehlermodus, siehe README.md
# "Troubleshooting"): Eine veraltete .so dekodiert WorldSnapshot nicht mehr
# (neuere Felder wie cruise_state fehlen) — der Client wirkt dann "verbunden,
# aber leer" (HUD Schiffe/Asteroiden/Wracks: 0, kein Schiff gespawnt), obwohl
# Ping/Pong funktioniert.
#
# Aufruf:  sh scripts/check_gdextension.sh   (aus dem Workspace-Root)
# Exit:    0 = alles ok, 1 = Library fehlt/defekt/veraltet, 2 = Root nicht gefunden.

set -u

cd "$(dirname "$0")/.." || exit 2

SO_DEBUG="target/debug/libragespace_client.so"
SO_RELEASE="target/release/libragespace_client.so"
status=0

# 1) Debug-Library vorhanden? (Godot lädt sie laut godot/ragespace.gdextension)
if [ ! -f "$SO_DEBUG" ]; then
    echo "FEHLT:  $SO_DEBUG"
    echo "        Bitte zuerst 'cargo build --workspace' ausführen."
    exit 1
fi
echo "OK:     $SO_DEBUG vorhanden"

# 2) Init-Symbol exportiert? (leere/defekte Library → Godot lädt sie nicht)
if command -v nm >/dev/null 2>&1; then
    if nm -D "$SO_DEBUG" 2>/dev/null | grep -q gdext_rust_init; then
        echo "OK:     exportiert gdext_rust_init"
    else
        echo "DEFEKT: $SO_DEBUG exportiert kein gdext_rust_init — Library neu bauen."
        status=1
    fi
fi

# 3) Veraltet? Sind Quellen/Manifeste neuer als die Debug-Library?
#    (find -newer listet genau die neueren Dateien; leer = Library aktuell.
#    Nur .rs unter crates/ + Manifeste, damit Test-DBs etc. nichts stören.)
stale=$(
    {
        find crates -type f -name '*.rs' -newer "$SO_DEBUG" 2>/dev/null
        find Cargo.toml Cargo.lock godot/ragespace.gdextension -newer "$SO_DEBUG" 2>/dev/null
    } | head -5
)
if [ -n "$stale" ]; then
    echo "VERALTET: Diese Dateien sind neuer als $SO_DEBUG:"
    echo "$stale" | sed 's/^/          /'
    echo "          Godot lädt die alte Library! Bitte 'cargo build --workspace' ausführen."
    status=1
else
    echo "OK:       keine Quelle neuer als $SO_DEBUG"
fi

# 4) Release-Library (optional — nur für Release-Editor-Builds relevant)
if [ -f "$SO_RELEASE" ]; then
    stale_rel=$(
        {
            find crates -type f -name '*.rs' -newer "$SO_RELEASE" 2>/dev/null
            find Cargo.toml Cargo.lock godot/ragespace.gdextension -newer "$SO_RELEASE" 2>/dev/null
        } | head -1
    )
    if [ -n "$stale_rel" ]; then
        echo "HINWEIS: $SO_RELEASE ist veraltet — für Release-Builds neu bauen:"
        echo "        'cargo build --release -p ragespace_client'"
    else
        echo "OK:       $SO_RELEASE aktuell"
    fi
else
    echo "HINWEIS: $SO_RELEASE fehlt (optional; erzeugt mit 'cargo build --release -p ragespace_client')."
fi

if [ "$status" -eq 0 ]; then
    echo "ERGEBNIS: GDExtension-Konfiguration ok."
else
    echo "ERGEBNIS: Probleme gefunden (siehe oben)."
fi
exit "$status"