
spaces-new-tab-in-named-space = Neuen Tab in „{ $name }“ öffnen
spaces-new-tab-row = Neuer Tab
# VoiceOver label of a space heading; pressing it makes the space current.
spaces-header-accessibility = { $name }, Space
spaces-profile-name-accessibility = { $name }, Profil
spaces-collapse = „{ $name }“ zuklappen
spaces-expand = „{ $name }“ aufklappen
spaces-strip = Spaces
spaces-strip-profile = { $profile } ({ $spaces })
spaces-strip-item =
    { $mark ->
        [busy] { $name }, arbeitet
        [attention] { $name }, erfordert Aufmerksamkeit
        [unread] { $name }, ungelesene Mitteilungen
       *[none] { $name }
    }
spaces-new-title = Neuer Space
spaces-create = Erstellen
spaces-edit-title = Space bearbeiten
spaces-save = Sichern
spaces-cancel = Abbrechen
spaces-editor-description = Spaces im selben Profil teilen Anmeldungen (Cookies), Verlauf und Lesezeichen.
spaces-editor-name = Name:
spaces-editor-name-placeholder = Arbeit
spaces-editor-key = Schlüssel:
spaces-editor-new-tab-agent = Agent in neuen Tabs:
spaces-new-tab-default =
    { $setting ->
        [open] Standard (öffnen)
       *[dont-open] Standard (nicht öffnen)
    }
spaces-new-tab-open = Öffnen
spaces-new-tab-dont-open = Nicht öffnen
spaces-editor-key-note =
    Kleinbuchstaben, Ziffern, - und _.
    Wird für den Arbeitsordner (~/.noctis/…) und, mit dem Profilschlüssel, für NOCTIS_CONNECT_SPACE (Profil/Space) externer Agenten verwendet.
spaces-editor-key-taken = Ein anderer Space verwendet diesen Schlüssel bereits.
spaces-editor-key-folder-exists = Ein Arbeitsordner mit diesem Schlüssel ist bereits vorhanden.
spaces-key-invalid = Nur Kleinbuchstaben, Ziffern, - und _ sind erlaubt.
spaces-key-leading-dash = Ein Schlüssel darf nicht mit - beginnen.
spaces-key-too-long = Schlüssel dürfen höchstens { $max } Zeichen lang sein.
spaces-space-key-help = Hilfe zum Space-Schlüssel
spaces-profile-key-help = Hilfe zum Profilschlüssel

spaces-delete-last = Der letzte Space kann nicht gelöscht werden
spaces-delete-title = „{ $name }“ löschen?
spaces-delete-description = Die Tabs in diesem Space werden geschlossen, laufende Terminals beendet und seine Gespräche und Rezepte gelöscht. Das Profil „{ $profile }“ wird mit seinen Cookies, Website-Daten, seinem Verlauf und seinen Lesezeichen ebenfalls gelöscht. Der Arbeitsordner bleibt erhalten. Dies kann nicht widerrufen werden.
spaces-delete-description-keep-data = Die Tabs in diesem Space werden geschlossen, laufende Terminals beendet und seine Gespräche und Rezepte gelöscht. Cookies, Website-Daten, Verlauf und Lesezeichen bleiben erhalten, da andere Spaces sie teilen. Der Arbeitsordner bleibt erhalten. Dies kann nicht widerrufen werden.
spaces-delete = Löschen
spaces-delete-changed-title = „{ $name }“ wurde nicht gelöscht
spaces-delete-changed-message = Während der Entscheidung hat sich etwas geändert. Lösche erneut, um den aktuellen Stand zu sehen.

spaces-show-working-folder = Arbeitsordner im Finder zeigen
spaces-profile-menu = Profil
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
spaces-profile-delete-last = Das letzte Profil kann nicht gelöscht werden
spaces-profile-delete-title = Profil „{ $name }“ löschen?
spaces-profile-delete-description =
    { $count ->
        [one] Der Space { $spaces } wird mit seinen Tabs, Gesprächen und Rezepten gelöscht, und seine laufenden Terminals werden beendet.
       *[other] Die Spaces { $spaces } werden mit ihren Tabs, Gesprächen und Rezepten gelöscht, und ihre laufenden Terminals werden beendet.
    } Cookies, Website-Daten, Verlauf und Lesezeichen des Profils werden ebenfalls gelöscht. Die Arbeitsordner bleiben erhalten. Dies kann nicht widerrufen werden.
