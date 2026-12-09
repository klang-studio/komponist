## Mixer (`Screens.dc.html` `mixer()`, the `isMixer` markup, S04 notes; `views/mixer`). Sends and buses are in `routing.ftl`.

# Section label of the inserts (shown upper case by `type.label`).
mixer-inserts = Geräte

# Name of the master strip.
mixer-master = Master

# Second line of the master strip (`inst:'Ausgang 1–2'`).
mixer-master-output = Ausgang 1–2

# Accessible name and tooltip of the "+" slot ("„+“ öffnet die Gerätesuche").
mixer-add-effect = Effekt hinzufügen

# Tooltip detail of the "+" slot.
mixer-add-effect-detail = Öffnet die Gerätesuche für diesen Kanal

# Tooltip detail of an insert slot (S04 "Insert-Slot").
mixer-slot-detail = Geräte-Dock öffnen · Ziehen sortiert um · Alt-Klick Bypass

# Same on macOS: ⌥ instead of Alt.
mixer-slot-detail-mac = Geräte-Dock öffnen · Ziehen sortiert um · ⌥-Klick Bypass

# Tooltip of the peak value (S04 "Peak-Wert / LED").
mixer-peak-tip = Peak und Clip zurücksetzen

# Tooltip detail of the peak value.
mixer-peak-detail = Alt-Klick für alle Kanäle

# Same on macOS: ⌥ instead of Alt.
mixer-peak-detail-mac = ⌥-Klick für alle Kanäle

# Status of a loading insert.
mixer-slot-loading = lädt …

# Status of a crashed insert.
mixer-slot-crashed = abgestürzt

# Status of an insert that failed to load (as the device card's "Lässt sich nicht laden").
mixer-slot-load-failed = lässt sich nicht laden

# Status of an insert that stopped answering (as the card's "Hängt").
mixer-slot-unresponsive = hängt

# Status of a missing insert (S06 "Plugin fehlt").
mixer-slot-missing = Plugin fehlt

# Status of a bypassed insert.
mixer-slot-bypass = Bypass

# Accessible name of a strip (rule 12).
mixer-strip = Kanal { $name }

# Accessible name of the fader.
mixer-volume = Lautstärke { $name }

# Accessible name of the level under the fader.
mixer-volume-value = Lautstärke { $name }, Wert

# Accessible name of the pan knob.
mixer-pan = Pan { $name }

# Accessible name of the meter.
mixer-meter = Pegel { $name }

# Accessible name of the peak value.
mixer-peak = Peak { $name }

# Accessible name of an insert slot.
mixer-insert = Insert { $plugin }

# Band above the pinned effect buses.
mixer-effect-buses = Effekt-Busse

# Accessible name of the compact device summary.
mixer-device-chain = Geräte · { $name }

# Accessible name of the send overflow button.
mixer-more-sends =
    { $count ->
        [one] ein weiterer Send
       *[other] { $count } weitere Sends
    }

# Source line while a track records.
mixer-recording = ● nimmt auf

# Source line when an instrument cannot sound.
mixer-instrument-missing = { $name } fehlt
mixer-instrument-failed = { $name } gestört
