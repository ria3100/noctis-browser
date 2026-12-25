
spaces-new-tab-in-named-space = Open a new tab in “{ $name }”
spaces-new-tab-row = New Tab
# VoiceOver label of a space heading; pressing it makes the space current.
spaces-header-accessibility = { $name }, space
spaces-profile-name-accessibility = { $name }, profile
spaces-collapse = Collapse “{ $name }”
spaces-expand = Expand “{ $name }”
spaces-strip = Spaces
# Tooltip and VoiceOver label of a dot in the row of spaces; $mark is attention, busy, unread or none.
# A profile's dot in the row of spaces: the profile's name and its spaces' names as a list.
spaces-strip-profile = { $profile } ({ $spaces })
spaces-strip-item =
    { $mark ->
        [busy] { $name }, working
        [attention] { $name }, needs attention
        [unread] { $name }, unread notifications
       *[none] { $name }
    }
spaces-new-title = New Space
spaces-create = Create
spaces-edit-title = Edit Space
spaces-save = Save
spaces-cancel = Cancel
spaces-editor-description = Spaces in the same profile share sign-ins (cookies), history and bookmarks.
spaces-editor-name = Name:
spaces-editor-name-placeholder = Work
spaces-editor-key = Key:
spaces-editor-new-tab-agent = Agent in new tabs:
# The first choice for a space follows the app-wide setting; $setting is open or dont-open.
spaces-new-tab-default =
    { $setting ->
        [open] Default (Open)
       *[dont-open] Default (Don’t Open)
    }
spaces-new-tab-open = Open
spaces-new-tab-dont-open = Don’t Open
spaces-editor-key-note =
    Lowercase letters, numbers, - and _.
    Used for the working folder (~/.noctis/…) and, with the profile key, for NOCTIS_CONNECT_SPACE (profile/space) of external agents.
spaces-editor-key-taken = Another space already uses this key.
spaces-editor-key-folder-exists = A working folder with this key already exists.
spaces-key-invalid = Only lowercase letters, numbers, - and _ can be used.
spaces-key-leading-dash = A key can’t start with -.
spaces-key-too-long = Keys can be at most { $max } characters long.
spaces-space-key-help = Space Key Help
spaces-profile-key-help = Profile Key Help

spaces-delete-last = The last space cannot be deleted
spaces-delete-title = Delete “{ $name }”?
spaces-delete-description = The tabs in this space are closed, its running terminals quit, and its conversations and recipes are deleted. The profile “{ $profile }” is deleted too, with its cookies, site data, history and bookmarks. The working folder is kept. This cannot be undone.
spaces-delete-description-keep-data = The tabs in this space are closed, its running terminals quit, and its conversations and recipes are deleted. Cookies, site data, history and bookmarks are kept, as other spaces share them. The working folder is kept. This cannot be undone.
spaces-delete = Delete
spaces-delete-changed-title = “{ $name }” was not deleted
spaces-delete-changed-message = It changed while you were deciding. Delete it again to see it as it is now.

spaces-show-working-folder = Show Working Folder in Finder
spaces-profile-menu = Profile
spaces-working-folder-failed = The working folder could not be created
spaces-key-change-failed = The key could not be changed
spaces-key-change-folder-exists = Something already exists at { $path }, so the working folder was not renamed. The key was not changed.
spaces-key-change-move-failed = The working folder could not be renamed, so the key was not changed: { $error }
spaces-key-change-save-failed = The change could not be saved, so the working folder was put back and the key was not changed: { $error }
spaces-key-change-restore-failed = The change could not be saved, and the working folder could not be put back. It is now at { $path }. ({ $error })
spaces-space-in-profile = { $space } ({ $profile })
spaces-profile-label = Profile:
spaces-new-profile = New Profile
spaces-profile-name-label = Profile Name:
spaces-profile-key-label = Profile Key:
spaces-profile-name-placeholder = Work
spaces-profile-key-note =
    Lowercase letters, numbers, - and _.
    Names the folder holding its spaces’ working folders (~/.noctis/…) and starts NOCTIS_CONNECT_SPACE.
spaces-profile-key-taken = Another profile already uses this key.
spaces-profile-key-folder-exists = A folder with this key already exists in ~/.noctis.
spaces-profile-edit-title = Edit Profile
spaces-profile-editor-description = Spaces in this profile: { $spaces }. They share sign-ins (cookies), history and bookmarks.
spaces-profile-delete-last = The last profile cannot be deleted
spaces-profile-delete-title = Delete the profile “{ $name }”?
spaces-profile-delete-description =
    { $count ->
        [one] The space { $spaces } is deleted with its tabs, conversations and recipes, and its running terminals quit.
       *[other] The spaces { $spaces } are deleted with their tabs, conversations and recipes, and their running terminals quit.
    } The profile’s cookies, site data, history and bookmarks are deleted too. Working folders are kept. This cannot be undone.
