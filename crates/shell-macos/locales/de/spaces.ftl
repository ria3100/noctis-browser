spaces-personal = Persönlich
spaces-main = Haupt

spaces-new-tab = Neuer Tab
spaces-new-space = Neuer Space …
spaces-new-tab-in-space = Neuen Tab in diesem Space öffnen
spaces-new-tab-in-named-space = Neuen Tab in „{ $name }“ öffnen
# VoiceOver label of a space heading; pressing it makes the space current.
spaces-header-accessibility = { $name }, Space
spaces-collapse = „{ $name }“ zuklappen
spaces-expand = „{ $name }“ aufklappen
spaces-strip = Spaces
spaces-strip-item =
    { $mark ->
        [busy] { $name }, arbeitet
        [attention] { $name }, erfordert Aufmerksamkeit
        [unread] { $name }, ungelesene Mitteilungen
       *[none] { $name }
    }
spaces-edit-menu = Space bearbeiten …
spaces-delete-menu = Space löschen …
spaces-run-recipe = Rezept ausführen

spaces-new-title = Neuer Space
spaces-create = Erstellen
spaces-edit-title = Space bearbeiten
spaces-save = Sichern
spaces-cancel = Abbrechen
spaces-editor-description = Spaces im selben Profil teilen Anmeldungen (Cookies), Verlauf und Lesezeichen.
spaces-editor-name = Name:
spaces-editor-name-placeholder = Arbeit
spaces-editor-key = Schlüssel:
spaces-editor-key-note =
    Kleinbuchstaben, Ziffern, - und _.
    Wird für den Arbeitsordner (~/.noctis/…) und, mit dem Profilschlüssel, für NOCTIS_CONNECT_SPACE (Profil/Space) externer Agenten verwendet.
spaces-editor-key-taken = Ein anderer Space verwendet diesen Schlüssel bereits.
spaces-editor-key-folder-exists = Ein Arbeitsordner mit diesem Schlüssel ist bereits vorhanden.
spaces-editor-icon = Symbol:
spaces-editor-color = Farbe:

spaces-delete-last = Der letzte Space kann nicht gelöscht werden
spaces-delete-title = „{ $name }“ löschen?
spaces-delete-description = Die Tabs in diesem Space werden geschlossen, laufende Terminals beendet und seine Gespräche und Rezepte gelöscht. Das Profil „{ $profile }“ wird mit seinen Cookies, Website-Daten, seinem Verlauf und seinen Lesezeichen ebenfalls gelöscht. Der Arbeitsordner bleibt erhalten. Dies kann nicht widerrufen werden.
spaces-delete-description-keep-data = Die Tabs in diesem Space werden geschlossen, laufende Terminals beendet und seine Gespräche und Rezepte gelöscht. Cookies, Website-Daten, Verlauf und Lesezeichen bleiben erhalten, da andere Spaces sie teilen. Der Arbeitsordner bleibt erhalten. Dies kann nicht widerrufen werden.
spaces-delete = Löschen

spaces-icon-person = Person
spaces-icon-briefcase = Aktentasche
spaces-icon-house = Haus
spaces-icon-book = Buch
spaces-icon-graduationcap = Schule
spaces-icon-hammer = Hammer
spaces-icon-paintbrush = Pinsel
spaces-icon-flask = Laborkolben
spaces-icon-cart = Einkaufswagen
spaces-icon-airplane = Flugzeug
spaces-icon-gamecontroller = Spiel
spaces-icon-music-note = Musik
spaces-icon-heart = Herz
spaces-icon-star = Stern

spaces-color-blue = Blau
spaces-color-purple = Violett
spaces-color-pink = Rosa
spaces-color-red = Rot
spaces-color-orange = Orange
spaces-color-yellow = Gelb
spaces-color-green = Grün
spaces-color-teal = Blaugrün
spaces-color-gray = Grau
spaces-show-working-folder = Arbeitsordner im Finder zeigen
spaces-working-folder-failed = Der Arbeitsordner konnte nicht erstellt werden
spaces-key-change-failed = Der Schlüssel konnte nicht geändert werden
spaces-key-change-folder-exists = Unter { $path } gibt es bereits ein Objekt, daher wurde der Arbeitsordner nicht umbenannt. Der Schlüssel wurde nicht geändert.
spaces-key-change-move-failed = Der Arbeitsordner konnte nicht umbenannt werden, daher wurde der Schlüssel nicht geändert: { $error }
spaces-key-change-save-failed = Die Änderung konnte nicht gesichert werden, daher wurde der Arbeitsordner zurückbenannt und der Schlüssel nicht geändert: { $error }
spaces-key-change-restore-failed = Die Änderung konnte nicht gesichert und der Arbeitsordner nicht zurückbenannt werden. Er liegt jetzt unter { $path }. ({ $error })
spaces-space-in-profile = { $space } ({ $profile })
spaces-profile-label = Profil:
spaces-new-profile = Neues Profil
spaces-profile-name-label = Profilname:
spaces-profile-key-label = Profilschlüssel:
spaces-profile-name-placeholder = Arbeit
spaces-profile-key-note =
    Kleinbuchstaben, Ziffern, - und _.
    Benennt den Ordner mit den Arbeitsordnern seiner Spaces (~/.noctis/…) und ist der erste Teil von NOCTIS_CONNECT_SPACE.
spaces-profile-key-taken = Ein anderes Profil verwendet diesen Schlüssel bereits.
spaces-profile-key-folder-exists = In ~/.noctis gibt es bereits einen Ordner mit diesem Schlüssel.
spaces-profile-edit-title = Profil bearbeiten
spaces-profile-editor-description = Spaces in diesem Profil: { $spaces }. Sie teilen Anmeldungen (Cookies), Verlauf und Lesezeichen.
spaces-edit-profile-menu = Profil bearbeiten …
spaces-delete-profile-menu = Profil löschen …
spaces-profile-delete-last = Das letzte Profil kann nicht gelöscht werden
spaces-profile-delete-title = Profil „{ $name }“ löschen?
spaces-profile-delete-description =
    { $count ->
        [one] Der Space { $spaces } wird mit seinen Tabs, Gesprächen und Rezepten gelöscht, und seine laufenden Terminals werden beendet.
       *[other] Die Spaces { $spaces } werden mit ihren Tabs, Gesprächen und Rezepten gelöscht, und ihre laufenden Terminals werden beendet.
    } Cookies, Website-Daten, Verlauf und Lesezeichen des Profils werden ebenfalls gelöscht. Die Arbeitsordner bleiben erhalten. Dies kann nicht widerrufen werden.
