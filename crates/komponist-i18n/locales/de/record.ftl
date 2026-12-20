## Recording (`Screens.dc.html` S02, `Prototyp.dc.html` `toggleRec`, `finishRec`).

# R without an armed or selected track (status message).
record-no-track = Keine Spur scharf

# Name of a take. Made in the current language when the take is recorded, content afterwards.
record-take = Take { $number }
record-take-incomplete = Take { $number } · unvollständig
record-midi-lost = MIDI-Ereignisse verloren · Betroffene Takes sind unvollständig
record-interrupted = Aufnahme wegen zu vieler ausstehender MIDI-Ereignisse beendet

# Name of the clip being recorded (S02 `mc(…, '● Aufnahme · Take 1', …)`); `$take` is the take's name.
record-clip = ● Aufnahme · { $take }

# Status after Stop (`finishRec`); `$take` is the take's name, `$notes` the number of notes.
record-recorded = { $take } aufgenommen · { $notes ->
        [one] 1 Note
       *[other] { $notes } Noten
    }
